//! 通信プロトコルの型・量子化・直列化（W4-1）。
//! design.md 6.3 の全メッセージ型を serde で定義し、postcard で直列化する。位置・角度は量子化して小さくする。

/*
{
  "責務": { "protocol": "通信メッセージの型・量子化・直列化・受信時の検査を集める" },
  "補足": [
    "位置は島の中心を原点とし、16bit・0.02m 単位（範囲 ±655.36m）。誤差は軸ごとに 0.01m 以内",
    "yaw は 8bit（360 度を 256 分割）、pitch は 8bit（-90〜90 度）。入力の視点は 16bit",
    "速度は各軸 i8・0.5m/s 単位（±63.5m/s。自由落下 40m/s を含む）",
    "直列化は postcard。不正なバイト列は Err を返し、panic しない"
  ]
}
*/

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::map::MapKind;

/// 現在のプロトコル版。Join で照合し、異なれば拒否する。
pub const PROTOCOL_VERSION: u16 = 2;
/// 1 ルームの最大人数（スナップショットの上限）。
pub const MAX_PLAYERS: usize = 20;
/// 表示名の最大文字数。
pub const MAX_NAME_CHARS: usize = 24;
/// 1 つの Input に載せる入力の最大件数（直近3件）。
pub const MAX_INPUT_FRAMES: usize = 3;
/// 位置の量子化単位（m）。
pub const POS_STEP_M: f32 = 0.02;
/// 位置の量子化で、0 に対応する 16bit 値（島の中心）。
const POS_ZERO_CODE: i32 = 32768;
/// 速度の量子化単位（m/s）。
pub const VEL_STEP_MPS: f32 = 0.5;
/// スナップショットの大きさの目標上限（バイト）。
pub const SNAPSHOT_MAX_BYTES: usize = 1200;

/*
{
  "責務": { "ProtocolError": "プロトコルの直列化・検査で起きた失敗を表す" },
  "補足": ["Decode は postcard が読めなかった場合", "Trailing は末尾に余分なバイトがあった場合"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// 直列化に失敗した（通常は起きない）。
    Encode(String),
    /// バイト列を型として読めなかった。
    Decode(String),
    /// 末尾に読み切れなかったバイトがある。
    Trailing(usize),
    /// 表示名が空、または最大文字数を超えている。
    BadName,
    /// プロトコル版が一致しない。
    VersionMismatch { expected: u16, got: u16 },
    /// 人数・入力件数などが上限を超えている。
    TooMany { what: &'static str, count: usize },
    /// 浮動小数が NaN・無限大である。
    NonFinite,
}

impl fmt::Display for ProtocolError {
    /// 処理: 失敗の種類を人が読める日本語の文にする。
    /// 引数: `f` 書き込み先。戻り値: 書き込み結果。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::Encode(m) => write!(f, "直列化に失敗: {m}"),
            ProtocolError::Decode(m) => write!(f, "復号に失敗: {m}"),
            ProtocolError::Trailing(n) => write!(f, "末尾に {n} バイトの余分がある"),
            ProtocolError::BadName => write!(f, "表示名が空、または {MAX_NAME_CHARS} 文字を超えている"),
            ProtocolError::VersionMismatch { expected, got } => {
                write!(f, "プロトコル版が不一致（期待 {expected}・受信 {got}）")
            }
            ProtocolError::TooMany { what, count } => write!(f, "{what} が上限を超えている（{count}）"),
            ProtocolError::NonFinite => write!(f, "浮動小数が NaN または無限大"),
        }
    }
}

impl std::error::Error for ProtocolError {}

/*
{
  "責務": { "QuantPos": "島内の位置 1 点を 16bit 3 軸で表す" },
  "フィールド": { "x・y・z": "0.02m 単位。値 = (code - 32768) * 0.02" },
  "補足": ["量子化は quantize_position、復元は dequantize_position で行う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantPos {
    pub x: u16,
    pub y: u16,
    pub z: u16,
}

/*
{
  "責務": { "quantize_position": "実数の位置（m）を量子化された 3 軸の値に変換する" },
  "処理": "0.02m 単位で四捨五入し、32768 を原点に足す。範囲外は端に丸める",
  "引数": { "pos": "x・y・z の位置（m）" },
  "戻り値": "量子化された位置",
  "エラー": "NaN は 0 相当の値になる（呼び出し側で有限性を確認する）"
}
*/
pub fn quantize_position(pos: [f32; 3]) -> QuantPos {
    QuantPos {
        x: quantize_axis(pos[0]),
        y: quantize_axis(pos[1]),
        z: quantize_axis(pos[2]),
    }
}

