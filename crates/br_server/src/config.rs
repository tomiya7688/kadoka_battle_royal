//! server.toml の読み込みと範囲検査（design.md 8.3 の全項目を既定値つきで扱う）。

use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::str::FromStr;

use serde::Deserialize;

/*
{
  "責務": { "ServerConfig": "server.toml の全項目を保持し、既定値の補完と範囲検査を行う" },
  "フィールド": {
    "server": "待受・公開アドレス・鍵・プロトコル番号・同時接続数",
    "match_cfg": "試合の人数・ルーム数・ボット・開始待ち",
    "net": "tick とスナップショット頻度・入力バッファ・タイムアウト",
    "limits": "違反の累積による切断閾値",
    "log": "ログレベルと出力ファイル",
    "auth": "認証モード"
  },
  "補足": [
    "TOML のキー match は Rust の予約語のため、フィールド名は match_cfg にして rename する",
    "未知のキーは拒否する（綴り違いを黙って無視しないため）"
  ]
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    /// [server] 節: 待受・鍵・同時接続。
    pub server: ServerSection,
    /// [match] 節: 試合の人数・ルーム・ボット・開始待ち。
    #[serde(rename = "match")]
    pub match_cfg: MatchSection,
    /// [net] 節: tick・スナップショット・タイムアウト。
    pub net: NetSection,
    /// [limits] 節: 違反の切断閾値。
    pub limits: LimitsSection,
    /// [log] 節: ログレベルと出力先。
    pub log: LogSection,
    /// [auth] 節: 認証モード。
    pub auth: AuthSection,
}

/*
{
  "責務": { "ServerSection": "[server] 節の項目（待受アドレス、公開アドレス、鍵ファイル、プロトコル番号、最大接続数）を保持する" },
  "フィールド": {
    "bind": "UDP の待受アドレス（既定 0.0.0.0:7777）",
    "public_addr": "トークンに入れる公開アドレス。空なら未設定",
    "key_file": "秘密鍵ファイルのパス",
    "protocol_id": "クライアントとの互換番号。版が違えば接続できない",
    "max_clients": "全ルーム合計の同時接続数の上限"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerSection {
    /// UDP の待受アドレス。
    pub bind: String,
    /// 公開アドレス（NAT 越しでは必須）。空文字列は未設定。
    pub public_addr: String,
    /// 秘密鍵ファイルのパス。
    pub key_file: String,
    /// クライアント互換番号。
    pub protocol_id: u64,
    /// 同時接続の上限。
    pub max_clients: u32,
}

/*
{
  "責務": { "MatchSection": "[match] 節の項目（1試合の人数、同時ルーム数、ボット補充、開始待ち、最低人数）を保持する" },
  "フィールド": {
    "players_per_match": "1試合の人数（ボット含む）",
    "max_rooms": "同時に開く試合の上限",
    "fill_with_bots": "不足人数をボットで埋めるか",
    "start_delay_s": "最初の参加から開始までの待ち秒数",
    "min_humans": "開始に必要な人間の人数"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MatchSection {
    /// 1試合の人数（ボット含む）。
    pub players_per_match: u32,
    /// 同時に開く試合の上限。
    pub max_rooms: u32,
    /// 不足人数をボットで埋めるか。
    pub fill_with_bots: bool,
    /// 最初の参加から開始までの待ち秒数。
    pub start_delay_s: u32,
    /// 開始に必要な人間の人数。
    pub min_humans: u32,
}

/*
{
  "責務": { "NetSection": "[net] 節の項目（tick 頻度、スナップショット頻度、入力バッファ、タイムアウト）を保持する" },
  "フィールド": {
    "tick_hz": "固定 tick の頻度（60 を推奨）",
    "snapshot_hz": "スナップショットの送信頻度",
    "max_input_buffer": "入力の繰り返し上限（tick 数）",
    "timeout_s": "無通信で切断するまでの秒数"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetSection {
    /// 固定 tick の頻度（Hz）。
    pub tick_hz: u32,
    /// スナップショットの送信頻度（Hz）。
    pub snapshot_hz: u32,
    /// 入力の繰り返し上限（tick 数）。
    pub max_input_buffer: u32,
    /// 無通信で切断するまでの秒数。
    pub timeout_s: u32,
}

/*
{
  "責務": { "LimitsSection": "[limits] 節の項目（違反の累積による切断閾値）を保持する" },
  "フィールド": { "violations_to_kick": "違反の累積でその接続を切断する閾値" }
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LimitsSection {
    /// 違反の累積で切断する閾値。
    pub violations_to_kick: u32,
}

/*
{
  "責務": { "LogSection": "[log] 節の項目（ログレベル、出力ファイル）を保持する" },
  "フィールド": {
    "level": "error・warn・info・debug・trace のいずれか（既定 info）",
    "file": "指定するとファイルにも書く。空文字列は標準出力のみ"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogSection {
    /// ログレベル名。
    pub level: String,
    /// ログファイルのパス。空文字列なら未指定。
    pub file: String,
}

/*
{
  "責務": { "AuthSection": "[auth] 節の項目（認証モード）を保持する" },
  "フィールド": { "mode": "secure（鍵つきトークン）または unsecure（LAN 試験用。起動時に警告）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    /// 鍵つきトークンで接続を検証する（既定）。
    #[default]
    Secure,
    /// 検証しない（LAN 試験用）。
    Unsecure,
}

/*
{
  "責務": { "AuthSection": "[auth] 節を保持する" },
  "フィールド": { "mode": "認証モード（既定 secure）" }
}
*/
#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AuthSection {
    /// 認証モード。
    pub mode: AuthMode,
}

