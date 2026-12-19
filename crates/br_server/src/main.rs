//! br-server: バトルロワイヤルの専用サーバー（コマンドの入口）。

#![forbid(unsafe_code)]

mod auth;
mod bench;
mod config;
mod logging;
mod room;
mod server;
mod validate;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// 未実装のサブコマンドが返す終了コード。
const EXIT_NOT_IMPLEMENTED: u8 = 2;

/*
{
  "責務": { "Cli": "コマンドラインの引数（サブコマンドと起動時の --config）を解釈する" },
  "フィールド": {
    "config": "server.toml のパス。サブコマンドなしで起動するときに使う",
    "command": "サブコマンド。省略時はサーバーを起動する"
  },
  "補足": ["design.md 8.2 のコマンド表に対応する"]
}
*/
#[derive(Debug, Parser)]
#[command(name = "br-server", version, about = "バトルロワイヤル専用サーバー")]
struct Cli {
    /// server.toml のパス（サブコマンドなしの起動で使う）。
    #[arg(long, global = false)]
    config: Option<PathBuf>,
    /// 実行するサブコマンド。省略時はサーバーを起動する。
    #[command(subcommand)]
    command: Option<Command>,
}

/*
{
  "責務": { "Command": "br-server のサブコマンド（keygen・token・check・bench）を表す" },
  "補足": ["サーバーの起動は引数なし、または --config だけで行う（Command を使わない）"]
}
*/
#[derive(Debug, Subcommand)]
enum Command {
    /// 32 バイトの秘密鍵を作る。
    Keygen {
        /// 出力先ファイル（既定 server.key）。
        #[arg(long, default_value = "server.key")]
        out: PathBuf,
    },
    /// 招待用の接続トークン（base64）を発行する。
    Token {
        /// server.toml のパス。
        #[arg(long)]
        config: PathBuf,
        /// 参加者の名前。
        #[arg(long)]
        name: String,
        /// トークンの有効時間（例: 24h）。
        #[arg(long, default_value = "24h")]
        ttl: String,
    },
    /// 設定の検証だけ行う。
    Check {
        /// server.toml のパス。
        #[arg(long)]
        config: PathBuf,
    },
    /// 性能測定を行う（ボットだけの試合を回し、tick 時間を測る）。
    Bench {
        /// 同時に回す試合数。
        #[arg(long, default_value_t = 8)]
        matches: u32,
        /// 1 試合あたりの tick 数。
        #[arg(long, default_value_t = 600)]
        ticks: u32,
    },
}

/// 未実装のサブコマンドを表示し、終了コード 2 を返す。
///
/// 引数: `name` サブコマンド名（利用者に表示する）。
/// 戻り値: 終了コード 2。
fn not_implemented(name: &str) -> ExitCode {
    eprintln!("{name}: 未実装です（後続の作業で実装します）");
    ExitCode::from(EXIT_NOT_IMPLEMENTED)
}

/*
{
  "責務": { "run_keygen": "keygen サブコマンドを実行し、結果を表示する" },
  "処理": ["auth::keygen で鍵ファイルを作る", "成功したらパスを標準出力へ、失敗は標準エラーへ出す"],
  "引数": { "out": "出力先の鍵ファイルのパス" },
  "戻り値": { "exit": "成功なら 0、失敗なら 1" },
  "エラー": { "鍵の生成失敗": "既存ファイルがある、作れない等で終了コード 1" },
  "補足": ["鍵の中身は表示しない"]
}
*/
/// keygen サブコマンドを実行する。
///
/// 引数: `out` 出力先の鍵ファイルのパス。
/// 戻り値: 成功なら 0、失敗なら 1。
fn run_keygen(out: &Path) -> ExitCode {
    match auth::keygen(out) {
        Ok(()) => {
            println!("鍵を作りました: {}", out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("鍵の生成に失敗: {e}");
            ExitCode::from(1)
        }
    }
}

/*
{
  "責務": { "run_token": "token サブコマンドを実行し、接続トークンを標準出力へ出す" },
  "処理": [
    "設定を読んで検査する",
    "有効期限の文字列を秒数に直す",
    "接続先のアドレスを決める（public_addr があれば優先、なければ bind）",
    "乱数のクライアント ID で auth::issue_token を呼ぶ",
    "トークンを標準出力へ、発行の旨を標準エラーへ出す"
  ],
  "引数": {
    "config_path": "server.toml のパス",
    "name": "参加者の名前（表示のみ）",
    "ttl": "有効期限の文字列（例: 24h）"
  },
  "戻り値": { "exit": "成功なら 0、失敗なら 1" },
  "エラー": { "各段階の失敗": "設定・有効期限・アドレス・発行の失敗はいずれも終了コード 1" },
  "補足": ["トークン本体は標準出力にだけ出し、ログには出さない"]
}
*/
/// token サブコマンドを実行する。
///
/// 引数: `config_path` server.toml のパス。`name` 参加者の名前。`ttl` 有効期限の文字列。
/// 戻り値: 成功なら 0、失敗なら 1。
fn run_token(config_path: &Path, name: &str, ttl: &str) -> ExitCode {
    let cfg = match config::ServerConfig::load(config_path) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("設定エラー: {e}");
            return ExitCode::from(1);
        }
    };
    let expire_secs = match auth::parse_ttl_secs(ttl) {
        Ok(secs) => secs,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    // クライアントが接続するアドレス。NAT 越しでは public_addr を使う
    let addr_text = if cfg.server.public_addr.is_empty() {
        cfg.server.bind.as_str()
    } else {
        cfg.server.public_addr.as_str()
    };
    let server_addr: SocketAddr = match addr_text.parse() {
        Ok(addr) => addr,
        Err(e) => {
            eprintln!("接続先アドレスが不正です ({addr_text}): {e}");
            return ExitCode::from(1);
        }
    };
    match auth::issue_token(
        Path::new(&cfg.server.key_file),
        server_addr,
        cfg.server.protocol_id,
        expire_secs,
        auth::random_client_id(),
    ) {
        Ok(token) => {
            println!("{token}");
            eprintln!("トークンを発行しました: {name}（有効 {ttl}）");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("トークンの発行に失敗: {e}");
            ExitCode::from(1)
        }
    }
}