/*
{
  "責務": { "dequantize_position": "量子化された位置を実数の位置（m）に戻す" },
  "処理": "(code - 32768) * 0.02 を各軸で計算する",
  "引数": { "q": "量子化された位置" },
  "戻り値": "x・y・z の位置（m）"
}
*/
pub fn dequantize_position(q: QuantPos) -> [f32; 3] {
    [
        dequantize_axis(q.x),
        dequantize_axis(q.y),
        dequantize_axis(q.z),
    ]
}

/// 1 軸の位置を 16bit に量子化する（内部用）。範囲外は 0〜65535 に丸める。
fn quantize_axis(v: f32) -> u16 {
    // 整数へ変換する前に浮動小数の範囲で丸める（巨大値の整数化による溢れを防ぐ）
    let code = (v / POS_STEP_M).round() + POS_ZERO_CODE as f32;
    code.clamp(0.0, u16::MAX as f32) as u16
}

/// 1 軸の 16bit 値を位置（m）に戻す（内部用）。
fn dequantize_axis(code: u16) -> f32 {
    (code as i32 - POS_ZERO_CODE) as f32 * POS_STEP_M
}

/// 角度（度）を 8bit に量子化する。yaw 用（0〜360 度を 256 分割、折り返しあり）。
pub fn quantize_yaw8(deg: f32) -> u8 {
    // 360 度を 256 分割し、剰余で 0〜255 に折り返す
    let steps = (deg / 360.0 * 256.0).round() as i64;
    steps.rem_euclid(256) as u8
}

/// 8bit の yaw を角度（度、0 以上 360 未満）に戻す。
pub fn dequantize_yaw8(code: u8) -> f32 {
    code as f32 * 360.0 / 256.0
}

/// 角度（度）を 8bit に量子化する。pitch 用（-90〜90 度を 0〜255 に線形に割り当てる）。
pub fn quantize_pitch8(deg: f32) -> u8 {
    let t = ((deg + 90.0) / 180.0 * 255.0).round();
    t.clamp(0.0, 255.0) as u8
}

/// 8bit の pitch を角度（度、-90〜90）に戻す。
pub fn dequantize_pitch8(code: u8) -> f32 {
    code as f32 * 180.0 / 255.0 - 90.0
}

/// 角度（度）を 16bit に量子化する。入力の視点用（0〜360 度を 65536 分割、折り返しあり）。
pub fn quantize_angle16(deg: f32) -> u16 {
    let steps = (deg / 360.0 * 65536.0).round() as i64;
    steps.rem_euclid(65536) as u16
}

/// 16bit の角度を度（0 以上 360 未満）に戻す。
pub fn dequantize_angle16(code: u16) -> f32 {
    code as f32 * 360.0 / 65536.0
}

/// 速度（m/s）を i8 に量子化する（0.5m/s 単位、±127 で飽和）。
pub fn quantize_vel(v: f32) -> i8 {
    let t = (v / VEL_STEP_MPS).round();
    t.clamp(-127.0, 127.0) as i8
}

/// i8 の速度を m/s に戻す。
pub fn dequantize_vel(code: i8) -> f32 {
    code as f32 * VEL_STEP_MPS
}

