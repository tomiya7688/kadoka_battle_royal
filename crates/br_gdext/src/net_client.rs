//! net_client: 専用サーバーへの接続と、予測・補正・スナップショットの補間（W4-7）。
//!
//! 役割: renet で接続し、入力を直近3件ずつ冗長に送り、手元で `movement::step` により自分の位置を先読みする。
//! サーバーの受理済み seq を受けたら未受理の入力を再実行して補正し、他者はスナップショットを補間して返す。
//! 補足: 補正・補間・入力の変換・トークンの読み取りは Godot に依らない純粋な関数にし、`cargo test` で検査する。

use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use godot::classes::{IRefCounted, RefCounted};
use godot::prelude::*;
use renet::{ChannelConfig, ConnectionConfig, RenetClient, SendType};
use renet_netcode::{ClientAuthentication, ConnectToken, NetcodeClientTransport};

use br_core::loot::LootItem;
use br_core::map::{self, MapKind};
use br_core::movement::{self, MoveInput, MoveState, MoveWorld, Vec3 as MoveVec};
use br_core::protocol::{
    self, Buttons, Channel, ClientMessage, InputFrame, JoinAck, MatchPhase, PlacementRow, PlayerState, ServerMessage,
    Snapshot, MAX_INPUT_FRAMES,
};
use br_core::world::initial_loot_for;

use crate::map_bridge::map_kind_to_code;
use crate::world_bridge::flip_yaw_deg;

/// 1 tick の秒数（60Hz）。予測と再実行で同じ値を使う。
pub const TICK_DT_SECS: f32 = 1.0 / 60.0;
/// 補正を無視する誤差の上限（m）。これ以下は表示を動かさない。
pub const IGNORE_ERROR_M: f32 = 0.05;
/// 即時に合わせる誤差の下限（m）。これを超えた誤差はその場で合わせる。
pub const SNAP_ERROR_M: f32 = 1.0;
/// 0.05〜1.0m の誤差を寄せきる時間（秒）。
pub const SMOOTH_SECS: f32 = 0.1;
/// 他者の描画を受信時刻から遅らせる時間（秒）。2 枚分（100ms）。
pub const INTERP_DELAY_SECS: f64 = 0.1;
/// パケットが途切れた時に外挿する最大時間（秒）。
pub const EXTRAPOLATE_MAX_SECS: f64 = 0.25;
/// スナップショットのバッファに残す最大枚数。
pub const SNAPSHOT_BUFFER_LEN: usize = 32;
/// 未受理の入力を保持する最大件数。超えたら最も古いものを捨てる。
pub const PENDING_LIMIT: usize = 120;
/// 受信したイベントを保持する最大件数。超えたら最も古いものを捨てる。
const EVENT_QUEUE_LIMIT: usize = 4096;
/// 移動の入力（-1.0〜1.0）を量子化する倍率。i8 の範囲に対応する。
const MOVE_SCALE: f32 = 127.0;
/// 接続状態: 切断。
pub const STATE_DISCONNECTED: i64 = 0;
/// 接続状態: 接続中。
pub const STATE_CONNECTING: i64 = 1;
/// 接続状態: 接続済み。
pub const STATE_CONNECTED: i64 = 2;