/// 既定のクライアント互換番号（"KADB" を表す固定値）。
pub const DEFAULT_PROTOCOL_ID: u64 = 0x4B41_4442_0000_0001;

/// 受け付けるログレベル名の一覧。
const LOG_LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];

/// 1試合の人数の下限と上限。上限は protocol の MAX_PLAYERS（スナップショットの人数上限）と同じ。
const PLAYERS_RANGE: (u32, u32) = (2, br_core::protocol::MAX_PLAYERS as u32);
/// 同時接続数の上限の範囲。
const MAX_CLIENTS_RANGE: (u32, u32) = (1, 10_000);
/// 同時試合数の範囲。
const MAX_ROOMS_RANGE: (u32, u32) = (1, 100);
/// 開始待ち秒数の範囲。
const START_DELAY_RANGE: (u32, u32) = (0, 3_600);
/// tick 頻度（Hz）の範囲。
const TICK_HZ_RANGE: (u32, u32) = (10, 240);
/// 入力バッファ（tick 数）の範囲。
const MAX_INPUT_BUFFER_RANGE: (u32, u32) = (1, 60);
/// タイムアウト秒数の範囲。
const TIMEOUT_RANGE: (u32, u32) = (1, 600);
/// 違反閾値の範囲。
const VIOLATIONS_RANGE: (u32, u32) = (1, 100_000);

impl Default for ServerSection {
    /// 既定値の [server] 節を作る。
    fn default() -> Self {
        // design.md 8.3 の既定値
        Self {
            bind: "0.0.0.0:7777".to_string(),
            public_addr: String::new(),
            key_file: "server.key".to_string(),
            protocol_id: DEFAULT_PROTOCOL_ID,
            max_clients: 100,
        }
    }
}

impl Default for MatchSection {
    /// 既定値の [match] 節を作る。
    fn default() -> Self {
        Self {
            players_per_match: 20,
            max_rooms: 5,
            fill_with_bots: true,
            start_delay_s: 30,
            min_humans: 1,
        }
    }
}

impl Default for NetSection {
    /// 既定値の [net] 節を作る。
    fn default() -> Self {
        Self {
            tick_hz: 60,
            snapshot_hz: 20,
            max_input_buffer: 5,
            timeout_s: 10,
        }
    }
}

impl Default for LimitsSection {
    /// 既定値の [limits] 節を作る。
    fn default() -> Self {
        Self {
            violations_to_kick: 30,
        }
    }
}

impl Default for LogSection {
    /// 既定値の [log] 節を作る。
    fn default() -> Self {
        Self {
            level: "info".to_string(),
            file: String::new(),
        }
    }
}