/*
{
  "責務": { "QuantCircle": "ストームの円（中心・半径）を量子化して表す" },
  "フィールド": { "cx・cz": "中心の位置（QuantPos と同じ 0.02m 単位、高さは使わない）", "r": "半径（0.02m 単位）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantCircle {
    pub cx: u16,
    pub cz: u16,
    pub r: u16,
}

/*
{
  "責務": { "MatchPhase": "試合の状態（降下・探索・結果）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchPhase {
    /// 降下中（バス・降下の段階）。
    Drop,
    /// 地上での探索。
    Play,
    /// 試合の結果が出た。
    Result,
}

/*
{
  "責務": { "BodyPart": "被弾した部位（damage.rs の倍率と対応）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyPart {
    Body,
    Limb,
    Head,
}

/*
{
  "責務": { "DisconnectReason": "切断の理由（双方向に通知する）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisconnectReason {
    /// 自分から退出した。
    Left,
    /// 管理者などにより切断された。
    Kicked,
    /// 応答が途絶えた。
    Timeout,
    /// 不正な入力などプロトコル違反。
    ProtocolViolation,
    /// サーバーが終了した。
    ServerShutdown,
}

/*
{
  "責務": { "Join": "クライアントが参加を要求する（command チャンネル・信頼）" },
  "フィールド": {
    "name": "表示名（24 文字以内、空不可）",
    "protocol_version": "クライアントのプロトコル版"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Join {
    pub name: String,
    pub protocol_version: u16,
}

impl Join {
    /// 処理: 表示名の文字数と、プロトコル版が `PROTOCOL_VERSION` と一致するかを検査する。
    /// 引数: なし。戻り値: 問題が無ければ Ok。
    /// エラー: 名前が不正なら `BadName`、版が違えば `VersionMismatch`。
    pub fn validate(&self) -> Result<(), ProtocolError> {
        let n = self.name.chars().count();
        if n == 0 || n > MAX_NAME_CHARS {
            return Err(ProtocolError::BadName);
        }
        if self.protocol_version != PROTOCOL_VERSION {
            return Err(ProtocolError::VersionMismatch {
                expected: PROTOCOL_VERSION,
                got: self.protocol_version,
            });
        }
        Ok(())
    }
}

/*
{
  "責務": { "JoinAck": "サーバーが参加を受理し、自分の ID とマップ情報を返す（event チャンネル・信頼）" },
  "フィールド": {
    "player_id": "自分のプレイヤー ID",
    "room_id": "割り当てたルームの番号",
    "map_seed": "地形・配置を再現する乱数種",
    "map_kind": "地形の種類（島か環状道路か）。map_seed と合わせて地形を再現する",
    "start_tick": "試合開始の tick"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinAck {
    pub player_id: u8,
    pub room_id: u32,
    pub map_seed: u64,
    pub map_kind: MapKind,
    pub start_tick: u32,
}

/*
{
  "責務": { "Buttons": "入力のボタン状態（ビットの集合）" },
  "フィールド": { "bits": "DASH=1, JUMP=2, CROUCH=4, FIRE=8, ADS=16 のビット" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Buttons {
    pub bits: u8,
}

impl Buttons {
    /// ダッシュ。
    pub const DASH: u8 = 1;
    /// ジャンプ。
    pub const JUMP: u8 = 2;
    /// しゃがみ。
    pub const CROUCH: u8 = 4;
    /// 射撃。
    pub const FIRE: u8 = 8;
    /// 覗き込み（ADS）。
    pub const ADS: u8 = 16;

    /// 処理: 指定のビットが立っているかを返す。
    /// 引数: `bit` 調べるビット（`Buttons` の定数）。戻り値: 立っていれば true。
    pub fn has(&self, bit: u8) -> bool {
        self.bits & bit != 0
    }
}

/*
{
  "責務": { "InputFrame": "1 tick 分の入力（移動・視点・ボタン）" },
  "フィールド": {
    "seq": "入力の通し番号",
    "move_fwd・move_side": "前後・左右の移動（-127〜127 を -1.0〜1.0 に対応）",
    "yaw・pitch": "視点。yaw は 16bit（quantize_angle16）、pitch は 8bit（quantize_pitch8）",
    "buttons": "ボタン状態"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputFrame {
    pub seq: u32,
    pub move_fwd: i8,
    pub move_side: i8,
    pub yaw: u16,
    pub pitch: u8,
    pub buttons: Buttons,
}

/*
{
  "責務": { "Input": "クライアントが毎 tick の入力を送る（input チャンネル・非信頼）" },
  "フィールド": { "frames": "直近の入力（最新を末尾に置く。1〜3 件、冗長に送って欠落を補う）" }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub frames: Vec<InputFrame>,
}

/*
{
  "責務": { "Command": "クライアントからの操作要求（command チャンネル・信頼）" },
  "補足": ["拾う・回復使用・武器切替・リロード・開傘・再戦希望を 1 つの列挙に入れる"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    /// 拾得物を拾う（拾得物の ID を指定する）。
    Pickup { pickup_id: u32 },
    /// 回復アイテムを使う（所持スロット番号を指定する）。
    UseHeal { slot: u8 },
    /// 武器を切り替える（武器スロット番号を指定する）。
    SwitchWeapon { slot: u8 },
    /// リロードする。
    Reload,
    /// パラシュートを開く。
    OpenChute,
    /// 再戦を希望する。
    RematchRequest,
}

/*
{
  "責務": { "ClientMessage": "クライアントからサーバーへ送るメッセージの全種類" }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    Join(Join),
    Input(Input),
    Command(Command),
}

/*
{
  "責務": { "PlayerState": "スナップショットに載る他プレイヤー 1 人分の状態（20Hz）" },
  "フィールド": {
    "id": "プレイヤー ID",
    "pos": "位置（QuantPos）",
    "yaw・pitch": "視点（8bit）",
    "vel": "速度 x・y・z（i8、0.5m/s 単位）",
    "flags": "状態フラグ（生存・しゃがみ・落下・パラシュート・回復中のビット）",
    "weapon": "武器 ID（config::WEAPON_IDS の添字）",
    "hp・armor": "体力・防具（8bit）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: u8,
    pub pos: QuantPos,
    pub yaw: u8,
    pub pitch: u8,
    pub vel: [i8; 3],
    pub flags: u8,
    pub weapon: u8,
    pub hp: u8,
    pub armor: u8,
}

/*
{
  "責務": { "OwnDetail": "自分だけに送る弾数・所持品（変化した時だけ送る）" },
  "フィールド": {
    "ammo": "弾数（AMMO_IDS の順）",
    "items": "所持品（スロット番号・アイテム ID の添字・個数）"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnDetail {
    pub ammo: [u16; 4],
    pub items: Vec<ItemSlot>,
}

/*
{
  "責務": { "ItemSlot": "所持品 1 スロット分" },
  "フィールド": { "item": "アイテム ID（config の ID 一覧の添字）", "count": "個数" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSlot {
    pub item: u8,
    pub count: u8,
}

/*
{
  "責務": { "StormState": "スナップショットに載るストームの現在の円・次の円・縮小までの残り tick" },
  "フィールド": {
    "current・next": "現在の円と次の円",
    "ticks_to_shrink": "縮小開始までの残り tick",
    "stage": "段階番号"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StormState {
    pub current: QuantCircle,
    pub next: QuantCircle,
    pub ticks_to_shrink: u32,
    pub stage: u8,
}

/*
{
  "責務": { "Snapshot": "サーバーが 20Hz で送る世界の要約（snapshot チャンネル・非信頼）" },
  "フィールド": {
    "server_tick": "サーバーの tick（時刻合わせ用）",
    "ack_seq": "この受信者の受理済み入力 seq（補正用）",
    "alive": "生存者数",
    "players": "他プレイヤーの状態（最大 MAX_PLAYERS 人）",
    "own": "自分の弾数・所持品。変化した時だけ入れる",
    "storm": "ストーム。変化した時だけ入れる"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub server_tick: u32,
    pub ack_seq: u32,
    pub alive: u8,
    pub players: Vec<PlayerState>,
    pub own: Option<OwnDetail>,
    pub storm: Option<StormState>,
}

/*
{
  "責務": { "HitEvent": "被弾の通知（event チャンネル・信頼。当事者のみに送る）" },
  "フィールド": {
    "attacker・victim": "射手・被弾者の ID",
    "damage": "ダメージ（防具を含む最終値）",
    "part": "被弾部位",
    "dir": "射手から被弾者へ向かう水平の向き（8bit の yaw と同じ量子化。0=+z、64=+x、128=-z、192=-x）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HitEvent {
    pub attacker: u8,
    pub victim: u8,
    pub damage: u16,
    pub part: BodyPart,
    pub dir: u8,
}

/*
{
  "責務": { "KillEvent": "撃破の通知（event チャンネル・信頼。全員に送る）" },
  "フィールド": {
    "killer・victim": "撃破者・脱落者の ID",
    "placement": "脱落者の順位",
    "weapon": "使用武器の ID（config::WEAPON_IDS の添字）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillEvent {
    pub killer: u8,
    pub victim: u8,
    pub placement: u8,
    pub weapon: u8,
}

/*
{
  "責務": { "PickupEvent": "拾得物の消滅と、拾った人の通知（event チャンネル・信頼）" },
  "フィールド": {
    "pickup_id": "拾得物の ID",
    "picker": "拾った人の ID",
    "contents": "中身（拾った本人にだけ入れる。他の人には None）"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickupEvent {
    pub pickup_id: u32,
    pub picker: u8,
    pub contents: Option<ItemSlot>,
}

/*
{
  "責務": { "StormEvent": "ストームの段階変化の通知（event チャンネル・信頼。全員に送る）" },
  "フィールド": {
    "stage": "段階番号",
    "center_x・center_z": "次の円の中心（m）",
    "radius": "次の円の半径（m）",
    "shrink_start_tick": "縮小を開始する tick"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StormEvent {
    pub stage: u8,
    pub center_x: f32,
    pub center_z: f32,
    pub radius: f32,
    pub shrink_start_tick: u32,
}

/*
{
  "責務": { "PlacementRow": "結果表の 1 行（順位・キル数）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementRow {
    pub player_id: u8,
    pub placement: u8,
    pub kills: u8,
}

/*
{
  "責務": { "MatchEvent": "試合の状態変化・勝者・結果表の通知（event チャンネル・信頼。全員に送る）" },
  "フィールド": {
    "phase": "新しい状態",
    "winner": "勝者の ID（結果の時のみ）",
    "results": "結果表（結果の時のみ。最大 MAX_PLAYERS 行）"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchEvent {
    pub phase: MatchPhase,
    pub winner: Option<u8>,
    pub results: Vec<PlacementRow>,
}

/*
{
  "責務": { "Disconnect": "切断の理由を双方向に伝える（renet の切断に添える）" },
  "フィールド": { "reason": "切断の理由" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disconnect {
    pub reason: DisconnectReason,
}

/*
{
  "責務": { "ServerMessage": "サーバーからクライアントへ送るメッセージの全種類" }
}
*/
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMessage {
    JoinAck(JoinAck),
    Snapshot(Snapshot),
    Hit(HitEvent),
    Kill(KillEvent),
    Pickup(PickupEvent),
    Storm(StormEvent),
    Match(MatchEvent),
}

