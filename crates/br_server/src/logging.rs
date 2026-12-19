//! tracing の初期化（ログレベルは server.toml の log.level から決める）。

use std::str::FromStr;

use tracing::Level;

/*
{
  "責務": { "init_logging": "tracing の標準出力への出力を、指定レベルで初期化する" },
  "処理": [
    "レベル名を tracing の Level に変換する",
    "標準出力・指定レベルの subscriber を登録する"
  ],
  "引数": { "level": "error・warn・info・debug・trace のいずれかのレベル名" },
  "戻り値": { "result": "初期化に成功したら Ok(())。既に初期化済みなら Err" },
  "エラー": {
    "不正なレベル名": "Level に変換できない文字列を渡した",
    "二重初期化": "グローバルの subscriber が既に登録済み"
  },
  "副作用": { "グローバル subscriber": "プロセス全体の tracing 出力先を登録する" },
  "補足": ["ログファイル（log.file）への出力は後続の作業で扱う"]
}
*/
pub fn init_logging(level: &str) -> Result<(), String> {
    // レベル名を解釈する。不正な名前は設定の検査で弾いているが、念のため確認する
    let level = Level::from_str(level).map_err(|e| format!("ログレベルが不正です: {e}"))?;
    // 標準出力に、指定レベル以上のログだけを書く
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stdout)
        .try_init()
        .map_err(|e| format!("ログの初期化に失敗: {e}"))
}
