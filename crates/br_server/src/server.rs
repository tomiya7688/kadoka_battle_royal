//! server モジュール: UDP（renet・netcode）の待受、60Hz の固定 tick ループ、4 チャンネルの送受信、
//! 20Hz のスナップショット送信、接続・切断の処理、停止（Ctrl+C・SIGTERM）、tick 時間の統計。
//! 試合の中身は `RoomHost`（room.rs の RoomManager が実装する）へ任せる。

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use br_core::protocol::{
    self, Channel, ClientMessage, Input, InputFrame, JoinAck, ServerMessage, Snapshot,
};
use renet::{ChannelConfig, ClientId, ConnectionConfig, RenetServer, SendType, ServerEvent};
use renet_netcode::{NetcodeServerTransport, ServerAuthentication, ServerConfig as NetcodeConfig};
use tracing::{debug, info, warn};

use crate::auth;
use crate::config::{AuthMode, ServerConfig};
use crate::validate::{check_frame, Decision, ValidateLimits, Validator};

/// 1 回の受信で追いつくために実行してよい tick 数の上限（遅れすぎ時の暴走防止）。
const MAX_CATCHUP_TICKS: u32 = 5;
/// tick 時間の統計を出す間隔（design.md 8.5 の 10 秒）。
const STATS_REPORT_INTERVAL: Duration = Duration::from_secs(10);
/// 信頼・順序つきチャンネルの再送間隔。
const RELIABLE_RESEND: Duration = Duration::from_millis(200);
/// 非信頼チャンネルが持てる未送信量（バイト）。超えると新しい物を捨てる。
const UNRELIABLE_MEMORY_BYTES: usize = 64 * 1024;
/// 信頼チャンネルが持てる未確認量（バイト）。超えると切断になる。
const RELIABLE_MEMORY_BYTES: usize = 256 * 1024;