/*
{
  "責務": { "Channel": "design.md 6.2 のチャンネル番号（renet の channel_id に使う）" },
  "補足": ["数値は design.md 6.2 と一致させる"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// 0: クライアント→サーバーの入力（非信頼）。
    Input = 0,
    /// 1: サーバー→クライアントのスナップショット（非信頼）。
    Snapshot = 1,
    /// 2: サーバー→クライアントのイベント（信頼・順序つき）。
    Event = 2,
    /// 3: クライアント→サーバーのコマンド（信頼・順序つき）。
    Command = 3,
}

/*
{
  "責務": { "encode": "任意のメッセージを postcard のバイト列にする" },
  "引数": { "msg": "直列化する値" },
  "戻り値": "バイト列。失敗時は Encode",
  "補足": ["送信前に ClientMessage・ServerMessage 側の検査は行わない（送る側の責任）"]
}
*/
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, ProtocolError> {
    postcard::to_allocvec(msg).map_err(|e| ProtocolError::Encode(e.to_string()))
}

/*
{
  "責務": { "decode_client": "クライアントから届いたバイト列を検査付きで ClientMessage に読む" },
  "処理": "postcard で読み、末尾の余りを確認し、型ごとの上限と Join の検査を行う",
  "引数": { "bytes": "受信したバイト列" },
  "戻り値": "検査を通った ClientMessage",
  "エラー": "読めない・余りがある・上限超過・版不一致・NaN は ProtocolError を返す（panic しない）"
}
*/
pub fn decode_client(bytes: &[u8]) -> Result<ClientMessage, ProtocolError> {
    let msg: ClientMessage = decode_exact(bytes)?;
    match &msg {
        ClientMessage::Join(j) => j.validate()?,
        ClientMessage::Input(i) => {
            if i.frames.is_empty() || i.frames.len() > MAX_INPUT_FRAMES {
                return Err(ProtocolError::TooMany {
                    what: "入力件数",
                    count: i.frames.len(),
                });
            }
        }
        ClientMessage::Command(_) => {}
    }
    Ok(msg)
}