/*
{
  "責務": { "run_server": "設定から試合の管理者を作り、停止要求まで UDP の待受と tick を回す" },
  "処理": [
    "停止フラグを作り、Ctrl+C・SIGTERM で立つようにする",
    "[match] 節の設定で RoomManager を作る",
    "server::run_with で待受と tick を実行する"
  ],
  "引数": { "cfg": "検査済みの設定" },
  "戻り値": { "exit": "正常終了は 0、停止ハンドラ登録・実行の失敗は 1" },
  "エラー": { "各段階の失敗": "理由を標準エラーに出して 1 を返す" },
  "副作用": { "ネットワーク": "UDP を開き、停止までの間待ち受ける", "シグナル": "停止ハンドラを登録する" }
}
*/
/// 試合サーバーを起動し、停止要求まで動かす。
///
/// 引数: `cfg` 検査済みの設定。
/// 戻り値: 正常終了は 0、失敗は 1。
fn run_server(cfg: &config::ServerConfig) -> ExitCode {
    let stop = server::StopFlag::new();
    if let Err(e) = server::install_stop_handler(&stop) {
        eprintln!("停止ハンドラの登録に失敗: {e}");
        return ExitCode::from(1);
    }
    let host = room::RoomManager::new(&cfg.match_cfg);
    match server::run_with(cfg, host, &stop) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "サーバーの実行に失敗しました");
            eprintln!("サーバーの実行に失敗: {e}");
            ExitCode::from(1)
        }
    }
}

/*
{
  "責務": { "main": "引数を解釈し、サブコマンドまたはサーバー起動へ振り分ける" },
  "処理": [
    "clap で引数を解釈する",
    "keygen・token は run_keygen・run_token に渡す",
    "bench は bench::run_cli に渡す",
    "サブコマンドなしの場合は設定を読み検査し、ログを初期化してから run_server で試合サーバーを動かす",
    "check は未実装として終了コード 2 を返す"
  ],
  "戻り値": { "exit": "終了コード。正常終了 0、設定・起動・実行の失敗 1、未実装 2" },
  "エラー": {
    "設定エラー": "設定の読み込み・検査に失敗すると、理由を標準エラーに出して 1 を返す",
    "ログ初期化失敗": "ログの初期化に失敗すると、理由を標準エラーに出して 1 を返す",
    "サーバー実行の失敗": "停止ハンドラ登録・run_with の失敗は理由を標準エラーに出して 1 を返す"
  },
  "副作用": { "ログ": "グローバルの tracing subscriber を登録する", "シグナル": "Ctrl+C・SIGTERM の停止ハンドラを登録する" }
}
*/
fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Keygen { out }) => run_keygen(&out),
        Some(Command::Token { config, name, ttl }) => run_token(&config, &name, &ttl),
        Some(Command::Check { .. }) => not_implemented("check"),
        Some(Command::Bench { matches, ticks }) => bench::run_cli(matches, ticks),
        None => {
            // 起動: 設定を読んで検査し、ログを設定のレベルで初期化する
            let path = cli
                .config
                .unwrap_or_else(|| PathBuf::from("server.toml"));
            let cfg = match config::ServerConfig::load(&path) {
                Ok(cfg) => cfg,
                Err(e) => {
                    eprintln!("設定エラー: {e}");
                    return ExitCode::from(1);
                }
            };
            if let Err(e) = logging::init_logging(&cfg.log.level) {
                eprintln!("{e}");
                return ExitCode::from(1);
            }
            tracing::info!(bind = %cfg.server.bind, "設定を読み込みました");
            run_server(&cfg)
        }
    }
}