/*
{
  "責務": { "StopFlag": "停止要求の共有フラグ。Ctrl+C・SIGTERM のハンドラと tick ループで共有する" },
  "フィールド": { "0": "停止が要求されたかを表す AtomicBool（複製しても同じ状態を指す）" },
  "補足": ["ハンドラは request を呼ぶだけで、ループ側が次の tick の先頭で止まる"]
}
*/
#[derive(Debug, Clone, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    /// 処理: 停止要求がまだ立っていない共有フラグを作る。
    /// 引数: なし。戻り値: 停止要求なしのフラグ。
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// 処理: 停止を要求する。
    /// 引数: なし。戻り値: なし。
    /// 副作用: 共有フラグを立てる（全ての複製から見える）。
    pub fn request(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// 処理: 停止が要求されたかを返す。
    /// 引数: なし。戻り値: 要求されていれば true。
    pub fn is_requested(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/*
{
  "責務": { "install_stop_handler": "Ctrl+C と SIGTERM（ctrlc の機能）を受けたら停止フラグを立てる" },
  "処理": ["ctrlc::set_handler に、フラグを立てるだけのクロージャを渡す"],
  "引数": { "stop": "立てる対象の停止フラグ" },
  "戻り値": { "result": "登録できたら Ok。既に別のハンドラがあるなどの失敗は Err（文字列）" },
  "副作用": "プロセス全体のシグナルハンドラを登録する。1 プロセスで 1 回だけ呼ぶ"
}
*/
/// Ctrl+C・SIGTERM の停止ハンドラを登録する。
///
/// 引数: `stop` 立てる対象の停止フラグ。
/// 戻り値: 登録できたら Ok。失敗時は理由の文字列。
pub fn install_stop_handler(stop: &StopFlag) -> Result<(), String> {
    let flag = stop.clone();
    ctrlc::set_handler(move || flag.request())
        .map_err(|e| format!("停止ハンドラを登録できません: {e}"))
}

/*
{
  "責務": { "take_ticks": "経過時間を溜め、今実行すべき tick 数を返す（固定 tick の純粋関数）" },
  "処理": [
    "経過時間を acc に足す",
    "tick_dt 以上ある間は tick_dt を引き、数を数える（max_catchup まで）",
    "上限で打ち切った時は残りの遅れを捨て、次の tick を普通に待つ"
  ],
  "引数": {
    "acc": "溜まっている時間（呼び出しごとに更新する）",
    "elapsed": "前回からの経過時間",
    "tick_dt": "1 tick の長さ",
    "max_catchup": "1 回に実行してよい tick 数の上限"
  },
  "戻り値": "今回実行する tick 数",
  "副作用": "acc を更新する"
}
*/
/// 経過時間から今回実行する tick 数を求める。
///
/// 引数: `acc` 溜まっている時間。`elapsed` 前回からの経過。`tick_dt` 1 tick の長さ。`max_catchup` 上限。
/// 戻り値: 今回実行する tick 数。
pub fn take_ticks(acc: &mut Duration, elapsed: Duration, tick_dt: Duration, max_catchup: u32) -> u32 {
    *acc += elapsed;
    let mut n = 0;
    while *acc >= tick_dt && n < max_catchup {
        *acc -= tick_dt;
        n += 1;
    }
    // 上限で止まった遅れは捨てる（次の周期から普通に進める）
    if *acc >= tick_dt {
        *acc = Duration::ZERO;
    }
    n
}

/*
{
  "責務": { "snapshot_interval": "tick 頻度とスナップショット頻度から、何 tick ごとに送るかを求める" },
  "引数": { "tick_hz": "固定 tick の頻度", "snapshot_hz": "スナップショットの頻度" },
  "戻り値": "送る間隔（tick 数）。最低 1",
  "補足": ["0 除算を避けるため、snapshot_hz が 0 なら 1 とみなす"]
}
*/
/// スナップショットを送る間隔（tick 数）を求める。
///
/// 引数: `tick_hz` 固定 tick の頻度。`snapshot_hz` スナップショットの頻度。
/// 戻り値: 送る間隔（tick 数）。最低 1。
pub fn snapshot_interval(tick_hz: u32, snapshot_hz: u32) -> u32 {
    (tick_hz / snapshot_hz.max(1)).max(1)
}

/*
{
  "責務": { "TickSummary": "一定期間の tick 時間の要約（件数・平均・最大）を表す" },
  "フィールド": {
    "count": "期間内に記録した tick 数",
    "avg": "平均の tick 時間",
    "max": "最大の tick 時間"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickSummary {
    /// 期間内に記録した tick 数。
    pub count: u64,
    /// 平均の tick 時間。
    pub avg: Duration,
    /// 最大の tick 時間。
    pub max: Duration,
}

/*
{
  "責務": { "TickStats": "tick 時間を記録し、平均と最大を求める" },
  "フィールド": {
    "count": "記録した tick 数",
    "total": "記録した時間の合計",
    "max": "記録した中の最大"
  },
  "補足": ["統計の計算は時刻に依存しない。報告の間隔は呼び出し側が決める"]
}
*/
#[derive(Debug, Clone, Default)]
pub struct TickStats {
    /// 記録した tick 数。
    count: u64,
    /// 記録した時間の合計。
    total: Duration,
    /// 記録した中の最大。
    max: Duration,
}

impl TickStats {
    /// 処理: 空の統計を作る。
    /// 引数: なし。戻り値: 空の統計。
    pub fn new() -> Self {
        Self::default()
    }

    /// 処理: 1 tick の時間を記録する。
    /// 引数: `d` その tick の処理時間。戻り値: なし。
    /// 副作用: 件数・合計・最大を更新する。
    pub fn record(&mut self, d: Duration) {
        self.count += 1;
        self.total += d;
        self.max = self.max.max(d);
    }

    /// 処理: 記録から要約を作る。
    /// 引数: なし。戻り値: 1 件以上あれば要約、なければ None。
    pub fn summary(&self) -> Option<TickSummary> {
        if self.count == 0 {
            return None;
        }
        // 件数は 0 でないので除算できる
        let avg = self.total / u32::try_from(self.count).unwrap_or(u32::MAX);
        Some(TickSummary {
            count: self.count,
            avg,
            max: self.max,
        })
    }

    /// 処理: 記録をすべて消して次の期間に備える。
    /// 引数: なし。戻り値: なし。副作用: 件数・合計・最大を 0 に戻す。
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/*
{
  "責務": { "report_due": "前回の報告からの経過時間が報告間隔に達したかを返す" },
  "引数": { "since_last": "前回の報告からの経過時間" },
  "戻り値": "報告間隔（10 秒）以上なら true"
}
*/
/// 統計を報告する時刻かどうかを返す。
///
/// 引数: `since_last` 前回の報告からの経過時間。
/// 戻り値: 報告間隔以上なら true。
pub fn report_due(since_last: Duration) -> bool {
    since_last >= STATS_REPORT_INTERVAL
}

/*
{
  "責務": { "InputVerdict": "受信した入力パケットを検査した結果（受理・捨てる・切断）を表す" },
  "補足": [
    "Accept は検査を通った入力（値の範囲外のフレームを含む場合は丸めず、パケットごと捨てる）",
    "Kick は違反の累積が閾値を超えたので切断する"
  ]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub enum InputVerdict {
    /// 検査を通った入力。room.submit_input へ渡す。
    Accept(Input),
    /// 捨てる（接続は続ける）。
    Drop,
    /// 違反の累積で切断する。
    Kick,
}

/*
{
  "責務": { "screen_input": "受信した入力パケットを Validator で検査し、受理・捨てる・切断を決める" },
  "処理": [
    "パケットの件数と頻度を check_packet で検査する",
    "各フレームの値の範囲と角度を check_frame で検査する（空中判定は室の状態が要るため false とする）",
    "違反は record で累積し、閾値を超えたら Kick を返す。超えなければ Drop",
    "全フレームが通ったら Accept を返す"
  ],
  "引数": {
    "validator": "この接続の検査器",
    "now_s": "受信時刻（秒、単調増加）",
    "input": "デコード済みの入力パケット"
  },
  "戻り値": "InputVerdict",
  "副作用": "検査器の内部記録（頻度・違反の時刻）を更新する"
}
*/
/// 受信した入力を検査し、受理・捨てる・切断のいずれかを返す。
///
/// 引数: `validator` 接続ごとの検査器。`now_s` 受信時刻（秒）。`input` デコード済みの入力。
/// 戻り値: 受理なら Accept、捨てるなら Drop、切断なら Kick。
pub fn screen_input(validator: &mut Validator, now_s: f64, input: Input) -> InputVerdict {
    if let Err(v) = validator.check_packet(now_s, input.frames.len()) {
        return judge(validator, now_s, &v);
    }
    let mut frames: Vec<InputFrame> = Vec::with_capacity(input.frames.len());
    for frame in &input.frames {
        match check_frame(frame, false) {
            Ok((checked, _clamped)) => frames.push(checked),
            Err(v) => return judge(validator, now_s, &v),
        }
    }
    InputVerdict::Accept(Input { frames })
}

/*
{
  "責務": { "judge": "違反を累積し、切断か捨てるかを決める" },
  "処理": ["validator.record で累積する", "Kick なら Kick、Keep なら Drop を返す"],
  "引数": {
    "validator": "検査器",
    "now_s": "違反時刻（秒）",
    "v": "発生した違反"
  },
  "戻り値": "Kick または Drop"
}
*/
/// 違反を累積し、切断か捨てるかを返す。
///
/// 引数: `validator` 検査器。`now_s` 違反時刻。`v` 違反。
/// 戻り値: 閾値超えなら Kick、そうでなければ Drop。
fn judge(validator: &mut Validator, now_s: f64, v: &crate::validate::Violation) -> InputVerdict {
    match validator.record(now_s, v) {
        Decision::Kick { .. } => InputVerdict::Kick,
        Decision::Keep => InputVerdict::Drop,
    }
}

/*
{
  "責務": { "RoomHost": "server が試合（ルーム）へ渡す操作の口。RoomManager が実装する" },
  "処理": [
    "join: 参加を受け付けて JoinAck を返す",
    "leave: 切断された参加者を試合から外す",
    "submit_input: 検査済みの入力を試合へ渡す",
    "tick: 試合を 1 tick 進める",
    "build_snapshot: 参加者ごとのスナップショットを作る",
    "members: 試合に参加している接続 ID の一覧",
    "room_of: 接続 ID の所属ルーム番号（未参加なら None）"
  ],
  "補足": ["API 名は room.rs（W4-6）と固定の名前で揃える。引数・戻り値の型は protocol の型を使う"]
}
*/
pub trait RoomHost {
    /// 処理: 接続を試合へ参加させ、JoinAck の中身を返す。
    /// 引数: `client` 接続 ID。`name` 表示名。戻り値: JoinAck、または満員などの理由。
    fn join(&mut self, client: ClientId, name: &str) -> Result<JoinAck, String>;
    /// 処理: 接続を試合から外す。引数: `client` 接続 ID。戻り値: なし。
    fn leave(&mut self, client: ClientId);
    /// 処理: 検査済みの入力を試合へ渡す。引数: `client` 接続 ID、`input` 入力。戻り値: なし。
    fn submit_input(&mut self, client: ClientId, input: Input);
    /// 処理: 全ての試合を 1 tick 進める。引数・戻り値: なし。
    fn tick(&mut self);
    /// 処理: 接続向けのスナップショットを作る。引数: `client` 接続 ID。戻り値: 作れれば Some。
    fn build_snapshot(&self, client: ClientId) -> Option<Snapshot>;
    /// 処理: 試合に参加している接続の一覧を返す。戻り値: 接続 ID の列。
    fn members(&self) -> Vec<ClientId>;
    /// 処理: 接続の所属ルーム番号を返す。引数: `client` 接続 ID。戻り値: 参加中なら番号、なければ None。
    fn room_of(&self, client: ClientId) -> Option<u32>;
    /// 処理: ルームの送信待ちイベントを取り出し、空にする。引数: `room_id` ルームの番号。戻り値: 起きた順のメッセージ（ルームが無ければ空）。
    fn drain_events(&mut self, room_id: u32) -> Vec<ServerMessage>;
}

/*
{
  "責務": { "channel_configs": "design.md 6.2 の 4 チャンネルの設定（サーバー→クライアントと、クライアント→サーバー）を作る" },
  "処理": [
    "サーバー送信側は snapshot（非信頼）と event（信頼・順序つき）",
    "クライアント送信側は input（非信頼）と command（信頼・順序つき）"
  ],
  "戻り値": "(サーバー送信側, クライアント送信側) の設定の組"
}
*/
/// design.md 6.2 のチャンネル設定を作る。
///
/// 引数: なし。
/// 戻り値: (サーバーからの送信, クライアントからの送信) の設定。
fn channel_configs() -> (Vec<ChannelConfig>, Vec<ChannelConfig>) {
    let reliable = SendType::ReliableOrdered {
        resend_time: RELIABLE_RESEND,
    };
    let server_side = vec![
        ChannelConfig {
            channel_id: Channel::Snapshot as u8,
            max_memory_usage_bytes: UNRELIABLE_MEMORY_BYTES,
            send_type: SendType::Unreliable,
        },
        ChannelConfig {
            channel_id: Channel::Event as u8,
            max_memory_usage_bytes: RELIABLE_MEMORY_BYTES,
            send_type: reliable.clone(),
        },
    ];
    let client_side = vec![
        ChannelConfig {
            channel_id: Channel::Input as u8,
            max_memory_usage_bytes: UNRELIABLE_MEMORY_BYTES,
            send_type: SendType::Unreliable,
        },
        ChannelConfig {
            channel_id: Channel::Command as u8,
            max_memory_usage_bytes: RELIABLE_MEMORY_BYTES,
            send_type: reliable,
        },
    ];
    (server_side, client_side)
}

/*
{
  "責務": { "netcode_config": "設定から netcode の待受設定を作る（認証モードに応じて鍵を読む）" },
  "処理": [
    "公開アドレスは public_addr があれば使い、なければ実際の待受アドレスを使う",
    "secure なら auth::read_private_key で鍵を読む。unsecure なら認証なし",
    "現在時刻は UNIX 時刻で渡す"
  ],
  "引数": { "cfg": "server.toml の設定", "local": "実際に bind した待受アドレス" },
  "戻り値": "netcode の ServerConfig。鍵の読み込み失敗は Err（文字列）",
  "副作用": "鍵ファイルを読む（secure の時のみ）"
}
*/
/// netcode の待受設定を作る。
///
/// 引数: `cfg` 設定。`local` 実際の待受アドレス。
/// 戻り値: netcode の設定。鍵の読み込み失敗は Err。
fn netcode_config(cfg: &ServerConfig, local: SocketAddr) -> Result<NetcodeConfig, String> {
    let public = if cfg.server.public_addr.is_empty() {
        local
    } else {
        cfg.server.public_addr.parse().map_err(|e| {
            format!("公開アドレスが不正です ({}): {e}", cfg.server.public_addr)
        })?
    };
    let authentication = match cfg.auth.mode {
        AuthMode::Secure => ServerAuthentication::Secure {
            private_key: auth::read_private_key(std::path::Path::new(&cfg.server.key_file))?,
        },
        AuthMode::Unsecure => ServerAuthentication::Unsecure,
    };
    let current_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("システム時刻が不正です: {e}"))?;
    Ok(NetcodeConfig {
        current_time,
        max_clients: cfg.server.max_clients as usize,
        protocol_id: cfg.server.protocol_id,
        public_addresses: vec![public],
        authentication,
    })
}

/*
{
  "責務": { "Session": "server の実行中の状態（試合・接続ごとの検査器・統計）をまとめて保持する" },
  "フィールド": {
    "host": "試合の操作口（RoomHost）",
    "validators": "接続 ID ごとの入力検査器（順序を固定するため BTreeMap）",
    "stats": "tick 時間の統計",
    "snapshot_every": "スナップショットを送る間隔（tick 数）",
    "tick": "現在の tick 番号",
    "limits": "検査器を作る時の閾値",
    "player_ids": "接続ごとのプレイヤー ID（JoinAck の値。Hit の宛先を決めるのに使う）"
  },
  "補足": ["副作用は送受信と試合の操作に限る。時計は呼び出し側が渡す"]
}
*/
struct Session<H: RoomHost> {
    /// 試合の操作口。
    host: H,
    /// 接続ごとの入力検査器。
    validators: BTreeMap<ClientId, Validator>,
    /// tick 時間の統計。
    stats: TickStats,
    /// スナップショットを送る間隔（tick 数）。
    snapshot_every: u32,
    /// 現在の tick 番号。
    tick: u64,
    /// 検査器を作る時の閾値。
    limits: ValidateLimits,
    /// 接続ごとのプレイヤー ID（Hit の宛先を決めるのに使う）。
    player_ids: BTreeMap<ClientId, u8>,
}

impl<H: RoomHost> Session<H> {
    /// 処理: 空の実行状態を作る。
    /// 引数: `host` 試合の操作口。`snapshot_every` 送信間隔（tick 数）。`limits` 検査の閾値。
    /// 戻り値: 実行状態。
    fn new(host: H, snapshot_every: u32, limits: ValidateLimits) -> Self {
        Self {
            host,
            validators: BTreeMap::new(),
            stats: TickStats::new(),
            snapshot_every,
            tick: 0,
            limits,
            player_ids: BTreeMap::new(),
        }
    }

    /// 処理: 接続の開始・終了を反映する（ClientConnected・ClientDisconnected）。
    /// 引数: `event` 接続イベント。戻り値: なし。
    /// 副作用: 検査器の作成・削除、試合からの除外、ログ。
    fn on_event(&mut self, event: ServerEvent) {
        match event {
            ServerEvent::ClientConnected { client_id } => {
                info!(client = client_id, "接続しました");
                self.validators
                    .insert(client_id, Validator::new(self.limits));
            }
            ServerEvent::ClientDisconnected { client_id, reason } => {
                info!(client = client_id, reason = ?reason, "切断しました");
                self.validators.remove(&client_id);
                self.player_ids.remove(&client_id);
                self.host.leave(client_id);
            }
        }
    }

    /// 処理: 1 接続の command チャンネルを読み、Join を処理して JoinAck を送る。
    /// 引数: `server` renet のサーバー、`client` 接続 ID。戻り値: なし。
    /// 副作用: 参加の登録、JoinAck の送信、失敗時は切断。
    fn receive_commands(&mut self, server: &mut RenetServer, client: ClientId) {
        while let Some(bytes) = server.receive_message(client, Channel::Command as u8) {
            match protocol::decode_client(&bytes) {
                Ok(ClientMessage::Join(join)) => {
                    if self.host.room_of(client).is_some() {
                        debug!(client, "参加済みの接続から Join を受けたので無視します");
                        continue;
                    }
                    match self.host.join(client, &join.name) {
                        Ok(ack) => {
                            self.player_ids.insert(client, ack.player_id);
                            send_server_message(server, client, Channel::Event, &ServerMessage::JoinAck(ack));
                            info!(client, room = ?self.host.room_of(client), "参加しました");
                        }
                        Err(reason) => {
                            warn!(client, reason = %reason, "参加を断ったので切断します");
                            server.disconnect(client);
                            return;
                        }
                    }
                }
                Ok(ClientMessage::Command(cmd)) => {
                    // 拾う・回復などの処理は room 側の API が揃ってから受け付ける
                    debug!(client, command = ?cmd, "コマンドは未対応のため捨てます");
                }
                Ok(ClientMessage::Input(_)) | Err(_) => {
                    debug!(client, "command チャンネルで不正なメッセージを受けたので捨てます");
                }
            }
        }
    }

    /// 処理: 1 接続の input チャンネルを読み、検査してから試合へ渡す。違反の累積で切断する。
    /// 引数: `server` renet のサーバー、`client` 接続 ID、`now_s` 受信時刻（秒）。戻り値: なし。
    /// 副作用: 検査器の更新、試合への入力、違反時の切断とログ。
    fn receive_inputs(&mut self, server: &mut RenetServer, client: ClientId, now_s: f64) {
        if self.host.room_of(client).is_none() {
            // 未参加の入力は捨てる（読み捨てて溜めない）
            while server.receive_message(client, Channel::Input as u8).is_some() {}
            return;
        }
        while let Some(bytes) = server.receive_message(client, Channel::Input as u8) {
            let input = match protocol::decode_client(&bytes) {
                Ok(ClientMessage::Input(input)) => input,
                _ => {
                    debug!(client, "input チャンネルで不正なメッセージを捨てます");
                    continue;
                }
            };
            let validator = self
                .validators
                .entry(client)
                .or_insert_with(|| Validator::new(self.limits));
            match screen_input(validator, now_s, input) {
                InputVerdict::Accept(checked) => self.host.submit_input(client, checked),
                InputVerdict::Drop => {}
                InputVerdict::Kick => {
                    warn!(client, "違反の累積が閾値を超えたので切断します");
                    server.disconnect(client);
                    return;
                }
            }
        }
    }

    /// 処理: 1 tick ぶんを実行する（受信・試合の進行・スナップショット送信・統計）。
    /// 引数: `server` renet のサーバー、`now_s` 現在時刻（秒）、`tick_start` tick の開始時刻。
    /// 戻り値: なし。副作用: 送受信、試合の進行、統計の記録。
    fn run_tick(&mut self, server: &mut RenetServer, now_s: f64, tick_start: Instant) {
        let clients: Vec<ClientId> = server.clients_id();
        for client in clients {
            self.receive_commands(server, client);
            self.receive_inputs(server, client, now_s);
        }
        self.host.tick();
        self.send_room_events(server);
        if self.tick.is_multiple_of(u64::from(self.snapshot_every)) {
            for client in self.host.members() {
                if let Some(snap) = self.host.build_snapshot(client) {
                    send_server_message(server, client, Channel::Snapshot, &ServerMessage::Snapshot(snap));
                }
            }
        }
        self.tick += 1;
        self.stats.record(tick_start.elapsed());
    }

    /*
    {
      "責務": { "send_room_events": "tick で各ルームに溜まったイベントを取り出し、宛先へ event チャンネルで送る" },
      "処理": [
        "参加中の接続をルームごとにまとめる",
        "各ルームのイベントを起きた順に取り出す",
        "Hit は射手と被弾者の接続だけに送る。それ以外（Kill・Pickup・Storm・Match など）はそのルームの全員に送る",
        "Pickup の中身（contents）は拾った本人以外には None にして送る（message_for_viewer）"
      ],
      "引数": { "server": "renet のサーバー" },
      "戻り値": "なし",
      "副作用": { "送信": "event チャンネルへ積む（実際の送信は transport.send_packets）" }
    }
    */
    /// ルームのイベントを宛先へ送る。
    ///
    /// 引数: `server` renet のサーバー。戻り値: なし。
    fn send_room_events(&mut self, server: &mut RenetServer) {
        let mut rooms: BTreeMap<u32, Vec<ClientId>> = BTreeMap::new();
        for client in self.host.members() {
            if let Some(room_id) = self.host.room_of(client) {
                rooms.entry(room_id).or_default().push(client);
            }
        }
        for (room_id, clients) in rooms {
            for msg in self.host.drain_events(room_id) {
                let targets: Vec<ClientId> = match &msg {
                    // 被弾は当事者（射手と被弾者）だけに送る（design.md 6.3）
                    ServerMessage::Hit(hit) => clients
                        .iter()
                        .copied()
                        .filter(|c| {
                            self.player_ids
                                .get(c)
                                .is_some_and(|p| *p == hit.attacker || *p == hit.victim)
                        })
                        .collect(),
                    _ => clients.clone(),
                };
                for client in targets {
                    let viewer = self.player_ids.get(&client).copied();
                    let view = message_for_viewer(&msg, viewer);
                    send_server_message(server, client, Channel::Event, &view);
                }
            }
        }
    }
}

/*
{
  "責務": { "message_for_viewer": "送り先に合わせてメッセージを整える。拾得の中身は拾った本人にだけ残す" },
  "処理": [
    "PickupEvent 以外はそのまま借用で返す",
    "PickupEvent で送り先が picker 本人、または中身が無い時はそのまま借用で返す",
    "それ以外（本人以外に中身がある拾得）は contents を None にした複製を返す（拾得の消滅の通知は全員に届く）"
  ],
  "引数": {
    "msg": "送るサーバーメッセージ",
    "viewer": "送り先のプレイヤー ID（未参加の接続なら None）"
  },
  "戻り値": "送信用のメッセージ。複製が要る時だけ所有権付きで返す",
  "副作用": "なし",
  "補足": ["PickupEvent.contents は拾った本人だけに送る仕様（protocol.rs）に合わせる"]
}
*/
/// 送り先に合わせてメッセージを整える。
///
/// 引数: `msg` 送るメッセージ。`viewer` 送り先のプレイヤー ID。
/// 戻り値: そのまま送れる時は借用、中身を消す時は複製。
fn message_for_viewer(msg: &ServerMessage, viewer: Option<u8>) -> Cow<'_, ServerMessage> {
    // 拾得の中身は picker 本人だけに残し、他の人には None にした複製を送る
    match msg {
        ServerMessage::Pickup(pickup)
            if pickup.contents.is_some() && viewer != Some(pickup.picker) =>
        {
            let mut hidden = pickup.clone();
            hidden.contents = None;
            Cow::Owned(ServerMessage::Pickup(hidden))
        }
        _ => Cow::Borrowed(msg),
    }
}

/*
{
  "責務": { "send_server_message": "1 接続へサーバーメッセージを postcard で送る" },
  "処理": ["protocol::encode で直列化する", "指定チャンネルで送る"],
  "引数": {
    "server": "renet のサーバー",
    "client": "送り先の接続 ID",
    "channel": "送るチャンネル",
    "msg": "送るメッセージ"
  },
  "戻り値": "なし",
  "エラー": "直列化に失敗したら警告を出して送らない（panic しない）",
  "副作用": "送信キューへ積む（実際の送信は transport.send_packets）"
}
*/
/// サーバーメッセージを 1 接続へ送る。
///
/// 引数: `server` renet のサーバー。`client` 送り先。`channel` チャンネル。`msg` メッセージ。
/// 戻り値: なし。
fn send_server_message(
    server: &mut RenetServer,
    client: ClientId,
    channel: Channel,
    msg: &ServerMessage,
) {
    match protocol::encode(msg) {
        Ok(bytes) => server.send_message(client, channel as u8, bytes),
        Err(e) => warn!(client, error = %e, "メッセージの直列化に失敗したので送りません"),
    }
}

/*
{
  "責務": { "run_with": "UDP の待受を開き、固定 60Hz の tick ループを停止要求まで回す" },
  "処理": [
    "設定の待受アドレスに UDP を bind し、netcode と renet を作る",
    "停止フラグが立つまで、経過時間から tick 数を求めて実行する",
    "tick の合間は残りの時間だけスリープする（busy loop にしない）",
    "10 秒ごとに tick 時間の平均と最大をログに出す",
    "停止時は接続を切断して終了する"
  ],
  "引数": {
    "cfg": "server.toml の設定",
    "host": "試合の操作口（RoomHost）",
    "stop": "停止要求フラグ"
  },
  "戻り値": "正常終了は Ok。bind・鍵・transport の失敗は Err（文字列）",
  "エラー": "bind 失敗・鍵読み込み失敗・送受信の致命的失敗は Err を返す",
  "副作用": "UDP ソケットを開く。停止時に全接続を切断する"
}
*/
/// UDP の待受と固定 tick ループを実行し、停止要求まで回す。
///
/// 引数: `cfg` 設定。`host` 試合の操作口。`stop` 停止要求フラグ。
/// 戻り値: 正常終了は Ok。起動・致命的な失敗は Err（理由の文字列）。
pub fn run_with<H: RoomHost>(cfg: &ServerConfig, host: H, stop: &StopFlag) -> Result<(), String> {
    let bind: SocketAddr = cfg
        .server
        .bind
        .parse()
        .map_err(|e| format!("待受アドレスが不正です ({}): {e}", cfg.server.bind))?;
    let socket = UdpSocket::bind(bind).map_err(|e| format!("UDP を開けません ({bind}): {e}"))?;
    let local = socket
        .local_addr()
        .map_err(|e| format!("待受アドレスを取得できません: {e}"))?;
    let netcode = netcode_config(cfg, local)?;
    let mut transport =
        NetcodeServerTransport::new(netcode, socket).map_err(|e| format!("transport の作成に失敗: {e}"))?;
    let (server_side, client_side) = channel_configs();
    let mut server = RenetServer::new(ConnectionConfig {
        available_bytes_per_tick: 60_000,
        server_channels_config: server_side,
        client_channels_config: client_side,
    });

    let tick_hz = cfg.net.tick_hz.max(1);
    let tick_dt = Duration::from_secs_f64(1.0 / f64::from(tick_hz));
    let limits = ValidateLimits {
        violations_to_kick: cfg.limits.violations_to_kick,
        tick_dt_s: tick_dt.as_secs_f32(),
        ..ValidateLimits::default()
    };
    let mut session = Session::new(
        host,
        snapshot_interval(tick_hz, cfg.net.snapshot_hz),
        limits,
    );
    info!(bind = %local, tick_hz, "サーバーを起動しました");

    let origin = Instant::now();
    let mut last = origin;
    let mut acc = Duration::ZERO;
    let mut last_report = origin;
    while !stop.is_requested() {
        let now = Instant::now();
        let elapsed = now - last;
        last = now;
        let ticks = take_ticks(&mut acc, elapsed, tick_dt, MAX_CATCHUP_TICKS);
        for _ in 0..ticks {
            let tick_start = Instant::now();
            transport
                .update(tick_dt, &mut server)
                .map_err(|e| format!("受信処理に失敗: {e}"))?;
            while let Some(event) = server.get_event() {
                session.on_event(event);
            }
            session.run_tick(&mut server, tick_start.duration_since(origin).as_secs_f64(), tick_start);
            transport.send_packets(&mut server);
        }
        if report_due(last_report.elapsed()) {
            if let Some(s) = session.stats.summary() {
                info!(
                    ticks = s.count,
                    avg_ms = s.avg.as_secs_f64() * 1000.0,
                    max_ms = s.max.as_secs_f64() * 1000.0,
                    "tick 時間（直近 10 秒）"
                );
            }
            session.stats.reset();
            last_report = Instant::now();
        }
        // 次の tick まで残りの時間だけ待つ（busy loop にしない）
        std::thread::sleep(tick_dt.saturating_sub(acc));
    }

    info!("停止要求を受けたので終了します");
    transport.disconnect_all(&mut server);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use br_core::protocol::{
        quantize_angle16, quantize_pitch8, Buttons, ItemSlot, KillEvent, PickupEvent,
    };

    /*
    {
      "責務": { "FakeHost": "テスト用の RoomHost。呼ばれた回数と入力を記録するだけ" },
      "フィールド": {
        "members": "参加中の接続 ID",
        "inputs": "受け取った入力の件数",
        "ticks": "tick が呼ばれた回数"
      }
    }
    */
    #[derive(Default)]
    struct FakeHost {
        /// 参加中の接続 ID。
        members: Vec<ClientId>,
        /// 受け取った入力の件数。
        inputs: usize,
        /// tick が呼ばれた回数。
        ticks: usize,
    }

    impl RoomHost for FakeHost {
        /// 処理: 接続を参加させる（テスト用）。引数: 接続 ID と名前。戻り値: 固定の JoinAck。
        fn join(&mut self, client: ClientId, _name: &str) -> Result<JoinAck, String> {
            self.members.push(client);
            Ok(JoinAck { player_id: 0, room_id: 1, map_seed: 0, map_kind: br_core::map::MapKind::Island, start_tick: 0 })
        }
        /// 処理: 接続を外す（テスト用）。引数: 接続 ID。戻り値: なし。
        fn leave(&mut self, client: ClientId) {
            self.members.retain(|c| *c != client);
        }
        /// 処理: 入力の件数を数える（テスト用）。引数: 接続 ID と入力。戻り値: なし。
        fn submit_input(&mut self, _client: ClientId, _input: Input) {
            self.inputs += 1;
        }
        /// 処理: tick の回数を数える（テスト用）。引数・戻り値: なし。
        fn tick(&mut self) {
            self.ticks += 1;
        }
        /// 処理: スナップショットは作らない（テスト用）。戻り値: None。
        fn build_snapshot(&self, _client: ClientId) -> Option<Snapshot> {
            None
        }
        /// 処理: 参加中の接続の一覧を返す（テスト用）。戻り値: 接続 ID の列。
        fn members(&self) -> Vec<ClientId> {
            self.members.clone()
        }
        /// 処理: 参加していれば 1 を返す（テスト用）。引数: 接続 ID。戻り値: 所属番号。
        fn room_of(&self, client: ClientId) -> Option<u32> {
            self.members.contains(&client).then_some(1)
        }
        /// 処理: イベントは作らない（テスト用）。引数: ルーム番号。戻り値: 空。
        fn drain_events(&mut self, _room_id: u32) -> Vec<ServerMessage> {
            Vec::new()
        }
    }

    /*
    {
      "責務": { "pickup_viewer_test": "拾得の中身が picker 本人にだけ残り、他の人には None になることを確かめる" },
      "処理": ["本人・他人・未参加の送り先で message_for_viewer の結果を比べる", "Kill は借用のまま変わらないことを確かめる"],
      "戻り値": "なし（assert で検査）"
    }
    */
    #[test]
    /// 処理: 拾得の中身の出し分けと、他のメッセージが変わらないことを確かめる。
    fn pickup_contents_only_for_picker() {
        let pickup = ServerMessage::Pickup(PickupEvent {
            pickup_id: 7,
            picker: 2,
            contents: Some(ItemSlot { item: 1, count: 3 }),
        });
        let hidden = ServerMessage::Pickup(PickupEvent {
            pickup_id: 7,
            picker: 2,
            contents: None,
        });

        // 本人には中身が入る（借用のまま）
        assert_eq!(message_for_viewer(&pickup, Some(2)).as_ref(), &pickup);
        // 他の人には中身が None になる
        assert_eq!(message_for_viewer(&pickup, Some(1)).as_ref(), &hidden);
        // 未参加の接続にも中身は届かない
        assert_eq!(message_for_viewer(&pickup, None).as_ref(), &hidden);
        // 元のメッセージは書き換わらない
        assert_eq!(
            pickup,
            ServerMessage::Pickup(PickupEvent {
                pickup_id: 7,
                picker: 2,
                contents: Some(ItemSlot { item: 1, count: 3 }),
            })
        );
        // 中身が無い拾得はそのまま
        let empty = ServerMessage::Pickup(PickupEvent { pickup_id: 8, picker: 2, contents: None });
        assert_eq!(message_for_viewer(&empty, Some(1)).as_ref(), &empty);
        // Kill は送り先に関係なくそのまま
        let kill = ServerMessage::Kill(KillEvent { killer: 1, victim: 2, placement: 5, weapon: 0 });
        assert_eq!(message_for_viewer(&kill, Some(9)).as_ref(), &kill);
    }

    /// 処理: 有効な 1 フレームの入力を作る（テスト用）。引数: なし。戻り値: 入力。
    fn valid_input() -> Input {
        Input {
            frames: vec![InputFrame {
                seq: 1,
                move_fwd: 1,
                move_side: 0,
                yaw: quantize_angle16(0.0),
                pitch: quantize_pitch8(0.0),
                buttons: Buttons { bits: 0 },
            }],
        }
    }

    #[test]
    /// 処理: 停止フラグは複製間で共有され、要求後に立つことを確かめる。
    fn stop_flag_is_shared_and_sticky() {
        let stop = StopFlag::new();
        let clone = stop.clone();
        assert!(!stop.is_requested());
        clone.request();
        assert!(stop.is_requested());
    }

    #[test]
    /// 処理: 固定 tick の数え方（1 周期・複数周期・上限・余り）を確かめる。
    fn take_ticks_counts_and_caps() {
        let dt = Duration::from_millis(16);
        let mut acc = Duration::ZERO;
        assert_eq!(take_ticks(&mut acc, Duration::from_millis(10), dt, 5), 0);
        assert_eq!(take_ticks(&mut acc, Duration::from_millis(10), dt, 5), 1);
        assert_eq!(acc, Duration::from_millis(4));
        // 大きな遅れは上限で打ち切り、残りは捨てる
        assert_eq!(take_ticks(&mut acc, Duration::from_secs(1), dt, 5), 5);
        assert_eq!(acc, Duration::ZERO);
    }

    #[test]
    /// 処理: スナップショット間隔（60Hz・20Hz で 3 tick）と 0 除算の回避を確かめる。
    fn snapshot_interval_is_three_at_default_rates() {
        assert_eq!(snapshot_interval(60, 20), 3);
        assert_eq!(snapshot_interval(60, 0), 60);
        assert_eq!(snapshot_interval(1, 20), 1);
    }

    #[test]
    /// 処理: tick 統計の平均・最大・リセットと、空のときの None を確かめる。
    fn tick_stats_average_max_and_reset() {
        let mut stats = TickStats::new();
        assert_eq!(stats.summary(), None);
        stats.record(Duration::from_millis(2));
        stats.record(Duration::from_millis(4));
        let s = stats.summary().expect("件数がある");
        assert_eq!(s.count, 2);
        assert_eq!(s.avg, Duration::from_millis(3));
        assert_eq!(s.max, Duration::from_millis(4));
        stats.reset();
        assert_eq!(stats.summary(), None);
    }

    #[test]
    /// 処理: 報告間隔の境界（10 秒未満は報告しない、10 秒で報告する）を確かめる。
    fn report_due_at_ten_seconds() {
        assert!(!report_due(Duration::from_millis(9_999)));
        assert!(report_due(Duration::from_secs(10)));
    }

    #[test]
    /// 処理: 正しい入力は受理され、フレームがそのまま渡ることを確かめる。
    fn valid_input_is_accepted() {
        let mut v = Validator::new(ValidateLimits::default());
        match screen_input(&mut v, 0.0, valid_input()) {
            InputVerdict::Accept(i) => assert_eq!(i.frames.len(), 1),
            other => panic!("受理されるべき: {other:?}"),
        }
    }

    #[test]
    /// 処理: 件数 0 や範囲外の移動入力は捨てられ（Drop）、接続は切れないことを確かめる。
    fn bad_frames_are_dropped_not_kicked() {
        let mut v = Validator::new(ValidateLimits::default());
        let empty = Input { frames: vec![] };
        assert_eq!(screen_input(&mut v, 0.0, empty), InputVerdict::Drop);
        let mut bad = valid_input();
        bad.frames[0].move_fwd = -128;
        assert_eq!(screen_input(&mut v, 0.1, bad), InputVerdict::Drop);
    }

    #[test]
    /// 処理: 頻度超過が閾値を超えると Kick になり、それまでは Drop であることを確かめる。
    fn rate_violations_eventually_kick() {
        let limits = ValidateLimits {
            max_packets_per_s: 1,
            violations_to_kick: 2,
            ..ValidateLimits::default()
        };
        let mut v = Validator::new(limits);
        assert!(matches!(screen_input(&mut v, 0.0, valid_input()), InputVerdict::Accept(_)));
        let mut kicked_at = None;
        for i in 1..=10 {
            if screen_input(&mut v, 0.0 + f64::from(i) * 0.01, valid_input()) == InputVerdict::Kick {
                kicked_at = Some(i);
                break;
            }
        }
        assert!(kicked_at.is_some(), "閾値を超えたら切断されるべき");
        assert_eq!(kicked_at, Some(3), "閾値 2 を超える 3 件目で切断されるべき");
    }

    #[test]
    /// 処理: 停止要求が既に立っている時、run_with は tick せずに正常終了することを確かめる。
    fn run_with_returns_when_stop_already_requested() {
        let cfg = ServerConfig::from_toml_str(
            "[server]\nbind = \"127.0.0.1:0\"\n[auth]\nmode = \"unsecure\"\n",
        )
        .expect("テスト用の設定");
        let stop = StopFlag::new();
        stop.request();
        let host = FakeHost::default();
        let result = run_with(&cfg, host, &stop);
        assert!(result.is_ok(), "停止要求済みなら Ok で終わるべき: {result:?}");
    }
}
