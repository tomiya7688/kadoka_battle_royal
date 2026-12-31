//! map_data_bridge: マップファイル（JSON 文字列）を読み、br_core の `MapFile` へ渡す橋渡し。
//!
//! 役割: JSON の解析（serde_json）はこの crate だけが行う。形式の検証は br_core の `validate` に任せる。
//! 補足: 同じ文字列は同じ結果になる。失敗は利用者に見せる日本語の文字列で返す。

use br_core::map_data::{validate, MapFile};
use godot::prelude::*;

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

/*
{
  "責務": { "normalize_map_file_json": "マップファイルの JSON 文字列を検証し、決まった書式の JSON 文字列に整えて返す" },
  "処理": [
    "parse_map_file_json で読んで検証する",
    "検証を通った MapFile を serde_json で整形して書き出す（項目の順は宣言の順）",
    "末尾に改行を付けて返す"
  ],
  "引数": { "text": "マップファイルの JSON 文字列（UTF-8）" },
  "戻り値": { "result": "整形した JSON 文字列。失敗は説明の文字列" },
  "エラー": { "形式エラー・内容エラー": "parse_map_file_json と同じ" },
  "副作用": "なし",
  "補足": ["同じ内容なら空白や改行が違っても同じ出力になる。箱の並び順はそのまま保つ"]
}
*/
pub fn normalize_map_file_json(text: &str) -> Result<String, String> {
    // 読んで検証する（失敗はそのまま返す）
    let file = parse_map_file_json(text)?;
    // 項目の順は構造体の宣言の順になる
    let body = serde_json::to_string_pretty(&file)
        .map_err(|e| format!("形式エラー: JSON を書き出せません: {e}"))?;
    Ok(format!("{body}\n"))
}

/*
{
  "責務": { "BrMapFile": "マップファイルの検証と整形を GDScript へ渡す（開発者用エディターが使う）" },
  "フィールド": {},
  "補足": ["RefCounted。GDScript からは ClassDB.instantiate(\"BrMapFile\") で作る。状態は持たない"]
}
*/
#[derive(GodotClass)]
#[class(base=RefCounted, init)]
pub struct BrMapFile {}

#[godot_api]
impl BrMapFile {
    /*
    {
      "責務": { "normalize": "マップファイルの JSON 文字列を検証して整形する" },
      "引数": { "text": "マップファイルの JSON 文字列" },
      "戻り値": {
        "ok": "成功なら true",
        "text": "成功時は整形した JSON 文字列。失敗時は空",
        "error": "失敗時は説明（形式エラーまたは内容エラーで始まる）。成功時は空"
      },
      "副作用": "なし"
    }
    */
    /// マップファイルの JSON 文字列を検証して整形する。
    #[func]
    fn normalize(&self, text: GString) -> VarDictionary {
        let mut dict = VarDictionary::new();
        match normalize_map_file_json(&text.to_string()) {
            Ok(out) => {
                dict.set("ok", true);
                dict.set("text", &GString::from(out.as_str()).to_variant());
                dict.set("error", &GString::new().to_variant());
            }
            Err(msg) => {
                dict.set("ok", false);
                dict.set("text", &GString::new().to_variant());
                dict.set("error", &GString::from(msg.as_str()).to_variant());
            }
        }
        dict
    }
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

    #[test]
    fn map_data_bridge_normalize_is_idempotent() {
        // 整形した結果を再び整形しても同じ文字列になる（書式の揺れが残らない）
        let once = normalize_map_file_json(SAMPLE).expect("テスト専用の値は整形できるはず");
        let twice = normalize_map_file_json(&once).expect("整形結果は読み直せるはず");
        assert_eq!(once, twice);
    }

    #[test]
    fn map_data_bridge_normalize_ignores_whitespace() {
        // 空白や改行だけが違うファイルは同じ出力になる
        let compact = r#"{"format_version":1,"map_id":"test_map","name":"テスト用","bounds":{"min_x":-1000,"max_x":1000,"min_z":-1000,"max_z":1000},"ground_y":0,"boxes":[{"id":"テスト箱A","center_x":0,"center_z":0,"base_y":0,"size_x":200,"size_y":300,"size_z":200},{"id":"テスト箱B","center_x":500,"center_z":-500,"base_y":0,"size_x":150,"size_y":250,"size_z":100}]}"#;
        assert_eq!(
            normalize_map_file_json(SAMPLE).unwrap(),
            normalize_map_file_json(compact).unwrap()
        );
    }

    #[test]
    fn map_data_bridge_normalize_keeps_box_order() {
        // 整形後も箱の並びはファイルの順番のまま
        let out = normalize_map_file_json(SAMPLE).unwrap();
        let a = out.find("テスト箱A").expect("箱Aがあるはず");
        let b = out.find("テスト箱B").expect("箱Bがあるはず");
        assert!(a < b);
    }

    #[test]
    fn map_data_bridge_normalize_rejects_invalid_content() {
        // 検証に通らない内容は整形せず、内容エラーを返す
        let text = SAMPLE.replace("\"size_x\": 200", "\"size_x\": 0");
        let err = normalize_map_file_json(&text).unwrap_err();
        assert!(err.starts_with("内容エラー"), "{err}");
    }
}