/*
{
  "責務": { "decode_base64": "標準の base64 文字列を読み、バイト列にする（内部用）" },
  "処理": ["英数字・+・/ の 6bit 単位を連結し、8bit ごとに取り出す", "末尾の = は詰め物として読み飛ばす"],
  "引数": { "text": "base64 の文字列（前後の空白は呼び出し側で除く）" },
  "戻り値": { "bytes": "復号したバイト列。読めない文字があれば None" },
  "補足": ["外部の crate を増やさないために自前で読む。panic しない"]
}
*/
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut padding = false;
    for b in text.bytes() {
        if b == b'=' {
            // 詰め物の後に文字が続くのは不正
            padding = true;
            continue;
        }
        if padding {
            return None;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/*
{
  "責務": { "decode_token": "base64 のトークン文字列を renet_netcode の接続トークンに読む" },
  "処理": ["前後の空白を除き、base64 を復号する", "バイト列を ConnectToken として読む"],
  "引数": { "text": "`br-server token` が出力した base64 の文字列" },
  "戻り値": { "token": "接続トークン" },
  "エラー": "base64 として読めない、またはトークンの形式が違う時は説明文の Err を返す（panic しない）"
}
*/
pub fn decode_token(text: &str) -> Result<ConnectToken, String> {
    let bytes = decode_base64(text.trim()).ok_or_else(|| "トークンが base64 として読めない".to_string())?;
    let mut slice = bytes.as_slice();
    ConnectToken::read(&mut slice).map_err(|e| format!("トークンの形式が正しくない: {e:?}"))
}

/*
{
  "責務": { "quantize_frame": "操作の値を量子化して 1 tick 分の InputFrame を作る" },
  "処理": [
    "移動は -1.0〜1.0 を i8（±127）に丸める。NaN・無限大は 0 にする",
    "yaw は 16bit、pitch は 8bit に量子化する（design.md 6.4）"
  ],
  "引数": {
    "seq": "入力の通し番号", "move_fwd": "前後（前が +）", "move_side": "左右（右が +）",
    "yaw_deg": "視点の向き（度）", "pitch_deg": "視点の上下（度）", "bits": "ボタンのビット（Buttons の定数）"
  },
  "戻り値": { "frame": "量子化された入力" },
  "補足": ["サーバーの検査（validate）と同じ量子化の規則で、予測と送信の値を一致させる"]
}
*/
pub fn quantize_frame(seq: u32, move_fwd: f32, move_side: f32, yaw_deg: f32, pitch_deg: f32, bits: u8) -> InputFrame {
    InputFrame {
        seq,
        move_fwd: quantize_move(move_fwd),
        move_side: quantize_move(move_side),
        yaw: protocol::quantize_angle16(yaw_deg),
        pitch: protocol::quantize_pitch8(pitch_deg),
        buttons: Buttons { bits },
    }
}

/*
{
  "責務": { "screen_frame": "画面基準の操作を、br_core の座標系の InputFrame に変換して量子化する" },
  "処理": [
    "向きは flip_yaw_deg で br_core の向きに直す",
    "br_core の右 (cos, -sin) は画面の右と逆向きになるので、左右の符号を反転する",
    "quantize_frame で量子化する"
  ],
  "引数": {
    "seq": "入力の通し番号", "move_fwd": "前後（画面の前が +）", "move_side": "左右（画面の右が +）",
    "yaw_deg": "画面の向き（度）", "pitch_deg": "上下（度）", "bits": "ボタンのビット"
  },
  "戻り値": { "frame": "送信と予測に使う入力" }
}
*/
pub fn screen_frame(seq: u32, move_fwd: f32, move_side: f32, yaw_deg: f32, pitch_deg: f32, bits: u8) -> InputFrame {
    quantize_frame(seq, move_fwd, -move_side, flip_yaw_deg(yaw_deg), pitch_deg, bits)
}

/*
{
  "責務": { "quantize_move": "移動の 1 軸（-1.0〜1.0）を i8 に丸める（内部用）" },
  "引数": { "v": "移動の値" },
  "戻り値": "-127〜127 の値。NaN・無限大は 0"
}
*/
fn quantize_move(v: f32) -> i8 {
    if !v.is_finite() {
        return 0;
    }
    (v * MOVE_SCALE).round().clamp(-MOVE_SCALE, MOVE_SCALE) as i8
}

/*
{
  "責務": { "frame_to_move_input": "量子化された入力を movement::step の入力に直す" },
  "処理": [
    "移動を -1.0〜1.0 に戻し、move_x（右が +）と move_z（前が +）に入れる",
    "yaw は度からラジアンにする。ボタンの DASH・JUMP・CROUCH を対応させる",
    "開傘は入力に無いため false（自動開傘は step が行う）"
  ],
  "引数": { "frame": "量子化された入力" },
  "戻り値": "movement::step に渡す入力"
}
*/
pub fn frame_to_move_input(frame: &InputFrame) -> MoveInput {
    MoveInput {
        move_x: f32::from(frame.move_side) / MOVE_SCALE,
        move_z: f32::from(frame.move_fwd) / MOVE_SCALE,
        yaw: protocol::dequantize_angle16(frame.yaw).to_radians(),
        dash: frame.buttons.has(Buttons::DASH),
        jump: frame.buttons.has(Buttons::JUMP),
        crouch: frame.buttons.has(Buttons::CROUCH),
        open_chute: false,
    }
}

/*
{
  "責務": { "Correction": "サーバーの位置と予測の誤差に対する補正の種類" },
  "補足": ["Ignore は 0.05m 以下、Smooth は 0.05〜1.0m、Snap は 1.0m 超"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Correction {
    /// 誤差が小さいので表示を動かさない。
    Ignore,
    /// 誤差を 100ms で寄せる。
    Smooth,
    /// その場で合わせる。
    Snap,
}

/*
{
  "責務": { "classify_error": "位置の誤差（m）から補正の種類を決める" },
  "処理": ["0.05m 以下は Ignore", "1.0m 以下は Smooth", "それを超える（NaN を含む）は Snap"],
  "引数": { "err_m": "表示位置と再実行の結果の距離（m）" },
  "戻り値": "補正の種類",
  "補足": ["境界値は design.md 6.7 のとおり、0.05 と 1.0 ちょうどは下の区分に入る"]
}
*/
pub fn classify_error(err_m: f32) -> Correction {
    if err_m <= IGNORE_ERROR_M {
        Correction::Ignore
    } else if err_m <= SNAP_ERROR_M {
        Correction::Smooth
    } else {
        Correction::Snap
    }
}

/*
{
  "責務": { "distance": "2 点の距離（m）を求める（内部用）" },
  "引数": { "a・b": "位置（x・y・z）" },
  "戻り値": "距離（m）"
}
*/
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/*
{
  "責務": { "MoveWorld 既定の平地": "地形を持たない平らな地面。実地形を繋ぐまでの予測の既定" },
  "補足": ["高さは 0、障害物は無い。壁の中へ予測が進む分はサーバーの補正で戻る"]
}
*/
#[derive(Debug, Clone, Copy)]
struct FlatGround;

impl MoveWorld for FlatGround {
    /// 処理: どの水平位置でも地面の高さを 0 とする。
    fn ground_height(&self, _x: f32, _z: f32) -> f32 {
        0.0
    }

    /// 処理: 障害物が無いので、どの円柱も重ならないとする。
    fn blocked(&self, _x: f32, _y: f32, _z: f32, _r: f32, _h: f32) -> bool {
        false
    }
}

/*
{
  "責務": { "Predictor": "自分の位置の予測と、サーバーの位置による補正を行う" },
  "フィールド": {
    "state": "予測の移動状態（入力を適用した後の位置）",
    "pending": "サーバーがまだ受理していない入力（古い順）",
    "acked": "サーバーが受理した最新の seq",
    "offset": "表示だけに足す誤差（補正を寄せる間の差分）"
  },
  "補足": ["表示位置 = state の位置 + offset。offset は decay で 0 に向けて減る"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct Predictor {
    /// 予測の移動状態。
    state: MoveState,
    /// 未受理の入力（seq 順）。
    pending: VecDeque<InputFrame>,
    /// 受理済みの最新 seq（0 は未受理）。
    acked: u32,
    /// 表示だけに足す誤差（m）。
    offset: [f32; 3],
}

impl Predictor {
    /*
    {
      "責務": { "new": "指定の位置に立つ予測を作る" },
      "引数": { "start": "開始位置（x・y・z、m）" },
      "戻り値": { "predictor": "未受理の入力が無い予測" }
    }
    */
    /// 指定の位置から予測を始める。
    pub fn new(start: [f32; 3]) -> Self {
        Self {
            state: MoveState::new_grounded(to_move_vec(start)),
            pending: VecDeque::new(),
            acked: 0,
            offset: [0.0; 3],
        }
    }

    /*
    {
      "責務": { "apply_local": "送った入力を未受理に加え、手元で 1 tick 先読みする" },
      "処理": ["未受理が上限を超えていれば最も古いものを捨てる", "入力を末尾に加え、movement::step で 1 tick 進める"],
      "引数": { "frame": "送った量子化済みの入力", "world": "地形（予測に使う）" },
      "副作用": { "状態": "state と pending が変わる" }
    }
    */
    /// 送った入力を手元の予測に適用する。
    pub fn apply_local<W: MoveWorld>(&mut self, frame: InputFrame, world: &W) {
        if self.pending.len() >= PENDING_LIMIT {
            self.pending.pop_front();
        }
        self.pending.push_back(frame);
        movement::step(&mut self.state, &frame_to_move_input(&frame), world, TICK_DT_SECS);
    }

    /*
    {
      "責務": { "reconcile": "サーバーが受理した位置で予測をやり直し、誤差に応じて補正する" },
      "処理": [
        "受理済み seq が古い（進んでいない）なら何もしない",
        "受理済みの入力を未受理から捨てる",
        "サーバーの位置を起点に、残りの入力を movement::step で再実行する",
        "補正前の表示位置と再実行の結果の距離で補正の種類を決める",
        "Smooth と Ignore は表示のずれを offset に残す。Snap は offset を 0 にする"
      ],
      "引数": {
        "ack_seq": "サーバーが受理した最新の seq", "server_pos": "その時点のサーバーの位置（m）",
        "server_vel_y": "その時点の鉛直速度（m/s）", "world": "地形（再実行に使う）"
      },
      "戻り値": { "correction": "補正の種類。古い受理の時は None" },
      "副作用": { "状態": "state・pending・offset が変わる" }
    }
    */
    /// サーバーの受理位置で予測を補正する。
    pub fn reconcile<W: MoveWorld>(
        &mut self,
        ack_seq: u32,
        server_pos: [f32; 3],
        server_vel_y: f32,
        world: &W,
    ) -> Option<Correction> {
        if ack_seq <= self.acked {
            return None;
        }
        let displayed = self.display_pos();
        self.acked = ack_seq;
        while self.pending.front().is_some_and(|f| f.seq <= ack_seq) {
            self.pending.pop_front();
        }
        let mut replayed = MoveState {
            pos: to_move_vec(server_pos),
            vel_y: server_vel_y,
            mode: self.state.mode,
            crouching: self.state.crouching,
            peak_y: server_pos[1],
        };
        for frame in &self.pending {
            movement::step(&mut replayed, &frame_to_move_input(frame), world, TICK_DT_SECS);
        }
        let target = [replayed.pos.x, replayed.pos.y, replayed.pos.z];
        let kind = classify_error(distance(displayed, target));
        self.state = replayed;
        self.offset = match kind {
            Correction::Snap => [0.0; 3],
            Correction::Ignore | Correction::Smooth => [
                displayed[0] - target[0],
                displayed[1] - target[1],
                displayed[2] - target[2],
            ],
        };
        Some(kind)
    }

    /*
    {
      "責務": { "decay": "表示の誤差 offset を時間とともに 0 へ寄せる" },
      "処理": "offset に (1 − dt ÷ SMOOTH_SECS)（0 未満は 0）を掛ける",
      "引数": { "dt_secs": "前フレームからの秒数" },
      "副作用": { "状態": "offset が小さくなる" }
    }
    */
    /// 表示の誤差を時間で減らす。
    pub fn decay(&mut self, dt_secs: f32) {
        let k = (1.0 - dt_secs / SMOOTH_SECS).max(0.0);
        for v in &mut self.offset {
            *v *= k;
        }
    }

    /*
    {
      "責務": { "display_pos": "表示に使う自分の位置を返す" },
      "戻り値": { "pos": "予測の位置に表示の誤差を足した位置（m）" }
    }
    */
    /// 表示に使う位置を返す。
    pub fn display_pos(&self) -> [f32; 3] {
        let p = self.state.pos;
        [p.x + self.offset[0], p.y + self.offset[1], p.z + self.offset[2]]
    }

    /*
    {
      "責務": { "pending_len": "未受理の入力の件数を返す" },
      "戻り値": { "count": "未受理の件数" }
    }
    */
    /// 未受理の入力の件数を返す。
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /*
    {
      "責務": { "acked": "受理済みの最新 seq を返す" },
      "戻り値": { "seq": "受理済みの最新 seq（未受理なら 0）" }
    }
    */
    /// 受理済みの最新 seq を返す。
    pub fn acked(&self) -> u32 {
        self.acked
    }
}

/*
{
  "責務": { "to_move_vec": "位置の配列を movement の Vec3 に直す（内部用）" },
  "引数": { "p": "x・y・z の位置（m）" },
  "戻り値": "movement の Vec3"
}
*/
fn to_move_vec(p: [f32; 3]) -> MoveVec {
    MoveVec { x: p[0], y: p[1], z: p[2] }
}

/*
{
  "責務": { "validate_join_name": "参加要求の表示名が空でなく上限以内かを検査する（純粋な検査）" },
  "処理": ["文字数（chars の数）を数え、0 または MAX_NAME_CHARS 超なら説明文の Err を返す"],
  "引数": { "name": "表示名（前後の空白は除かない。サーバーの検査と同じ規則）" },
  "戻り値": { "ok": "問題が無ければ Ok(())。失敗時は理由の文字列" },
  "補足": ["サーバーの Join::validate と同じ文字数の規則。送る前に弾くために使う"]
}
*/
pub fn validate_join_name(name: &str) -> Result<(), String> {
    let n = name.chars().count();
    if n == 0 {
        return Err("表示名が空です".to_string());
    }
    if n > protocol::MAX_NAME_CHARS {
        return Err(format!("表示名が {} 文字を超えています（{n} 文字）", protocol::MAX_NAME_CHARS));
    }
    Ok(())
}

/*
{
  "責務": { "redundant_frames": "送る入力の直近 MAX_INPUT_FRAMES 件を新しいものを末尾にして返す" },
  "引数": { "history": "送った入力の履歴（古い順）" },
  "戻り値": "冗長に送る入力（1〜3 件）"
}
*/
pub fn redundant_frames(history: &VecDeque<InputFrame>) -> Vec<InputFrame> {
    history.iter().copied().collect()
}

/*
{
  "責務": { "push_history": "送った入力を履歴に加え、直近 MAX_INPUT_FRAMES 件だけ残す" },
  "引数": { "history": "履歴（更新される）", "frame": "今送った入力" },
  "副作用": { "履歴": "古いものを捨てて末尾に加える" }
}
*/
pub fn push_history(history: &mut VecDeque<InputFrame>, frame: InputFrame) {
    if history.len() >= MAX_INPUT_FRAMES {
        history.pop_front();
    }
    history.push_back(frame);
}

/*
{
  "責務": { "TimedSnapshot": "受信時刻つきのスナップショット 1 枚" },
  "フィールド": { "received_secs": "受信した時刻（クライアントの経過秒）", "snapshot": "受信した内容" }
}
*/
#[derive(Debug, Clone)]
pub struct TimedSnapshot {
    /// 受信した時刻（クライアントの経過秒）。
    pub received_secs: f64,
    /// 受信した内容。
    pub snapshot: Snapshot,
}

/*
{
  "責務": { "SnapshotBuffer": "スナップショットを受信順（サーバー tick 順）に最大 SNAPSHOT_BUFFER_LEN 枚保持する" },
  "フィールド": { "entries": "古い順のスナップショット" },
  "補足": ["サーバー tick が増えないものは古い・重複として捨てる"]
}
*/
#[derive(Debug, Clone, Default)]
pub struct SnapshotBuffer {
    /// 古い順のスナップショット。
    entries: VecDeque<TimedSnapshot>,
}

impl SnapshotBuffer {
    /*
    {
      "責務": { "push": "スナップショットを末尾に加える" },
      "処理": [
        "最後の server_tick 以下なら捨てて false を返す",
        "そうでなければ加え、上限を超えた古いものを捨てる"
      ],
      "引数": { "received_secs": "受信時刻（秒）", "snapshot": "受信したスナップショット" },
      "戻り値": { "accepted": "加えたら true" },
      "副作用": { "状態": "entries が変わる" }
    }
    */
    /// スナップショットを加える。古い・重複なら捨てる。
    pub fn push(&mut self, received_secs: f64, snapshot: Snapshot) -> bool {
        if let Some(last) = self.entries.back() {
            if snapshot.server_tick <= last.snapshot.server_tick {
                return false;
            }
        }
        self.entries.push_back(TimedSnapshot { received_secs, snapshot });
        while self.entries.len() > SNAPSHOT_BUFFER_LEN {
            self.entries.pop_front();
        }
        true
    }

    /*
    {
      "責務": { "latest": "最も新しいスナップショットを返す" },
      "戻り値": { "snapshot": "最新の 1 枚。空なら None" }
    }
    */
    /// 最も新しいスナップショットを返す。
    pub fn latest(&self) -> Option<&TimedSnapshot> {
        self.entries.back()
    }

    /*
    {
      "責務": { "len": "保持している枚数を返す" },
      "戻り値": { "count": "枚数" }
    }
    */
    /// 保持している枚数を返す。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /*
    {
      "責務": { "is_empty": "保持しているものが無いかを返す" },
      "戻り値": { "empty": "無ければ true" }
    }
    */
    /// 保持しているものが無いかを返す。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/*
{
  "責務": { "OtherView": "補間した他プレイヤー 1 人分の表示用の値" },
  "フィールド": {
    "id": "プレイヤー ID", "pos": "位置（m）", "yaw_deg": "向き（度、0 以上 360 未満）",
    "pitch_deg": "上下（度）", "hp": "体力", "armor": "防具", "weapon": "武器 ID"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OtherView {
    /// プレイヤー ID。
    pub id: u8,
    /// 位置（m）。
    pub pos: [f32; 3],
    /// 向き（度）。
    pub yaw_deg: f32,
    /// 上下（度）。
    pub pitch_deg: f32,
    /// 体力。
    pub hp: u8,
    /// 防具。
    pub armor: u8,
    /// 武器 ID。
    pub weapon: u8,
}

/*
{
  "責務": { "lerp_yaw_deg": "向き（度）を最短の方向で線形に補間する（内部用）" },
  "処理": ["差を −180〜180 度に直してから t 倍して足す", "結果を 0 以上 360 未満にする"],
  "引数": { "a・b": "向き（度）", "t": "0〜1 の割合" },
  "戻り値": "補間した向き（度）"
}
*/
fn lerp_yaw_deg(a: f32, b: f32, t: f32) -> f32 {
    let diff = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    (a + diff * t).rem_euclid(360.0)
}

/*
{
  "責務": { "sample_others": "他プレイヤーの描画位置を、描画時刻に合わせて補間または外挿して返す" },
  "処理": [
    "描画時刻 = now − INTERP_DELAY_SECS とする",
    "描画時刻が最新の受信時刻より後なら、最新の位置から速度で外挿する（最大 EXTRAPOLATE_MAX_SECS、以降は止まる）",
    "それ以外は前後 2 枚を探して線形に補間する。前の 1 枚が無ければ後ろの 1 枚をそのまま使う",
    "自分（self_id）は含めない"
  ],
  "引数": { "buffer": "スナップショットのバッファ", "now_secs": "現在のクライアントの経過秒", "self_id": "自分の ID（無ければ None）" },
  "戻り値": { "others": "他プレイヤーの表示用の値の列" },
  "副作用": { "なし": "バッファは変えない" }
}
*/
pub fn sample_others(buffer: &SnapshotBuffer, now_secs: f64, self_id: Option<u8>) -> Vec<OtherView> {
    let Some(latest) = buffer.latest() else {
        return Vec::new();
    };
    let render = now_secs - INTERP_DELAY_SECS;
    let mut out = Vec::new();
    if render >= latest.received_secs {
        let dt = (render - latest.received_secs).min(EXTRAPOLATE_MAX_SECS) as f32;
        for p in &latest.snapshot.players {
            if Some(p.id) == self_id {
                continue;
            }
            let pos = protocol::dequantize_position(p.pos);
            let pos = [
                pos[0] + protocol::dequantize_vel(p.vel[0]) * dt,
                pos[1] + protocol::dequantize_vel(p.vel[1]) * dt,
                pos[2] + protocol::dequantize_vel(p.vel[2]) * dt,
            ];
            out.push(view_of(p, pos, protocol::dequantize_yaw8(p.yaw), protocol::dequantize_pitch8(p.pitch)));
        }
        return out;
    }

    // 描画時刻を挟む 2 枚（前・後）を探す
    let mut before: Option<&TimedSnapshot> = None;
    let mut after: Option<&TimedSnapshot> = None;
    for e in &buffer.entries {
        if e.received_secs <= render {
            before = Some(e);
        } else {
            after = Some(e);
            break;
        }
    }
    match (before, after) {
        (Some(a), Some(b)) => {
            let span = b.received_secs - a.received_secs;
            let t = if span > 0.0 { ((render - a.received_secs) / span).clamp(0.0, 1.0) as f32 } else { 1.0 };
            for pb in &b.snapshot.players {
                if Some(pb.id) == self_id {
                    continue;
                }
                let pa = a.snapshot.players.iter().find(|p| p.id == pb.id);
                let pos_b = protocol::dequantize_position(pb.pos);
                let (pos, yaw, pitch) = match pa {
                    Some(pa) => {
                        let pos_a = protocol::dequantize_position(pa.pos);
                        let pos = [
                            pos_a[0] + (pos_b[0] - pos_a[0]) * t,
                            pos_a[1] + (pos_b[1] - pos_a[1]) * t,
                            pos_a[2] + (pos_b[2] - pos_a[2]) * t,
                        ];
                        let yaw = lerp_yaw_deg(protocol::dequantize_yaw8(pa.yaw), protocol::dequantize_yaw8(pb.yaw), t);
                        let pitch_a = protocol::dequantize_pitch8(pa.pitch);
                        let pitch_b = protocol::dequantize_pitch8(pb.pitch);
                        (pos, yaw, pitch_a + (pitch_b - pitch_a) * t)
                    }
                    None => (pos_b, protocol::dequantize_yaw8(pb.yaw), protocol::dequantize_pitch8(pb.pitch)),
                };
                out.push(view_of(pb, pos, yaw, pitch));
            }
        }
        (None, Some(b)) => {
            for p in &b.snapshot.players {
                if Some(p.id) == self_id {
                    continue;
                }
                let pos = protocol::dequantize_position(p.pos);
                out.push(view_of(p, pos, protocol::dequantize_yaw8(p.yaw), protocol::dequantize_pitch8(p.pitch)));
            }
        }
        _ => {}
    }
    out
}

/*
{
  "責務": { "view_of": "スナップショットの 1 人分と補間した値から表示用の値を作る（内部用）" },
  "引数": { "p": "スナップショットの 1 人分", "pos": "補間した位置（m）", "yaw_deg・pitch_deg": "補間した向き（度）" },
  "戻り値": "表示用の値"
}
*/
fn view_of(p: &PlayerState, pos: [f32; 3], yaw_deg: f32, pitch_deg: f32) -> OtherView {
    OtherView {
        id: p.id,
        pos,
        yaw_deg,
        pitch_deg,
        hp: p.hp,
        armor: p.armor,
        weapon: p.weapon,
    }
}

/*
{
  "責務": { "now_unix": "接続トークンの時刻判定に使う現在時刻を返す（内部用）" },
  "戻り値": "UNIX 時刻からの経過。時計が戻っていれば 0"
}
*/
fn now_unix() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

/*
{
  "責務": { "connection_config": "クライアントのチャンネル設定を design.md 6.2 の番号どおりに作る（内部用）" },
  "処理": ["送る側は input（非信頼）と command（信頼・順序つき）", "受ける側は snapshot（非信頼）と event（信頼・順序つき）"],
  "戻り値": "renet の接続設定"
}
*/
fn connection_config() -> ConnectionConfig {
    let reliable = SendType::ReliableOrdered { resend_time: Duration::from_millis(200) };
    ConnectionConfig {
        available_bytes_per_tick: 60_000,
        server_channels_config: vec![
            ChannelConfig {
                channel_id: Channel::Snapshot as u8,
                max_memory_usage_bytes: 512 * 1024,
                send_type: SendType::Unreliable,
            },
            ChannelConfig {
                channel_id: Channel::Event as u8,
                max_memory_usage_bytes: 5 * 1024 * 1024,
                send_type: reliable.clone(),
            },
        ],
        client_channels_config: vec![
            ChannelConfig {
                channel_id: Channel::Input as u8,
                max_memory_usage_bytes: 256 * 1024,
                send_type: SendType::Unreliable,
            },
            ChannelConfig {
                channel_id: Channel::Command as u8,
                max_memory_usage_bytes: 1024 * 1024,
                send_type: reliable,
            },
        ],
    }
}

/*
{
  "責務": { "event_dict": "サーバーのイベントを GameSource と同じ形の辞書にする（内部用）" },
  "処理": [
    "被弾は hit（shooter・target・damage・dir）、撃破は eliminated（victim・killer・placement・weapon）",
    "拾得は picked（player・item_id・pickup_id）、ストームは storm、試合の状態は match にする",
    "match は自分の順位（結果表の自分の行の placement）が取れた時だけ placement を入れる",
    "撃破者 255（なし）は -1 にする。picked の item_id は中身が届いた時だけ入り、無ければ -1",
    "スナップショットと参加応答は辞書にしない"
  ],
  "引数": { "msg": "サーバーからのメッセージ", "self_id": "自分の ID（参加前は None）" },
  "戻り値": { "dict": "イベントの辞書。対象外なら None" }
}
*/
fn event_dict(msg: ServerMessage, self_id: Option<u8>) -> Option<VarDictionary> {
    let mut d = VarDictionary::new();
    match msg {
        ServerMessage::Hit(h) => {
            d.set("type", "hit");
            d.set("shooter", i64::from(h.attacker));
            d.set("target", i64::from(h.victim));
            d.set("damage", i64::from(h.damage));
            // 射手から被弾者へ向かう向き（8bit の yaw）。0=+z、64=+x、128=-z、192=-x
            d.set("dir", i64::from(h.dir));
        }
        ServerMessage::Kill(k) => {
            d.set("type", "eliminated");
            d.set("victim", i64::from(k.victim));
            // 255 は撃破者なし（ストーム・落下・切断）なので、表示側の判定に合わせて -1 にする
            d.set("killer", if k.killer == 255 { -1 } else { i64::from(k.killer) });
            d.set("placement", i64::from(k.placement));
            d.set("weapon", i64::from(k.weapon));
        }
        ServerMessage::Pickup(p) => {
            d.set("type", "picked");
            d.set("player", i64::from(p.picker));
            // 拾得物の番号は pickup_id に入れる（表示の箱を探す鍵）
            d.set("pickup_id", i64::from(p.pickup_id));
            // 中身は本人にだけ届くので、無ければ -1 にする
            d.set("item_id", p.contents.map_or(-1, |slot| i64::from(slot.item)));
        }
        ServerMessage::Storm(s) => {
            d.set("type", "storm");
            d.set("stage", i64::from(s.stage));
            d.set("center_x", f64::from(s.center_x));
            d.set("center_z", f64::from(s.center_z));
            d.set("radius", f64::from(s.radius));
            d.set("shrink_start_tick", i64::from(s.shrink_start_tick));
        }
        ServerMessage::Match(m) => {
            d.set("type", "match");
            d.set("phase", phase_index(m.phase));
            d.set("winner", m.winner.map_or(-1, i64::from));
            if let Some(rank) = self_placement(&m.results, self_id) {
                d.set("placement", i64::from(rank));
            }
        }
        ServerMessage::JoinAck(_) | ServerMessage::Snapshot(_) => return None,
    }
    Some(d)
}

/*
{
  "責務": { "self_placement": "結果表から自分の行を探し、自分の順位を取る（内部用）" },
  "処理": ["自分の ID が無ければ None", "結果表に自分の行が無ければ None", "あれば、その行の placement を返す"],
  "引数": { "results": "結果表の行の列", "self_id": "自分の ID（参加前は None）" },
  "戻り値": { "placement": "自分の順位（1 が優勝）。取れなければ None" },
  "補足": ["順位は結果表の値をそのまま読む。無い時に 1 位などで補わない"]
}
*/
fn self_placement(results: &[PlacementRow], self_id: Option<u8>) -> Option<u8> {
    let id = self_id?;
    results.iter().find(|r| r.player_id == id).map(|r| r.placement)
}

/*
{
  "責務": { "phase_index": "試合の状態を辞書に入れる番号に直す（内部用）" },
  "処理": "降下は 0、探索は 1、結果は 2"
}
*/
fn phase_index(phase: MatchPhase) -> i64 {
    match phase {
        MatchPhase::Drop => 0,
        MatchPhase::Play => 1,
        MatchPhase::Result => 2,
    }
}

/*
{
  "責務": { "initial_loot_from_seed": "JoinAck の map_seed と地形の種類から、試合開始時の拾得物の一覧を作る" },
  "処理": [
    "map_seed が無ければ（参加前は）空の一覧を返す",
    "map_seed と kind からマップを生成し、initial_loot_for で拾得物を配置する（World::new_with_kind と同じ手順）"
  ],
  "引数": { "map_seed": "JoinAck の map_seed。参加前は None", "kind": "JoinAck の map_kind。島か環状道路か" },
  "戻り値": { "items": "拾得物の一覧（id の順）。参加前は空" },
  "副作用": { "なし": "乱数は initial_loot_for が派生させた DetRng だけを使う" }
}
*/
pub fn initial_loot_from_seed(map_seed: Option<u64>, kind: MapKind) -> Vec<LootItem> {
    match map_seed {
        None => Vec::new(),
        Some(seed) => {
            // 種類を含めて地形を作る（島の既定の結果は従来の map::generate と同じ）
            let generated = map::generate_kind(seed, kind);
            initial_loot_for(seed, &generated)
        }
    }
}

/*
{
  "責務": { "map_info_values": "map_info の辞書にする前の seed と地形の種類の番号を組み立てる" },
  "処理": [
    "map_seed が無ければ（参加前は）None を返す",
    "seed は u64 のビット列をそのまま i64 にし、種類は map_kind_to_code で番号にする"
  ],
  "引数": { "map_seed": "JoinAck の map_seed。参加前は None", "kind": "JoinAck の map_kind" },
  "戻り値": { "values": "(seed, kind) の組。参加前は None" }
}
*/
pub fn map_info_values(map_seed: Option<u64>, kind: MapKind) -> Option<(i64, i64)> {
    map_seed.map(|seed| (seed as i64, map_kind_to_code(kind)))
}

/*
{
  "責務": { "Link": "接続中の renet クライアントと、その通信路（トランスポート）の組" },
  "フィールド": { "client": "renet のクライアント", "transport": "UDP と接続トークンの通信路" }
}
*/
struct Link {
    /// renet のクライアント。
    client: RenetClient,
    /// UDP と接続トークンの通信路。
    transport: NetcodeClientTransport,
}

/*
{
  "責務": { "BrNetClient": "専用サーバーへの接続・入力の送信・予測・補間を Godot へ公開する" },
  "フィールド": {
    "base": "RefCounted の基底",
    "link": "接続中の通信路。切断中は None",
    "predictor": "自分の位置の予測と補正",
    "history": "直近に送った入力（冗長送信用、最大 3 件）",
    "next_seq": "次に送る入力の seq（1 から始める）",
    "buffer": "他者のためのスナップショットのバッファ",
    "events": "受信したイベント（take_events で取り出す）",
    "join": "参加応答。受理されるまで None",
    "map_seed": "JoinAck の map_seed。拾得の一覧を作る種。受理されるまで None",
    "map_kind": "JoinAck の地形の種類。拾得の一覧を作るときに使う（既定は Island）",
    "clock_secs": "poll で積み上げた経過秒（受信時刻に使う）",
    "last_yaw_deg・last_pitch_deg": "最後に送った視点（度）",
    "last_error": "最後の切断理由・エラーの説明",
    "dropped": "読めずに捨てたメッセージの件数"
  },
  "補足": ["RefCounted。GDScript からは ClassDB.instantiate(\"BrNetClient\") で作る"]
}
*/
#[derive(GodotClass)]
#[class(base=RefCounted)]
pub struct BrNetClient {
    /// RefCounted の基底。
    base: Base<RefCounted>,
    /// 接続中の通信路。切断中は None。
    link: Option<Link>,
    /// 自分の位置の予測と補正。
    predictor: Predictor,
    /// 直近に送った入力（冗長送信用、最大 3 件）。
    history: VecDeque<InputFrame>,
    /// 次に送る入力の seq（1 から始める）。
    next_seq: u32,
    /// 他者のためのスナップショットのバッファ。
    buffer: SnapshotBuffer,
    /// 受信したイベント。
    events: VecDeque<ServerMessage>,
    /// 参加応答。受理されるまで None。
    join: Option<JoinAck>,
    /// JoinAck の map_seed。拾得の一覧を作る種。受理されるまで None。
    map_seed: Option<u64>,
    /// JoinAck の地形の種類。受理されるまでは既定の Island。
    map_kind: MapKind,
    /// poll で積み上げた経過秒。
    clock_secs: f64,
    /// 最後に送った視点の向き（度）。
    last_yaw_deg: f32,
    /// 最後に送った視点の上下（度）。
    last_pitch_deg: f32,
    /// 最後の切断理由・エラーの説明。
    last_error: String,
    /// 読めずに捨てたメッセージの件数。
    dropped: u32,
}

#[godot_api]
impl IRefCounted for BrNetClient {
    /*
    {
      "責務": { "init": "未接続の状態の BrNetClient を作る" },
      "引数": { "base": "RefCounted の基底" },
      "戻り値": { "client": "未接続の BrNetClient" }
    }
    */
    /// 未接続の状態で作る。
    fn init(base: Base<RefCounted>) -> Self {
        Self {
            base,
            link: None,
            predictor: Predictor::new([0.0; 3]),
            history: VecDeque::new(),
            next_seq: 1,
            buffer: SnapshotBuffer::default(),
            events: VecDeque::new(),
            join: None,
            map_seed: None,
            map_kind: MapKind::Island,
            clock_secs: 0.0,
            last_yaw_deg: 0.0,
            last_pitch_deg: 0.0,
            last_error: String::new(),
            dropped: 0,
        }
    }
}

#[godot_api]
impl BrNetClient {
    /*
    {
      "責務": { "connect_server": "アドレスとトークンで専用サーバーへの接続を始める" },
      "処理": [
        "アドレス（host:port）を読み、対応する UDP ソケットを作る",
        "トークンを読み、接続を始める（既存の接続は捨てる）",
        "入力・補間・イベントの状態を初期化する"
      ],
      "引数": { "address": "サーバーのアドレス（例 127.0.0.1:7777）", "token": "base64 の接続トークン" },
      "戻り値": { "ok": "接続の準備ができたら true" },
      "副作用": { "状態": "通信路が作られる。失敗時は last_error に説明が入る" },
      "エラー": "アドレス・トークン・ソケットの失敗は説明を残して false を返す（panic しない）"
    }
    */
    /// 専用サーバーへの接続を始める。
    #[func]
    fn connect_server(&mut self, address: GString, token: GString) -> bool {
        self.link = None;
        match self.open_link(&address.to_string(), &token.to_string()) {
            Ok(link) => {
                self.link = Some(link);
                self.predictor = Predictor::new([0.0; 3]);
                self.history.clear();
                self.next_seq = 1;
                self.buffer = SnapshotBuffer::default();
                self.events.clear();
                self.join = None;
                self.map_seed = None;
                self.map_kind = MapKind::Island;
                self.last_error.clear();
                true
            }
            Err(msg) => {
                godot_error!("接続を始められません: {msg}");
                self.last_error = msg;
                false
            }
        }
    }

    /*
    {
      "責務": { "disconnect_server": "接続を切って通信路を捨てる" },
      "副作用": { "状態": "link が None になる。以後の poll は何もしない" }
    }
    */
    /// 接続を切る。
    #[func]
    fn disconnect_server(&mut self) {
        if let Some(link) = self.link.as_mut() {
            link.client.disconnect();
        }
        self.link = None;
    }

    /*
    {
      "責務": { "is_connected": "接続済みかを返す" },
      "戻り値": { "connected": "接続済みなら true" }
    }
    */
    /// 接続済みかを返す。
    #[func]
    fn is_connected(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.client.is_connected())
    }

    /*
    {
      "責務": { "connection_state": "接続状態を番号で返す" },
      "戻り値": { "state": "0 は切断、1 は接続中、2 は接続済み" }
    }
    */
    /// 接続状態を番号で返す。
    #[func]
    fn connection_state(&self) -> i64 {
        match self.link.as_ref() {
            None => STATE_DISCONNECTED,
            Some(l) if l.client.is_connected() => STATE_CONNECTED,
            Some(l) if l.client.is_connecting() => STATE_CONNECTING,
            Some(_) => STATE_DISCONNECTED,
        }
    }

    /*
    {
      "責務": { "last_error": "最後の切断理由・エラーの説明を返す" },
      "戻り値": { "message": "説明の文字列。無ければ空" }
    }
    */
    /// 最後の切断理由・エラーの説明を返す。
    #[func]
    fn last_error(&self) -> GString {
        GString::from(self.last_error.as_str())
    }

    /*
    {
      "責務": { "poll": "通信を 1 フレーム分進め、届いたメッセージを読み、送信待ちを送る" },
      "処理": [
        "経過時間を積み上げ、予測の誤差を時間で減らす",
        "通信路を更新し、受信したメッセージを読む（スナップショットは補正と補間の元にする）",
        "送信待ちのパケットを送る。通信路の失敗は last_error に残して切断扱いにする"
      ],
      "引数": { "delta": "前フレームからの秒数" },
      "副作用": { "状態": "受信・補正・通信路が変わる" }
    }
    */
    /// 通信を 1 フレーム分進める。
    #[func]
    fn poll(&mut self, delta: f64) {
        self.clock_secs += delta;
        self.predictor.decay(delta as f32);
        let step = Duration::from_secs_f64(delta.max(0.0));
        let mut failure: Option<String> = None;
        let mut incoming: Vec<Vec<u8>> = Vec::new();
        if let Some(link) = self.link.as_mut() {
            link.client.update(step);
            if let Err(e) = link.transport.update(step, &mut link.client) {
                failure = Some(e.to_string());
            } else if let Some(reason) = link.client.disconnect_reason() {
                failure = Some(format!("切断: {reason:?}"));
            } else {
                for ch in [Channel::Snapshot, Channel::Event] {
                    while let Some(bytes) = link.client.receive_message(ch as u8) {
                        incoming.push(bytes.to_vec());
                    }
                }
                if let Err(e) = link.transport.send_packets(&mut link.client) {
                    failure = Some(e.to_string());
                }
            }
        }
        if let Some(msg) = failure {
            self.last_error = msg;
            self.link = None;
        }
        for bytes in incoming {
            self.handle_incoming(&bytes);
        }
    }

    /*
    {
      "責務": { "send_input": "1 tick 分の入力を送り、手元の予測にも適用する" },
      "処理": [
        "接続済みでなければ何もしない",
        "seq を付けて量子化し、直近 3 件を毎回まとめて Input として送る",
        "同じ入力を予測に適用する"
      ],
      "引数": {
        "move_fwd": "前後（−1〜1、画面の前が +）", "move_side": "左右（−1〜1、画面の右が +）",
        "yaw_deg・pitch_deg": "画面の視点（度。br_core の向きへの変換は screen_frame が行う）", "buttons": "ボタンのビット（DASH=1, JUMP=2, CROUCH=4, FIRE=8, ADS=16）"
      },
      "副作用": { "状態": "seq・履歴・予測が進む。送信のパケットが作られる" },
      "エラー": "直列化に失敗した時は godot_error を出して送らない"
    }
    */
    /// 入力を送り、手元の予測に適用する。
    #[func]
    fn send_input(&mut self, move_fwd: f64, move_side: f64, yaw_deg: f64, pitch_deg: f64, buttons: i64) {
        let Some(link) = self.link.as_mut() else {
            return;
        };
        if !link.client.is_connected() {
            return;
        }
        let bits = (buttons & 0xFF) as u8;
        let frame = screen_frame(
            self.next_seq,
            move_fwd as f32,
            move_side as f32,
            yaw_deg as f32,
            pitch_deg as f32,
            bits,
        );
        self.next_seq = self.next_seq.wrapping_add(1);
        self.last_yaw_deg = yaw_deg as f32;
        self.last_pitch_deg = pitch_deg as f32;
        self.predictor.apply_local(frame, &FlatGround);
        push_history(&mut self.history, frame);
        let msg = ClientMessage::Input(protocol::Input {
            frames: redundant_frames(&self.history),
        });
        match protocol::encode(&msg) {
            Ok(bytes) => link.client.send_message(Channel::Input as u8, bytes),
            Err(e) => godot_error!("入力の直列化に失敗しました: {e}"),
        }
    }

    /*
    {
      "責務": { "join_server": "表示名を付けて参加要求（ClientMessage::Join）を command チャンネルで送る" },
      "処理": [
        "表示名の文字数を検査し、空または上限超えなら送らず false",
        "接続済みでなければ送らず false（理由は last_error）",
        "Join（表示名・PROTOCOL_VERSION）を直列化し、command チャンネル（信頼・順序つき）で送る"
      ],
      "引数": { "name": "表示名（1〜24 文字）" },
      "戻り値": { "ok": "送れたら true" },
      "副作用": { "状態": "送信のパケットが作られる。失敗時は last_error に理由が入る" },
      "エラー": "未接続・名前の不正・直列化の失敗は説明を残して false を返す（panic しない）",
      "補足": ["応答（JoinAck）は poll で受け取り、join に入る。参加の受理はそこで分かる"]
    }
    */
    /// 参加要求を送る。
    #[func]
    fn join_server(&mut self, name: GString) -> bool {
        let name = name.to_string();
        if let Err(msg) = validate_join_name(&name) {
            self.last_error = msg;
            return false;
        }
        let Some(link) = self.link.as_mut() else {
            self.last_error = "参加要求を送れません: 未接続です".to_string();
            return false;
        };
        if !link.client.is_connected() {
            self.last_error = "参加要求を送れません: 接続済みではありません".to_string();
            return false;
        }
        let msg = ClientMessage::Join(protocol::Join {
            name,
            protocol_version: protocol::PROTOCOL_VERSION,
        });
        match protocol::encode(&msg) {
            Ok(bytes) => {
                link.client.send_message(Channel::Command as u8, bytes);
                true
            }
            Err(e) => {
                self.last_error = format!("参加要求の直列化に失敗しました: {e}");
                false
            }
        }
    }

    /*
    {
      "責務": { "get_self_state": "自分の状態を辞書で返す（BrWorld の get_self_state と同じキーを含む）" },
      "戻り値": {
        "state": "キーは pos_x・pos_y・pos_z（予測の表示位置）、yaw・pitch（最後に送った視点）、hp・armor（最新のスナップショット）、alive_count、tick（サーバーの tick）、ack_seq、pending、player_id、connected"
      },
      "補足": ["スナップショットに自分が無い間は hp・armor を 0 とする"]
    }
    */
    /// 自分の状態を辞書で返す。
    #[func]
    fn get_self_state(&self) -> VarDictionary {
        let p = self.predictor.display_pos();
        let mut d = VarDictionary::new();
        d.set("pos_x", f64::from(p[0]));
        d.set("pos_y", f64::from(p[1]));
        d.set("pos_z", f64::from(p[2]));
        d.set("yaw", f64::from(self.last_yaw_deg));
        d.set("pitch", f64::from(self.last_pitch_deg));
        let own = self.own_state();
        d.set("hp", i64::from(own.map_or(0, |o| o.hp)));
        d.set("armor", i64::from(own.map_or(0, |o| o.armor)));
        let latest = self.buffer.latest();
        d.set("alive_count", latest.map_or(0, |t| i64::from(t.snapshot.alive)));
        d.set("tick", latest.map_or(0, |t| i64::from(t.snapshot.server_tick)));
        d.set("ack_seq", i64::from(self.predictor.acked()));
        d.set("pending", self.predictor.pending_len() as i64);
        d.set("player_id", self.join.map_or(-1, |j| i64::from(j.player_id)));
        d.set("connected", self.is_connected());
        d
    }

    /*
    {
      "責務": { "tick": "最新のスナップショットのサーバー tick を返す（試合の経過秒の換算に使う）" },
      "戻り値": { "tick": "最新スナップショットの server_tick。スナップショットが無ければ 0" },
      "補足": ["BrWorld の tick と同じ意味（試合の tick）を返す。GameFlow が 60Hz で割って経過秒にする"]
    }
    */
    /// 最新のスナップショットのサーバー tick を返す。無ければ 0。
    #[func]
    fn tick(&self) -> i64 {
        self.buffer
            .latest()
            .map_or(0, |t| i64::from(t.snapshot.server_tick))
    }

    /*
    {
      "責務": { "get_others": "補間した他の参加者の状態を辞書の配列で返す" },
      "戻り値": { "others": "キーは id・position（Vector3）・hp・yaw（度。画面の向き）" },
      "補足": ["描画時刻は now − 100ms。パケットが途切れた時は 250ms まで外挿する（sample_others に従う）"]
    }
    */
    /// 補間した他者の状態を返す。
    #[func]
    fn get_others(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        let self_id = self.join.map(|j| j.player_id);
        for o in sample_others(&self.buffer, self.clock_secs, self_id) {
            let mut dict = VarDictionary::new();
            dict.set("id", i64::from(o.id));
            dict.set("position", Vector3::new(o.pos[0], o.pos[1], o.pos[2]));
            dict.set("hp", i64::from(o.hp));
            // 画面の向き（rotation.y に入れる系）に直して返す
            dict.set("yaw", f64::from(flip_yaw_deg(o.yaw_deg)));
            out.push(&dict);
        }
        out
    }

    /*
    {
      "責務": { "take_events": "前回の呼び出し以降に受けたイベントを辞書の配列で取り出す" },
      "戻り値": { "events": "type は hit・eliminated・picked・storm・match のどれか" },
      "副作用": { "状態": "取り出したイベントは捨てられる" }
    }
    */
    /// 前回以降のイベントを取り出す。
    #[func]
    fn take_events(&mut self) -> Array<VarDictionary> {
        let self_id = self.join.map(|j| j.player_id);
        let mut out = Array::new();
        for msg in self.events.drain(..) {
            if let Some(d) = event_dict(msg, self_id) {
                out.push(&d);
            }
        }
        out
    }

    /*
    {
      "責務": { "loot_spots": "試合開始時の拾得物の一覧を id・item_id・position の辞書の配列で返す" },
      "処理": [
        "JoinAck の map_seed と map_kind から initial_loot_from_seed で一覧を作る",
        "各拾得物を BrWorld.loot_spots と同じキーの辞書にする"
      ],
      "戻り値": { "loot_spots": "拾得物の辞書の配列。参加前（JoinAck の前）は空" },
      "補足": ["拾われた後の除去は呼び出し側（loot_view.gd の remove_picked）が Pickup の pickup_id で行う"]
    }
    */
    /// 試合開始時の拾得物の一覧を返す。
    #[func]
    fn loot_spots(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for item in initial_loot_from_seed(self.map_seed, self.map_kind) {
            let mut dict = VarDictionary::new();
            dict.set("id", i64::from(item.id));
            dict.set("item_id", item.kind.id());
            dict.set(
                "position",
                Vector3::new(item.position[0], item.position[1], item.position[2]),
            );
            out.push(&dict);
        }
        out
    }

    /*
    {
      "責務": { "map_info": "参加した試合の地形の seed と種類を組で返す" },
      "処理": [
        "接続の通信路が無ければ（未接続・切断後は）空の辞書を返す",
        "map_info_values で値を組み立て、参加前（JoinAck の前）は空の辞書を返す"
      ],
      "引数": {},
      "戻り値": { "info": "{ seed: int, kind: int }。seed は map_seed のビット列のため負になることがある。kind は 0 が島、1 が環状道路" }
    }
    */
    /// 地形の seed と種類を返す。
    #[func]
    fn map_info(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let map_seed = self.map_seed.filter(|_| self.link.is_some());
        if let Some((seed, kind)) = map_info_values(map_seed, self.map_kind) {
            dict.set("seed", seed);
            dict.set("kind", kind);
        }
        dict
    }
}

impl BrNetClient {
    /*
    {
      "責務": { "open_link": "アドレスとトークンから接続の通信路を作る（内部用）" },
      "処理": [
        "アドレスを SocketAddr に読む",
        "同じ系統（IPv4・IPv6）の任意ポートの UDP ソケットを作る",
        "トークンを読み、Secure 認証でトランスポートを作る",
        "renet のクライアントを作る"
      ],
      "引数": { "address": "host:port の文字列", "token": "base64 の接続トークン" },
      "戻り値": { "link": "作った通信路", "Err": "失敗の説明" }
    }
    */
    /// 接続の通信路を作る。
    fn open_link(&self, address: &str, token: &str) -> Result<Link, String> {
        let server: SocketAddr = address.trim().parse().map_err(|e| format!("アドレスが不正: {e}"))?;
        let bind = if server.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
        let socket = UdpSocket::bind(bind).map_err(|e| format!("ソケットを作れない: {e}"))?;
        let connect_token = decode_token(token)?;
        let auth = ClientAuthentication::Secure { connect_token };
        let transport = NetcodeClientTransport::new(now_unix(), auth, socket).map_err(|e| format!("通信路を作れない: {e}"))?;
        let client = RenetClient::new(connection_config());
        Ok(Link { client, transport })
    }

    /*
    {
      "責務": { "handle_incoming": "受信した 1 件を読み、参加応答・スナップショット・イベントに振り分ける" },
      "処理": [
        "読めなければ dropped を増やして捨てる",
        "参加応答は join に入れる。スナップショットは on_snapshot に渡す",
        "それ以外はイベントの列に積む（上限を超えれば古いものを捨てる）"
      ],
      "引数": { "bytes": "受信したバイト列" },
      "副作用": { "状態": "join・buffer・predictor・events が変わる" }
    }
    */
    /// 受信した 1 件を振り分ける。
    fn handle_incoming(&mut self, bytes: &[u8]) {
        match protocol::decode_server(bytes) {
            Err(_) => self.dropped += 1,
            Ok(ServerMessage::JoinAck(j)) => {
                self.join = Some(j);
                self.map_seed = Some(j.map_seed);
                self.map_kind = j.map_kind;
            }
            Ok(ServerMessage::Snapshot(s)) => self.on_snapshot(s),
            Ok(other) => {
                if self.events.len() >= EVENT_QUEUE_LIMIT {
                    self.events.pop_front();
                }
                self.events.push_back(other);
            }
        }
    }

    /*
    {
      "責務": { "on_snapshot": "スナップショットを補間用に保存し、自分の分で予測を補正する" },
      "処理": [
        "自分の参加 ID が分かっていて、スナップショットに自分の状態があれば、受理 seq と位置・鉛直速度で補正する",
        "スナップショットをバッファに入れる（古いものは捨てる）"
      ],
      "引数": { "snapshot": "受信したスナップショット" },
      "副作用": { "状態": "predictor と buffer が変わる" }
    }
    */
    /// スナップショットを保存し、自分の分で補正する。
    fn on_snapshot(&mut self, snapshot: Snapshot) {
        if let Some(join) = self.join {
            if let Some(me) = snapshot.players.iter().find(|p| p.id == join.player_id) {
                let pos = protocol::dequantize_position(me.pos);
                let vel_y = protocol::dequantize_vel(me.vel[1]);
                self.predictor.reconcile(snapshot.ack_seq, pos, vel_y, &FlatGround);
            }
        }
        self.buffer.push(self.clock_secs, snapshot);
    }

    /*
    {
      "責務": { "own_state": "最新のスナップショットから自分の 1 人分を探す" },
      "戻り値": { "state": "自分の状態。参加前・スナップショット無しなら None" }
    }
    */
    /// 最新のスナップショットから自分の状態を探す。
    fn own_state(&self) -> Option<PlayerState> {
        let join = self.join?;
        let latest = self.buffer.latest()?;
        latest.snapshot.players.iter().find(|p| p.id == join.player_id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /*
    {
      "責務": { "screen_frame の向きの検査": "送る入力で予測が画面の前方・右へ進むことを確かめる" },
      "処理": ["yaw を変えて前進と右移動を 1 tick 予測し、画面の前方 (-sin, -cos)・右 (cos, -sin) と一致するか比べる"]
    }
    */
    /// 画面基準の前進・右移動が画面の向きへ進む。
    #[test]
    fn screen_frame_moves_along_screen_axes() {
        for yaw in [0.0_f32, 90.0, -135.0] {
            let (s, c) = yaw.to_radians().sin_cos();
            for (fwd, side, want) in [(1.0, 0.0, [-s, -c]), (0.0, 1.0, [c, -s])] {
                let mut p = Predictor::new([0.0; 3]);
                p.apply_local(screen_frame(1, fwd, side, yaw, 0.0, 0), &FlatGround);
                let pos = p.display_pos();
                let len = (pos[0] * pos[0] + pos[2] * pos[2]).sqrt();
                assert!(len > 0.0);
                assert!((pos[0] / len - want[0]).abs() < 0.02 && (pos[2] / len - want[1]).abs() < 0.02, "yaw={yaw} pos={pos:?}");
            }
        }
    }

    /*
    {
      "責務": { "snapshot_at": "テスト用のスナップショットを作る" },
      "引数": { "tick": "サーバー tick", "players": "プレイヤーの列" },
      "戻り値": "スナップショット（ack_seq は tick と同じ値）"
    }
    */
    fn snapshot_at(tick: u32, players: Vec<PlayerState>) -> Snapshot {
        Snapshot {
            server_tick: tick,
            ack_seq: tick,
            alive: 20,
            players,
            own: None,
            storm: None,
        }
    }

    /*
    {
      "責務": { "player_at": "テスト用の 1 人分の状態を作る" },
      "引数": { "id": "プレイヤー ID", "pos": "位置（m）", "vx": "x 方向の速度（m/s）" }
    }
    */
    fn player_at(id: u8, pos: [f32; 3], vx: f32) -> PlayerState {
        PlayerState {
            id,
            pos: protocol::quantize_position(pos),
            yaw: 0,
            pitch: 0,
            vel: [protocol::quantize_vel(vx), 0, 0],
            flags: 0,
            weapon: 0,
            hp: 100,
            armor: 0,
        }
    }

    /// 平地で前へ進む入力（yaw 0、前 1.0）を作る。
    fn forward(seq: u32) -> InputFrame {
        quantize_frame(seq, 1.0, 0.0, 0.0, 0.0, 0)
    }

    #[test]
    fn 補正の閾値の境界() {
        assert_eq!(classify_error(0.0), Correction::Ignore);
        assert_eq!(classify_error(0.05), Correction::Ignore);
        assert_eq!(classify_error(0.0501), Correction::Smooth);
        assert_eq!(classify_error(1.0), Correction::Smooth);
        assert_eq!(classify_error(1.0001), Correction::Snap);
        assert_eq!(classify_error(f32::NAN), Correction::Snap);
    }

    #[test]
    fn 再実行の結果と受理済みの入力の破棄() {
        let mut p = Predictor::new([0.0, 0.0, 0.0]);
        p.apply_local(forward(1), &FlatGround);
        let after1 = p.display_pos();
        p.apply_local(forward(2), &FlatGround);
        p.apply_local(forward(3), &FlatGround);
        let predicted = p.display_pos();
        assert!(predicted[2] > after1[2]);

        // seq 1 まで受理されて、その位置が正しかった場合は表示を動かさない
        let kind = p.reconcile(1, after1, 0.0, &FlatGround);
        assert_eq!(kind, Some(Correction::Ignore));
        assert_eq!(p.pending_len(), 2);
        assert_eq!(p.acked(), 1);
        for (shown, want) in p.display_pos().iter().zip(predicted.iter()) {
            assert!((shown - want).abs() < 1e-4);
        }
    }

    #[test]
    fn 古い受理は無視する() {
        let mut p = Predictor::new([0.0; 3]);
        p.apply_local(forward(1), &FlatGround);
        assert!(p.reconcile(1, [0.0; 3], 0.0, &FlatGround).is_some());
        assert_eq!(p.reconcile(1, [0.0; 3], 0.0, &FlatGround), None);
        assert_eq!(p.reconcile(0, [0.0; 3], 0.0, &FlatGround), None);
    }

    #[test]
    fn 大きな誤差はその場で合わせる() {
        let mut p = Predictor::new([0.0; 3]);
        p.apply_local(forward(1), &FlatGround);
        p.apply_local(forward(2), &FlatGround);
        // サーバーは x を 2m 先と言う（誤差 2m 超）→ Snap
        let server = [2.0, 0.0, 0.0];
        let kind = p.reconcile(1, server, 0.0, &FlatGround);
        assert_eq!(kind, Some(Correction::Snap));
        assert_eq!(p.offset, [0.0; 3]);
        // 受理は seq 1 まで。残りの seq 2 を サーバーの位置から 1 tick 分だけ前へ再実行する
        let step = TICK_DT_SECS * br_core::movement::WALK_SPEED;
        let shown = p.display_pos();
        assert!((shown[0] - 2.0).abs() < 1e-4);
        assert!((shown[2] - step).abs() < 1e-3);
    }

    #[test]
    fn 中くらいの誤差は寄せる() {
        let mut p = Predictor::new([0.0; 3]);
        p.apply_local(forward(1), &FlatGround);
        let before = p.display_pos();
        // 誤差 0.5m 程度の位置をサーバーが返した → Smooth
        let server = [0.0, 0.0, before[2] - 0.5];
        assert_eq!(p.reconcile(1, server, 0.0, &FlatGround), Some(Correction::Smooth));
        // 補正の直後は表示の位置がずれていない
        assert!((p.display_pos()[2] - before[2]).abs() < 1e-4);
        // 0.05 秒で半分、0.1 秒で 0 に寄る
        p.decay(SMOOTH_SECS / 2.0);
        assert!((p.display_pos()[2] - (before[2] - 0.25)).abs() < 1e-3);
        p.decay(SMOOTH_SECS);
        assert!((p.display_pos()[2] - server[2]).abs() < 1e-3);
    }

    #[test]
    fn 冗長送信は直近3件で新しいものが末尾() {
        let mut h = VecDeque::new();
        for seq in 1..=5 {
            push_history(&mut h, forward(seq));
        }
        let sent = redundant_frames(&h);
        assert_eq!(sent.len(), MAX_INPUT_FRAMES);
        let seqs: Vec<u32> = sent.iter().map(|f| f.seq).collect();
        assert_eq!(seqs, vec![3, 4, 5]);
    }

    #[test]
    fn 量子化と入力の変換() {
        let f = quantize_frame(7, 1.0, -1.0, 90.0, 0.0, Buttons::DASH | Buttons::CROUCH);
        assert_eq!(f.seq, 7);
        assert_eq!(f.move_fwd, 127);
        assert_eq!(f.move_side, -127);
        let m = frame_to_move_input(&f);
        assert!((m.move_z - 1.0).abs() < 1e-6);
        assert!((m.move_x + 1.0).abs() < 1e-6);
        assert!((m.yaw - std::f32::consts::FRAC_PI_2).abs() < 0.01);
        assert!(m.dash && m.crouch && !m.jump && !m.open_chute);
        // NaN は 0 として扱う
        assert_eq!(quantize_frame(1, f32::NAN, f32::INFINITY, 0.0, 0.0, 0).move_fwd, 0);
    }

    #[test]
    fn スナップショットは古い順と重複を捨てる() {
        let mut buf = SnapshotBuffer::default();
        assert!(buf.push(0.0, snapshot_at(5, vec![])));
        assert!(!buf.push(0.0, snapshot_at(4, vec![])));
        assert!(!buf.push(0.0, snapshot_at(5, vec![])));
        assert!(buf.push(0.0, snapshot_at(6, vec![])));
        assert_eq!(buf.latest().map(|t| t.snapshot.server_tick), Some(6));
        assert_eq!(buf.len(), 2);
        for tick in 7..=40 {
            buf.push(0.0, snapshot_at(tick, vec![]));
        }
        assert_eq!(buf.len(), SNAPSHOT_BUFFER_LEN);
        assert!(!buf.is_empty());
    }

    #[test]
    fn 他者は前後の2枚で線形に補間する() {
        let mut buf = SnapshotBuffer::default();
        buf.push(1.0, snapshot_at(10, vec![player_at(3, [0.0, 0.0, 0.0], 0.0)]));
        buf.push(1.05, snapshot_at(11, vec![player_at(3, [1.0, 0.0, 0.0], 0.0)]));
        // now 1.125 → 描画時刻 1.025 は 2 枚の中間（t = 0.5）
        let others = sample_others(&buf, 1.125, Some(0));
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].id, 3);
        assert!((others[0].pos[0] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn 途切れた時は速度で外挿し250msで止まる() {
        let mut buf = SnapshotBuffer::default();
        buf.push(1.0, snapshot_at(10, vec![player_at(3, [0.0, 0.0, 0.0], 4.0)]));
        // 描画時刻 1.1（now 1.2）→ 0.1 秒外挿
        let a = sample_others(&buf, 1.2, None);
        assert!((a[0].pos[0] - 0.4).abs() < 1e-3);
        // 描画時刻 1.9（now 2.0）→ 上限の 0.25 秒で止まる
        let b = sample_others(&buf, 2.0, None);
        assert!((b[0].pos[0] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn 自分は他者に含めない_向きは最短で補間する() {
        // 350 度から 10 度へは 360 度の折り返しを通る（中間は 0 度）
        let y = lerp_yaw_deg(350.0, 10.0, 0.5);
        assert!(y < 1e-3 || (360.0 - y) < 1e-3, "中間の向きが {y}");
        let mut buf = SnapshotBuffer::default();
        buf.push(1.0, snapshot_at(1, vec![player_at(0, [0.0; 3], 0.0), player_at(2, [0.0; 3], 0.0)]));
        buf.push(1.05, snapshot_at(2, vec![player_at(0, [0.0; 3], 0.0), player_at(2, [0.0; 3], 0.0)]));
        let others = sample_others(&buf, 1.125, Some(0));
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].id, 2);
    }

    #[test]
    fn 参加の表示名は空と上限超えを弾く() {
        assert!(validate_join_name("").is_err());
        assert!(validate_join_name("a").is_ok());
        let max = "あ".repeat(protocol::MAX_NAME_CHARS);
        assert!(validate_join_name(&max).is_ok());
        let over = "あ".repeat(protocol::MAX_NAME_CHARS + 1);
        assert!(validate_join_name(&over).is_err());
    }

    /*
    {
      "責務": { "勝った時と負けた時の自分の順位は結果表から取る": "勝者は 1 位、脱落者は脱落の順位が渡ることを確かめる" },
      "処理": [
        "勝った時は自分の行の placement（1）が取れる",
        "負けた時は自分の行の placement（3）が取れる",
        "自分の行が無い時と自分の ID が無い時は None（1 位で補わない）"
      ]
    }
    */
    #[test]
    fn 勝った時と負けた時の自分の順位は結果表から取る() {
        let rows = [
            PlacementRow { player_id: 4, placement: 1, kills: 2 },
            PlacementRow { player_id: 7, placement: 3, kills: 0 },
        ];
        assert_eq!(self_placement(&rows, Some(4)), Some(1), "勝った時は 1 位");
        assert_eq!(self_placement(&rows, Some(7)), Some(3), "負けた時は脱落の順位");
        assert_eq!(self_placement(&rows, Some(9)), None, "結果表に無ければ None");
        assert_eq!(self_placement(&rows, None), None, "参加前は None");
    }

    #[test]
    fn 拾得の一覧はシードからworldと同じidになる() {
        use std::collections::BTreeSet;
        let seed = 0x5EED_u64;
        let world = br_core::world::World::new(seed, &[1, 2, 3, 4]).expect("試合を作れる");
        let from_world: BTreeSet<u32> = world.loot_view().iter().map(|v| v.id).collect();
        let from_client: BTreeSet<u32> = initial_loot_from_seed(Some(seed), MapKind::Island)
            .iter()
            .map(|l| l.id)
            .collect();
        assert!(!from_world.is_empty(), "BrWorld の拾得物が 0 件");
        assert!(!from_client.is_empty(), "一覧が 0 件");
        assert_eq!(from_world, from_client);
        assert!(initial_loot_from_seed(None, MapKind::Island).is_empty());
    }

    /*
    {
      "責務": { "拾得の一覧は環状道路でもworldと同じidになる": "環状道路の種類で、クライアントの拾得一覧と World の拾得物の id が一致する" },
      "処理": ["Ring の World を作り、その拾得物の id と initial_loot_from_seed(Some(seed), Ring) の id を比べる"]
    }
    */
    #[test]
    fn 拾得の一覧は環状道路でもworldと同じidになる() {
        use std::collections::BTreeSet;
        let seed = 0x5EED_u64;
        let world = br_core::world::World::new_with_kind(seed, MapKind::Ring, &[1, 2, 3, 4])
            .expect("試合を作れる");
        let from_world: BTreeSet<u32> = world.loot_view().iter().map(|v| v.id).collect();
        let from_client: BTreeSet<u32> = initial_loot_from_seed(Some(seed), MapKind::Ring)
            .iter()
            .map(|l| l.id)
            .collect();
        assert!(!from_world.is_empty(), "BrWorld の拾得物が 0 件");
        assert_eq!(from_world, from_client);
    }

    /*
    {
      "責務": { "地形の情報は参加前は無くseedと種類の番号になる": "map_info_values の値を検査する" },
      "処理": [
        "参加前は None になることを確かめる",
        "Island と Ring が 0 と 1 になり、番号が map_kind_from_code で元に戻ることを確かめる",
        "u64::MAX の seed が i64 を経由して元に戻ることを確かめる"
      ],
      "引数": {},
      "戻り値": {}
    }
    */
    #[test]
    fn 地形の情報は参加前は無くseedと種類の番号になる() {
        use crate::map_bridge::map_kind_from_code;
        assert_eq!(map_info_values(None, MapKind::Island), None);
        assert_eq!(map_info_values(Some(7), MapKind::Island), Some((7, 0)));
        assert_eq!(map_info_values(Some(7), MapKind::Ring), Some((7, 1)));
        for kind in [MapKind::Island, MapKind::Ring] {
            assert_eq!(map_kind_from_code(map_kind_to_code(kind)), Some(kind));
        }
        let (seed, _) = map_info_values(Some(u64::MAX), MapKind::Island).expect("値がある");
        assert_eq!(seed as u64, u64::MAX);
    }

    #[test]
    fn トークンとbase64の読み取り() {
        assert_eq!(decode_base64("Zm9vYmFy"), Some(b"foobar".to_vec()));
        assert_eq!(decode_base64("Zm9vYg=="), Some(b"foob".to_vec()));
        assert_eq!(decode_base64("@@"), None);
        assert!(decode_token("").is_err());
        assert!(decode_token("not-a-token!").is_err());
    }
}