/*
{
  "責務": { "ConfigError": "設定の読み込みと検査で起きた失敗を、項目名と理由つきで表す" },
  "フィールド": {},
  "補足": ["Display は「項目名: 理由」の形で出す"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// 設定ファイルを読めなかった。
    Read { path: String, reason: String },
    /// TOML として解釈できなかった、または未知のキー・不正な値の型。
    Parse { reason: String },
    /// 範囲外・不正な値。`key` は項目名（例: server.max_clients）。
    Invalid { key: &'static str, reason: String },
}

impl std::fmt::Display for ConfigError {
    /// 利用者向けのエラーメッセージを書く。
    ///
    /// 引数: `f` 書き込み先。
    /// 戻り値: 書式化の成否。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Read { path, reason } => {
                write!(f, "設定ファイルを読めません ({path}): {reason}")
            }
            ConfigError::Parse { reason } => write!(f, "設定ファイルの解釈に失敗: {reason}"),
            ConfigError::Invalid { key, reason } => write!(f, "{key}: {reason}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl ServerConfig {
    /// TOML 文字列から設定を読み、範囲を検査して返す。
    ///
    /// 引数: `text` server.toml の中身。
    /// 戻り値: 既定値で補完し検査を通った設定。
    /// エラー: TOML の解釈失敗（未知のキーを含む）、または範囲外の値。
    /// 補足: 空文字列は全項目が既定値の設定になる。
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        // 未知のキーや型違いはここで解釈エラーになる
        let cfg: ServerConfig =
            toml::from_str(text).map_err(|e| ConfigError::Parse { reason: e.to_string() })?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// ファイルから設定を読み、範囲を検査して返す。
    ///
    /// 引数: `path` server.toml のパス。
    /// 戻り値: 検査を通った設定。
    /// エラー: 読み込み失敗、または `from_toml_str` と同じ検査エラー。
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path).map_err(|e| ConfigError::Read {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        Self::from_toml_str(&text)
    }

    /// 全項目の範囲を検査する。最初に見つけた違反で止める。
    ///
    /// 戻り値: すべて範囲内なら `Ok(())`。
    /// エラー: 違反した項目名（例: match.min_humans）と理由。
    /// 補足: 相互関係（最低人数と試合人数、snapshot_hz と tick_hz）も見る。
    pub fn validate(&self) -> Result<(), ConfigError> {
        // 待受アドレスは必ず解釈できること
        if SocketAddr::from_str(&self.server.bind).is_err() {
            return Err(invalid("server.bind", "IP:ポート の形式で指定してください"));
        }
        // 公開アドレスは空（未設定）か解釈できる形式
        if !self.server.public_addr.is_empty()
            && SocketAddr::from_str(&self.server.public_addr).is_err()
        {
            return Err(invalid(
                "server.public_addr",
                "空、または IP:ポート の形式で指定してください",
            ));
        }
        if self.server.key_file.trim().is_empty() {
            return Err(invalid("server.key_file", "空にできません"));
        }
        check_range(
            "server.max_clients",
            self.server.max_clients,
            MAX_CLIENTS_RANGE,
        )?;

        check_range(
            "match.players_per_match",
            self.match_cfg.players_per_match,
            PLAYERS_RANGE,
        )?;
        check_range("match.max_rooms", self.match_cfg.max_rooms, MAX_ROOMS_RANGE)?;
        check_range(
            "match.start_delay_s",
            self.match_cfg.start_delay_s,
            START_DELAY_RANGE,
        )?;
        // 開始に必要な人間は 1 人以上、試合の人数以下
        if self.match_cfg.min_humans < 1
            || self.match_cfg.min_humans > self.match_cfg.players_per_match
        {
            return Err(invalid(
                "match.min_humans",
                "1 以上、match.players_per_match 以下にしてください",
            ));
        }

        check_range("net.tick_hz", self.net.tick_hz, TICK_HZ_RANGE)?;
        // スナップショットは tick より頻繁には送らない
        if self.net.snapshot_hz < 1 || self.net.snapshot_hz > self.net.tick_hz {
            return Err(invalid(
                "net.snapshot_hz",
                "1 以上、net.tick_hz 以下にしてください",
            ));
        }
        check_range(
            "net.max_input_buffer",
            self.net.max_input_buffer,
            MAX_INPUT_BUFFER_RANGE,
        )?;
        check_range("net.timeout_s", self.net.timeout_s, TIMEOUT_RANGE)?;

        check_range(
            "limits.violations_to_kick",
            self.limits.violations_to_kick,
            VIOLATIONS_RANGE,
        )?;

        if !LOG_LEVELS.contains(&self.log.level.as_str()) {
            return Err(invalid(
                "log.level",
                "error・warn・info・debug・trace のいずれかを指定してください",
            ));
        }
        Ok(())
    }
}

/// 項目名つきの `ConfigError::Invalid` を作る。
///
/// 引数: `key` 項目名。`reason` 理由。
/// 戻り値: 検査エラー。
fn invalid(key: &'static str, reason: &str) -> ConfigError {
    ConfigError::Invalid {
        key,
        reason: reason.to_string(),
    }
}

/// 値が閉区間 `range` に入るかを検査する。
///
/// 引数: `key` 項目名。`value` 検査する値。`range` (最小, 最大) の閉区間。
/// 戻り値: 範囲内なら `Ok(())`。
/// エラー: 範囲外のとき `ConfigError::Invalid`（範囲を理由に書く）。
fn check_range(key: &'static str, value: u32, range: (u32, u32)) -> Result<(), ConfigError> {
    if value < range.0 || value > range.1 {
        return Err(invalid(
            key,
            &format!("{} 以上 {} 以下で指定してください（指定値: {}）", range.0, range.1, value),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! config の既定値・範囲検査・例ファイルのテスト。

    use super::*;

    #[test]
    fn config_empty_text_uses_all_defaults() {
        // 空の設定は全項目が既定値になる
        let cfg = ServerConfig::from_toml_str("").expect("空の設定は有効");
        assert_eq!(cfg.server.bind, "0.0.0.0:7777");
        assert_eq!(cfg.server.key_file, "server.key");
        assert_eq!(cfg.server.protocol_id, DEFAULT_PROTOCOL_ID);
        assert_eq!(cfg.server.max_clients, 100);
        assert_eq!(cfg.match_cfg.players_per_match, 20);
        assert_eq!(cfg.match_cfg.max_rooms, 5);
        assert!(cfg.match_cfg.fill_with_bots);
        assert_eq!(cfg.match_cfg.start_delay_s, 30);
        assert_eq!(cfg.match_cfg.min_humans, 1);
        assert_eq!(cfg.net.tick_hz, 60);
        assert_eq!(cfg.net.snapshot_hz, 20);
        assert_eq!(cfg.net.max_input_buffer, 5);
        assert_eq!(cfg.net.timeout_s, 10);
        assert_eq!(cfg.limits.violations_to_kick, 30);
        assert_eq!(cfg.log.level, "info");
        assert_eq!(cfg.log.file, "");
        assert_eq!(cfg.auth.mode, AuthMode::Secure);
    }

    #[test]
    fn config_partial_override_keeps_other_defaults() {
        // 一部だけ書いた値が反映され、残りは既定値のまま
        let cfg = ServerConfig::from_toml_str(
            "[match]\nplayers_per_match = 10\n[auth]\nmode = \"unsecure\"\n",
        )
        .expect("範囲内の設定は有効");
        assert_eq!(cfg.match_cfg.players_per_match, 10);
        assert_eq!(cfg.match_cfg.max_rooms, 5);
        assert_eq!(cfg.auth.mode, AuthMode::Unsecure);
    }

    #[test]
    fn config_rejects_out_of_range_value_with_key_name() {
        // 範囲外の値は項目名つきで拒否される
        let err = ServerConfig::from_toml_str("[server]\nmax_clients = 0\n")
            .expect_err("0 は範囲外");
        match err {
            ConfigError::Invalid { key, .. } => assert_eq!(key, "server.max_clients"),
            other => panic!("想定外のエラー: {other:?}"),
        }
    }

    #[test]
    fn config_rejects_min_humans_above_players() {
        // 開始に必要な人間が試合の人数を超える設定は拒否される
        let err = ServerConfig::from_toml_str(
            "[match]\nplayers_per_match = 4\nmin_humans = 5\n",
        )
        .expect_err("min_humans が試合人数を超える");
        assert!(err.to_string().starts_with("match.min_humans:"));
    }

    #[test]
    fn config_rejects_players_above_snapshot_limit() {
        // 1試合の人数は protocol の MAX_PLAYERS（20）を超えると拒否される（スナップショットに載せきれないため）
        let err = ServerConfig::from_toml_str("[match]\nplayers_per_match = 21\n")
            .expect_err("21 人は上限を超える");
        match err {
            ConfigError::Invalid { key, .. } => assert_eq!(key, "match.players_per_match"),
            other => panic!("想定外のエラー: {other:?}"),
        }
    }

    #[test]
    fn config_rejects_snapshot_above_tick() {
        // スナップショット頻度は tick 頻度以下でなければならない
        let err = ServerConfig::from_toml_str("[net]\ntick_hz = 30\nsnapshot_hz = 60\n")
            .expect_err("snapshot_hz が tick_hz を超える");
        assert!(err.to_string().starts_with("net.snapshot_hz:"));
    }

    #[test]
    fn config_rejects_unknown_key() {
        // 綴り違いのキーは黙って無視せず拒否する
        let err = ServerConfig::from_toml_str("[server]\nbnd = \"0.0.0.0:1\"\n")
            .expect_err("未知のキー");
        assert!(matches!(err, ConfigError::Parse { .. }));
    }

    #[test]
    fn config_rejects_bad_log_level_and_bind() {
        // 不正なログレベルと待受アドレスを拒否する
        assert!(ServerConfig::from_toml_str("[log]\nlevel = \"verbose\"\n").is_err());
        assert!(ServerConfig::from_toml_str("[server]\nbind = \"not-an-addr\"\n").is_err());
    }

    #[test]
    fn config_example_file_is_valid_and_matches_defaults() {
        // deploy/server.example.toml が有効で、値が既定値と一致する
        let example = include_str!("../../../deploy/server.example.toml");
        let cfg = ServerConfig::from_toml_str(example).expect("例ファイルは有効");
        assert_eq!(cfg, ServerConfig::default());
    }
}
