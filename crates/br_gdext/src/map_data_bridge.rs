//! map_data_bridge: マップファイル（JSON 文字列）を読み、br_core の `MapFile` へ渡す橋渡し。
//!
//! 役割: JSON の解析（serde_json）はこの crate だけが行う。形式の検証は br_core の `validate` に任せる。
//! 補足: 同じ文字列は同じ結果になる。失敗は利用者に見せる日本語の文字列で返す。

use br_core::map_data::{validate, MapFile};

/*
{
  "責務": { "parse_map_file_json": "マップファイルの JSON 文字列を読み、検証を通った MapFile を返す" },
  "処理": [
    "serde_json で JSON を MapFile に読む（未知の項目・小数・型の違いはここで拒否）",
    "読んだ MapFile を br_core の validate で検証する",
    "両方に通れば MapFile を返す"
  ],
  "引数": { "text": "マップファイルの JSON 文字列（UTF-8）" },
  "戻り値": { "result": "検証を通った MapFile。失敗は説明の文字列" },
  "エラー": {
    "形式エラー": "JSON の構文・項目・型が合わない（serde_json の説明を含む）",
    "内容エラー": "形式は合うが br_core の検証に通らない（検証の説明を含む）"
  },
  "副作用": "なし。ファイルは読まず、文字列だけを扱う",
  "補足": ["箱の並び順はそのまま保つ。並べ替えはしない"]
}
*/
pub fn parse_map_file_json(text: &str) -> Result<MapFile, String> {
    // JSON を構造に読む。未知の項目や小数の値はここで失敗する
    let file: MapFile =
        serde_json::from_str(text).map_err(|e| format!("形式エラー: JSON を読めません: {e}"))?;
    // 内容（版・範囲・箱の重複など）を br_core で確かめる
    validate(&file).map_err(|e| format!("内容エラー: {e}"))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    // テスト専用の値（寸法・数の上限・刻みは未決。既定値としては使わない）
    use super::*;

    /// テスト専用の値のマップファイル。箱の並びは「テスト箱A」「テスト箱B」の順。
    const SAMPLE: &str = r#"{
        "format_version": 1,
        "map_id": "test_map",
        "name": "テスト用",
        "bounds": { "min_x": -1000, "max_x": 1000, "min_z": -1000, "max_z": 1000 },
        "ground_y": 0,
        "boxes": [
            { "id": "テスト箱A", "center_x": 0, "center_z": 0, "base_y": 0,
              "size_x": 200, "size_y": 300, "size_z": 200 },
            { "id": "テスト箱B", "center_x": 500, "center_z": -500, "base_y": 0,
              "size_x": 150, "size_y": 250, "size_z": 100 }
        ]
    }"#;

    #[test]
    fn map_data_bridge_reads_boxes_in_file_order() {
        // 正しい JSON は検証を通り、箱の並びはファイルの順番のまま
        let file = parse_map_file_json(SAMPLE).expect("テスト専用の値は読めるはず");
        assert_eq!(file.map_id, "test_map");
        let ids: Vec<&str> = file.boxes.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, vec!["テスト箱A", "テスト箱B"]);
        assert_eq!(file.boxes[1].center_x, 500);
    }

    #[test]
    fn map_data_bridge_same_file_gives_same_result() {
        // 同じ文字列は何度読んでも同じ結果になる
        let first = parse_map_file_json(SAMPLE);
        let second = parse_map_file_json(SAMPLE);
        assert_eq!(first, second);
    }

    #[test]
    fn map_data_bridge_unknown_field_is_format_error() {
        // 知らない項目は形式エラーになる
        let text = SAMPLE.replace("\"ground_y\": 0,", "\"ground_y\": 0, \"extra\": 1,");
        let err = parse_map_file_json(&text).unwrap_err();
        assert!(err.starts_with("形式エラー"), "{err}");
        assert!(err.contains("extra"), "{err}");
    }

    #[test]
    fn map_data_bridge_fraction_is_format_error() {
        // 小数のセンチメートルは形式エラーになる（整数だけを受け付ける）
        let text = SAMPLE.replace("\"center_x\": 0,", "\"center_x\": 0.5,");
        let err = parse_map_file_json(&text).unwrap_err();
        assert!(err.starts_with("形式エラー"), "{err}");
    }

    #[test]
    fn map_data_bridge_broken_json_is_format_error() {
        // 構文の誤りは形式エラーになる
        let err = parse_map_file_json("{ \"format_version\": 1,").unwrap_err();
        assert!(err.starts_with("形式エラー"), "{err}");
    }

    #[test]
    fn map_data_bridge_unsupported_version_is_content_error() {
        // 形式は合うが版が対応外なら内容エラーになる
        let text = SAMPLE.replace("\"format_version\": 1,", "\"format_version\": 2,");
        let err = parse_map_file_json(&text).unwrap_err();
        assert!(err.starts_with("内容エラー"), "{err}");
        assert!(err.contains("対応していない形式の版"), "{err}");
    }

    #[test]
    fn map_data_bridge_duplicate_id_is_content_error() {
        // 箱の id の重複は内容エラーになり、どの id かを示す
        let text = SAMPLE.replace("テスト箱B", "テスト箱A");
        let err = parse_map_file_json(&text).unwrap_err();
        assert!(err.starts_with("内容エラー"), "{err}");
        assert!(err.contains("テスト箱A"), "{err}");
    }
}
