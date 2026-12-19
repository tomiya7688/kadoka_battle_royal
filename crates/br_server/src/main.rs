//! br-server: バトルロワイヤルの専用サーバー（コマンドの入口）。

#![forbid(unsafe_code)]

mod auth;
mod bench;
mod config;
mod logging;
mod room;
mod server;
mod validate;

use std::path::PathBuf;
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
    /// 性能測定を行う。
    Bench {
        /// 測定する試合数。
        #[arg(long, default_value_t = 1)]
        matches: u32,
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
  "責務": { "main": "引数を解釈し、サブコマンドまたはサーバー起動へ振り分ける" },
  "処理": [
    "clap で引数を解釈する",
    "keygen・token・check・bench は未実装として終了コード 2 を返す",
    "サブコマンドなしの場合は設定を読み検査し、ログを初期化してから未実装として終了する"
  ],
  "戻り値": { "exit": "終了コード。成功時 0、未実装と設定エラー時は 2 と 1" },
  "エラー": {
    "設定エラー": "設定の読み込み・検査に失敗すると、理由を標準エラーに出して 1 を返す",
    "ログ初期化失敗": "ログの初期化に失敗すると、理由を標準エラーに出して 1 を返す"
  },
  "副作用": { "ログ": "グローバルの tracing subscriber を登録する" }
}
*/
fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Keygen { .. }) => not_implemented("keygen"),
        Some(Command::Token { .. }) => not_implemented("token"),
        Some(Command::Check { .. }) => not_implemented("check"),
        Some(Command::Bench { .. }) => not_implemented("bench"),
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
            not_implemented("起動")
        }
    }
}
