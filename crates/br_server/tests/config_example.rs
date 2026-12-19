//! deploy/server.example.toml が config の読込と検査を通り、既定値と一致することを確かめる統合テスト。

// br_server はバイナリのみで lib を持たないため、config.rs を直接取り込む。
// 取り込んだ側で使わない項目が出るので dead_code は許す。
#[allow(dead_code)]
#[path = "../src/config.rs"]
mod config;

use std::path::PathBuf;

use config::ServerConfig;

/*
{
  "責務": { "example_path": "deploy/server.example.toml の絶対パスを作る" },
  "引数": {},
  "戻り値": "例ファイルのパス（CARGO_MANIFEST_DIR から二つ上のリポジトリ直下）",
  "補足": ["テストは crate ごとに別プロセスで動くため、パスはコンパイル時の環境変数から求める"]
}
*/
fn example_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../deploy/server.example.toml")
}

/*
{
  "責務": { "example_text": "例ファイルの中身を読む" },
  "引数": {},
  "戻り値": "例ファイルの全文。読めなければテストを失敗させる",
  "副作用": "ファイルを読む"
}
*/
fn example_text() -> String {
    let path = example_path();
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("例ファイルを読めません ({}): {e}", path.display()))
}

/*
{
  "責務": { "design.md 8.3 の設定項目（節とキーの組）の一覧を返す" },
  "引数": {},
  "戻り値": "(節, キー) の配列。全 18 項目",
  "補足": ["design.md 8.3 の表と同じ順序。項目を増減したら design.md と合わせて直す"]
}
*/
fn design_items() -> [(&'static str, &'static str); 18] {
    [
        ("server", "bind"),
        ("server", "public_addr"),
        ("server", "key_file"),
        ("server", "protocol_id"),
        ("server", "max_clients"),
        ("match", "players_per_match"),
        ("match", "max_rooms"),
        ("match", "fill_with_bots"),
        ("match", "start_delay_s"),
        ("match", "min_humans"),
        ("net", "tick_hz"),
        ("net", "snapshot_hz"),
        ("net", "max_input_buffer"),
        ("net", "timeout_s"),
        ("limits", "violations_to_kick"),
        ("log", "level"),
        ("log", "file"),
        ("auth", "mode"),
    ]
}

#[test]
fn example_file_loads_and_validates() {
    // 例ファイルは読込と validate を通る（ServerConfig::load は内部で検査する）
    let cfg = ServerConfig::load(&example_path()).expect("例ファイルは読めて有効であること");
    cfg.validate().expect("例ファイルの値は範囲内であること");
}

#[test]
fn example_values_match_defaults() {
    // 例ファイルの値は既定値と一致する（既定値を変えたら例も直す）
    let cfg = ServerConfig::load(&example_path()).expect("例ファイルは有効であること");
    assert_eq!(cfg, ServerConfig::default());
}

#[test]
fn example_contains_all_design_items() {
    // design.md 8.3 の全項目が例ファイルに書かれている（コメントアウトではなく値として）
    let text = example_text();
    let table: toml::Table = toml::from_str(&text).expect("例ファイルは TOML として解釈できること");
    for (section, key) in design_items() {
        let found = table
            .get(section)
            .and_then(|v| v.as_table())
            .and_then(|t| t.get(key));
        assert!(found.is_some(), "例ファイルに {section}.{key} がありません");
    }
    // 項目数の取りこぼし検知: 例ファイルの節の中身は design の 18 項目だけ
    let mut count = 0;
    for (_, v) in table.iter() {
        count += v.as_table().map_or(0, |t| t.len());
    }
    assert_eq!(
        count,
        design_items().len(),
        "例ファイルに design.md 8.3 にない項目があります"
    );
}

#[test]
fn example_has_japanese_comment_on_every_key() {
    // 各キーの直前行に日本語のコメント（#）がある
    let text = example_text();
    let lines: Vec<&str> = text.lines().collect();
    for (section, key) in design_items() {
        let pos = lines
            .iter()
            .position(|l| l.trim_start().starts_with(&format!("{key} =")))
            .unwrap_or_else(|| panic!("{section}.{key} の行がありません"));
        let prev = if pos == 0 { "" } else { lines[pos - 1].trim() };
        assert!(
            prev.starts_with('#') && !prev.is_ascii(),
            "{section}.{key} の直前に日本語のコメントがありません"
        );
    }
}