/*
{
  "責務": { "decode_server": "サーバーから届いたバイト列を検査付きで ServerMessage に読む" },
  "処理": "postcard で読み、末尾の余りを確認し、人数・イベントの値の上限と有限性を検査する",
  "引数": { "bytes": "受信したバイト列" },
  "戻り値": "検査を通った ServerMessage",
  "エラー": "読めない・余りがある・上限超過・NaN は ProtocolError を返す（panic しない）"
}
*/
pub fn decode_server(bytes: &[u8]) -> Result<ServerMessage, ProtocolError> {
    let msg: ServerMessage = decode_exact(bytes)?;
    match &msg {
        ServerMessage::Snapshot(s) if s.players.len() > MAX_PLAYERS => {
            return Err(ProtocolError::TooMany {
                what: "スナップショットの人数",
                count: s.players.len(),
            });
        }
        ServerMessage::Storm(e) if !(e.center_x.is_finite() && e.center_z.is_finite() && e.radius.is_finite()) => {
            return Err(ProtocolError::NonFinite);
        }
        ServerMessage::Match(m) if m.results.len() > MAX_PLAYERS => {
            return Err(ProtocolError::TooMany {
                what: "結果表の行数",
                count: m.results.len(),
            });
        }
        _ => {}
    }
    Ok(msg)
}

/*
{
  "責務": { "decode_exact": "バイト列を型 T に読み、末尾に余りが無いことを確かめる（内部用）" },
  "引数": { "bytes": "読むバイト列" },
  "戻り値": "読めた値。失敗時は Decode か Trailing",
  "補足": ["postcard::take_from_bytes で読み、残りの長さを見る"]
}
*/
fn decode_exact<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, ProtocolError> {
    let (value, rest) = postcard::take_from_bytes::<T>(bytes)
        .map_err(|e| ProtocolError::Decode(e.to_string()))?;
    if !rest.is_empty() {
        return Err(ProtocolError::Trailing(rest.len()));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用: 20 人分の全項目が埋まったスナップショットを作る。
    fn full_snapshot() -> Snapshot {
        let players = (0..MAX_PLAYERS as u8)
            .map(|i| PlayerState {
                id: i,
                pos: quantize_position([-399.99, 45.123, 399.99]),
                yaw: 255,
                pitch: 0,
                vel: [-127, 127, -40],
                flags: 0xFF,
                weapon: 3,
                hp: 100,
                armor: 100,
            })
            .collect();
        Snapshot {
            server_tick: u32::MAX,
            ack_seq: u32::MAX,
            alive: MAX_PLAYERS as u8,
            players,
            own: Some(OwnDetail {
                ammo: [999, 999, 999, 999],
                items: vec![ItemSlot { item: 3, count: 255 }; 8],
            }),
            storm: Some(StormState {
                current: QuantCircle { cx: 32768, cz: 32768, r: u16::MAX },
                next: QuantCircle { cx: 1, cz: 2, r: 3 },
                ticks_to_shrink: u32::MAX,
                stage: 6,
            }),
        }
    }

    #[test]
    fn protocol_position_roundtrip_within_two_cm() {
        // 島全体（±400m）を格子状に走査して、誤差が 0.02m 以下になることを確かめる
        let mut worst = 0.0f32;
        for ix in -40..=40 {
            for iy in 0..=12 {
                for iz in -40..=40 {
                    let p = [ix as f32 * 10.0 + 0.0137, iy as f32 * 2.5 + 0.0071, iz as f32 * 10.0 - 0.0093];
                    let back = dequantize_position(quantize_position(p));
                    let d = ((back[0] - p[0]).powi(2) + (back[1] - p[1]).powi(2) + (back[2] - p[2]).powi(2)).sqrt();
                    worst = worst.max(d);
                }
            }
        }
        assert!(worst <= 0.02, "位置の最大誤差 {worst} m");
    }

    #[test]
    fn protocol_position_origin_and_clamp() {
        assert_eq!(quantize_position([0.0, 0.0, 0.0]), QuantPos { x: 32768, y: 32768, z: 32768 });
        // 範囲外は端に丸められ、panic しない
        let q = quantize_position([1.0e9, -1.0e9, f32::INFINITY]);
        assert_eq!((q.x, q.y, q.z), (u16::MAX, 0, u16::MAX));
    }

    #[test]
    fn protocol_angles_roundtrip_error_bounds() {
        // yaw は 360/256 の半分以内、pitch は 180/255 の半分以内
        for i in 0..3600 {
            let deg = i as f32 * 0.1;
            let back = dequantize_yaw8(quantize_yaw8(deg));
            let d = (back - deg).abs();
            let d = d.min(360.0 - d);
            assert!(d <= 360.0 / 256.0 / 2.0 + 1e-3, "yaw {deg} → {back}");
        }
        for i in 0..=180 {
            let deg = i as f32 - 90.0;
            let back = dequantize_pitch8(quantize_pitch8(deg));
            assert!((back - deg).abs() <= 180.0 / 255.0 / 2.0 + 1e-3, "pitch {deg} → {back}");
        }
        // 16bit の入力視点
        let back = dequantize_angle16(quantize_angle16(123.456));
        assert!((back - 123.456).abs() <= 360.0 / 65536.0);
        // 速度は 0.5m/s 単位で ±63.5m/s まで。自由落下 40m/s は表せる
        assert!((dequantize_vel(quantize_vel(40.0)) - 40.0).abs() <= VEL_STEP_MPS / 2.0 + 1e-6);
        assert_eq!(quantize_vel(1000.0), 127);
    }

    #[test]
    fn protocol_snapshot_20_players_within_1200_bytes() {
        let bytes = encode(&ServerMessage::Snapshot(full_snapshot())).expect("直列化");
        assert!(bytes.len() <= SNAPSHOT_MAX_BYTES, "スナップショット {} バイト", bytes.len());
        // 実測値を残すため、表示する（cargo test -- --nocapture で見える）
        println!("protocol: 20 人スナップショット = {} バイト", bytes.len());
    }

    #[test]
    fn protocol_roundtrip_all_client_messages() {
        let msgs = vec![
            ClientMessage::Join(Join { name: "テスト名".into(), protocol_version: PROTOCOL_VERSION }),
            ClientMessage::Input(Input {
                frames: vec![InputFrame {
                    seq: 7,
                    move_fwd: -127,
                    move_side: 127,
                    yaw: quantize_angle16(10.0),
                    pitch: quantize_pitch8(-30.0),
                    buttons: Buttons { bits: Buttons::FIRE | Buttons::ADS },
                }],
            }),
            ClientMessage::Command(Command::Pickup { pickup_id: 42 }),
            ClientMessage::Command(Command::UseHeal { slot: 1 }),
            ClientMessage::Command(Command::SwitchWeapon { slot: 2 }),
            ClientMessage::Command(Command::Reload),
            ClientMessage::Command(Command::OpenChute),
            ClientMessage::Command(Command::RematchRequest),
        ];
        for m in msgs {
            let bytes = encode(&m).expect("直列化");
            assert_eq!(decode_client(&bytes).expect("復号"), m);
        }
    }

    #[test]
    fn protocol_roundtrip_all_server_messages() {
        let msgs = vec![
            ServerMessage::JoinAck(JoinAck {
                player_id: 3,
                room_id: 9,
                map_seed: u64::MAX,
                map_kind: MapKind::Ring,
                start_tick: 120,
            }),
            ServerMessage::Snapshot(full_snapshot()),
            ServerMessage::Hit(HitEvent { attacker: 1, victim: 2, damage: 35, part: BodyPart::Head, dir: 64 }),
            ServerMessage::Kill(KillEvent { killer: 1, victim: 2, placement: 5, weapon: 0 }),
            ServerMessage::Pickup(PickupEvent {
                pickup_id: 100,
                picker: 1,
                contents: Some(ItemSlot { item: 2, count: 3 }),
            }),
            ServerMessage::Pickup(PickupEvent { pickup_id: 101, picker: 1, contents: None }),
            ServerMessage::Storm(StormEvent { stage: 2, center_x: 10.5, center_z: -20.25, radius: 200.0, shrink_start_tick: 3600 }),
            ServerMessage::Match(MatchEvent {
                phase: MatchPhase::Result,
                winner: Some(4),
                results: vec![PlacementRow { player_id: 4, placement: 1, kills: 3 }],
            }),
        ];
        for m in msgs {
            let bytes = encode(&m).expect("直列化");
            assert_eq!(decode_server(&bytes).expect("復号"), m);
        }
    }

    #[test]
    fn protocol_disconnect_roundtrip() {
        let d = Disconnect { reason: DisconnectReason::ServerShutdown };
        let bytes = encode(&d).expect("直列化");
        assert_eq!(postcard::from_bytes::<Disconnect>(&bytes).expect("復号"), d);
    }

    #[test]
    fn protocol_rejects_garbage_without_panic() {
        // 空・短い・長さだけ巨大・ランダムに近い列を両方向で読んでも、Err を返すか正しく読めるだけ
        let mut seed: u32 = 12345;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        };
        for len in 0..200usize {
            for _ in 0..50 {
                let buf: Vec<u8> = (0..len).map(|_| next()).collect();
                let _ = decode_client(&buf);
                let _ = decode_server(&buf);
            }
        }
        assert!(decode_client(&[]).is_err());
        assert!(decode_server(&[]).is_err());
        // 巨大な長さ指定（Vec の長さが末尾を超える）
        assert!(decode_server(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F]).is_err());
        // 存在しない列挙値
        assert!(decode_client(&[0x09]).is_err());
    }

    #[test]
    fn protocol_rejects_trailing_bytes() {
        let mut bytes = encode(&ClientMessage::Command(Command::Reload)).expect("直列化");
        bytes.push(0);
        assert_eq!(decode_client(&bytes), Err(ProtocolError::Trailing(1)));
    }

    #[test]
    fn protocol_rejects_bad_join() {
        let empty = encode(&ClientMessage::Join(Join { name: String::new(), protocol_version: PROTOCOL_VERSION })).expect("直列化");
        assert_eq!(decode_client(&empty), Err(ProtocolError::BadName));
        let long = "あ".repeat(MAX_NAME_CHARS + 1);
        let bytes = encode(&ClientMessage::Join(Join { name: long, protocol_version: PROTOCOL_VERSION })).expect("直列化");
        assert_eq!(decode_client(&bytes), Err(ProtocolError::BadName));
        let ok = "あ".repeat(MAX_NAME_CHARS);
        let bytes = encode(&ClientMessage::Join(Join { name: ok, protocol_version: PROTOCOL_VERSION })).expect("直列化");
        assert!(decode_client(&bytes).is_ok());
        let bytes = encode(&ClientMessage::Join(Join { name: "a".into(), protocol_version: 99 })).expect("直列化");
        assert!(matches!(decode_client(&bytes), Err(ProtocolError::VersionMismatch { .. })));
    }

    /*
    {
      "責務": { "join_ack_map_kind_roundtrip": "JoinAck の地形の種類が両方とも直列化と復号で往復する" },
      "処理": ["Island と Ring の JoinAck を encode し、decode_server で同じ値に戻ることを確かめる"]
    }
    */
    #[test]
    fn join_ack_map_kind_roundtrip() {
        for kind in [MapKind::Island, MapKind::Ring] {
            let ack = JoinAck {
                player_id: 1,
                room_id: 2,
                map_seed: 0xABCD,
                map_kind: kind,
                start_tick: 5,
            };
            let bytes = encode(&ServerMessage::JoinAck(ack)).expect("直列化");
            assert_eq!(
                decode_server(&bytes).expect("復号"),
                ServerMessage::JoinAck(ack)
            );
        }
    }

    /*
    {
      "責務": { "protocol_rejects_old_version": "旧版（1）の Join は VersionMismatch で拒否し、現行版（2）は受理する" },
      "処理": ["版 1 の Join を復号すると expected 2・got 1 の VersionMismatch になることを確かめる", "現行版の Join は受理されることを確かめる"]
    }
    */
    #[test]
    fn protocol_rejects_old_version() {
        assert_eq!(PROTOCOL_VERSION, 2);
        let old = ClientMessage::Join(Join {
            name: "a".into(),
            protocol_version: 1,
        });
        let old = encode(&old).expect("直列化");
        assert_eq!(
            decode_client(&old),
            Err(ProtocolError::VersionMismatch {
                expected: 2,
                got: 1
            })
        );
        let now = ClientMessage::Join(Join {
            name: "a".into(),
            protocol_version: PROTOCOL_VERSION,
        });
        let now = encode(&now).expect("直列化");
        assert!(decode_client(&now).is_ok());
    }

    #[test]
    fn protocol_rejects_bad_input_frame_count() {
        let none = encode(&ClientMessage::Input(Input { frames: vec![] })).expect("直列化");
        assert!(matches!(decode_client(&none), Err(ProtocolError::TooMany { .. })));
        let frame = InputFrame {
            seq: 1,
            move_fwd: 0,
            move_side: 0,
            yaw: 0,
            pitch: 0,
            buttons: Buttons { bits: 0 },
        };
        let four = encode(&ClientMessage::Input(Input { frames: vec![frame; MAX_INPUT_FRAMES + 1] })).expect("直列化");
        assert!(matches!(decode_client(&four), Err(ProtocolError::TooMany { .. })));
    }

    #[test]
    fn protocol_rejects_too_many_players_and_nan() {
        let mut s = full_snapshot();
        s.players.push(s.players[0]);
        let bytes = encode(&ServerMessage::Snapshot(s)).expect("直列化");
        assert!(matches!(decode_server(&bytes), Err(ProtocolError::TooMany { .. })));

        let storm = ServerMessage::Storm(StormEvent {
            stage: 1,
            center_x: f32::NAN,
            center_z: 0.0,
            radius: 1.0,
            shrink_start_tick: 0,
        });
        let bytes = encode(&storm).expect("直列化");
        assert_eq!(decode_server(&bytes), Err(ProtocolError::NonFinite));
    }

    #[test]
    fn protocol_error_display_is_japanese() {
        let e = ProtocolError::Trailing(3);
        assert!(e.to_string().contains("3"));
    }
}
