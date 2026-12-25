//! マップファイル（形式の版1: 建物の箱まで）の型と検証。JSON の解析は br_gdext が行い、ここは純粋なデータ型と検証だけを持つ。
//!
//! 単位: 長さは整数のセンチメートル（cm）。配列の順番はそのまま配置の順番になり、並べ替えはしない。
//! 寸法・数の上限・座標の刻みは未決のため、この module に既定値は置かない。

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

/// 対応するマップファイルの形式の版。これ以外の版は読み込みを拒否する。
pub const FORMAT_VERSION: u32 = 1;

// FNV-1a（64 ビット）の初期値と素数。アルゴリズムの標準値で、マップの寸法とは無関係
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/*
{
  "責務": { "MapBounds": "戦場の範囲を x と z の最小・最大（cm）で持つ" },
  "フィールド": {
    "min_x": "x の最小値（cm）",
    "max_x": "x の最大値（cm）。min_x より大きいこと",
    "min_z": "z の最小値（cm）",
    "max_z": "z の最大値（cm）。min_z より大きいこと"
  },
  "補足": ["JSON の項目名はこの名前と同じ。未知の項目は読み込みで拒否する"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapBounds {
    /// x の最小値（cm）。
    pub min_x: i32,
    /// x の最大値（cm）。min_x より大きいこと。
    pub max_x: i32,
    /// z の最小値（cm）。
    pub min_z: i32,
    /// z の最大値（cm）。min_z より大きいこと。
    pub max_z: i32,
}

/*
{
  "責務": { "BoxSpec": "建物の箱 1 つを軸平行の直方体（cm）として持つ" },
  "フィールド": {
    "id": "箱の識別子。空でなく、マップ内で重複しないこと",
    "center_x": "箱の中心の x（cm）",
    "center_z": "箱の中心の z（cm）",
    "base_y": "箱の底の高さ（cm）",
    "size_x": "x 方向の幅（cm）。正の値",
    "size_y": "高さ（cm）。正の値",
    "size_z": "z 方向の奥行き（cm）。正の値"
  },
  "補足": ["回転はしない（軸平行のみ）。中心の位置は整数のため、幅が奇数の箱の端は半センチの位置になりうる"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoxSpec {
    /// 箱の識別子。空でなく、マップ内で重複しないこと。
    pub id: String,
    /// 箱の中心の x（cm）。
    pub center_x: i32,
    /// 箱の中心の z（cm）。
    pub center_z: i32,
    /// 箱の底の高さ（cm）。
    pub base_y: i32,
    /// x 方向の幅（cm）。正の値。
    pub size_x: i32,
    /// 高さ（cm）。正の値。
    pub size_y: i32,
    /// z 方向の奥行き（cm）。正の値。
    pub size_z: i32,
}

/*
{
  "責務": { "MapFile": "マップファイル 1 つ（形式の版1）の内容を持つ" },
  "フィールド": {
    "format_version": "形式の版。FORMAT_VERSION と一致すること",
    "map_id": "マップの識別子。空でないこと",
    "name": "表示名",
    "bounds": "戦場の範囲（cm）",
    "ground_y": "平らな地面の高さ（cm）",
    "boxes": "建物の箱の並び。この順番がそのまま配置の順番"
  },
  "補足": ["JSON の項目名は各フィールド名と同じ。未知の項目は読み込みで拒否する"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapFile {
    /// 形式の版。FORMAT_VERSION と一致すること。
    pub format_version: u32,
    /// マップの識別子。空でないこと。
    pub map_id: String,
    /// 表示名。
    pub name: String,
    /// 戦場の範囲（cm）。
    pub bounds: MapBounds,
    /// 平らな地面の高さ（cm）。
    pub ground_y: i32,
    /// 建物の箱の並び。この順番がそのまま配置の順番。
    pub boxes: Vec<BoxSpec>,
}

/*
{
  "責務": { "MapFileError": "マップファイルの内容が検証に通らなかった理由を表す" },
  "フィールド": {
    "UnsupportedFormatVersion": "知らない形式の版（found を持つ）",
    "EmptyMapId": "map_id が空",
    "InvalidBounds": "bounds の min が max 以上",
    "EmptyBoxId": "箱の id が空（index は boxes の位置）",
    "DuplicateBoxId": "箱の id が重複（id を持つ）",
    "InvalidBoxSize": "箱の寸法に 0 以下がある（id を持つ）",
    "BoxOutsideBounds": "箱の底面が bounds の外にある（id を持つ）"
  },
  "補足": ["Display は利用者に見せる日本語の説明を返す"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapFileError {
    /// 知らない形式の版。found は読んだ版の値。
    UnsupportedFormatVersion { found: u32 },
    /// map_id が空。
    EmptyMapId,
    /// bounds の min が max 以上。
    InvalidBounds,
    /// 箱の id が空。index は boxes 内の位置。
    EmptyBoxId { index: usize },
    /// 箱の id が重複している。
    DuplicateBoxId { id: String },
    /// 箱の寸法に 0 以下がある。
    InvalidBoxSize { id: String },
    /// 箱の底面が bounds の外にある。
    BoxOutsideBounds { id: String },
}

impl fmt::Display for MapFileError {
    /// 処理: 失敗の種類ごとに、利用者に見せる日本語の説明を書く。
    /// 引数: f（書き込み先の整形器）。
    /// 戻り値: 整形の成否。
    /// 補足: 値（id や版）を文に含めて、どの箱・どの版が原因かを示す。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapFileError::UnsupportedFormatVersion { found } => write!(
                f,
                "対応していない形式の版です（読んだ版: {found}、対応: {FORMAT_VERSION}）"
            ),
            MapFileError::EmptyMapId => write!(f, "map_id が空です"),
            MapFileError::InvalidBounds => write!(f, "bounds の最小値が最大値以上です"),
            MapFileError::EmptyBoxId { index } => {
                write!(f, "箱の id が空です（boxes の {index} 番目）")
            }
            MapFileError::DuplicateBoxId { id } => write!(f, "箱の id が重複しています: {id}"),
            MapFileError::InvalidBoxSize { id } => {
                write!(f, "箱の寸法が 0 以下です: {id}")
            }
            MapFileError::BoxOutsideBounds { id } => {
                write!(f, "箱が bounds の外にあります: {id}")
            }
        }
    }
}

impl std::error::Error for MapFileError {}

/*
{
  "責務": { "map_check": "マップファイルの形式の検査を行い、見つかった失敗をすべて種類ごとに集める" },
  "処理": [
    "形式の版・map_id・bounds をこの順に確かめ、失敗があれば追加する",
    "boxes を先頭から順に調べ、箱ごとに最初に見つかった失敗を 1 つだけ追加する（id の空、id の重複、寸法の正値、bounds の内側）",
    "追加された失敗を、見つかった順のまま返す"
  ],
  "引数": { "file": "検査するマップファイル" },
  "戻り値": { "errors": "見つかった失敗の並び。空なら問題なし。先頭は validate が返す失敗と同じ" },
  "エラー": {
    "UnsupportedFormatVersion": "形式の版が対応外",
    "EmptyMapId": "map_id が空",
    "InvalidBounds": "bounds が空の範囲",
    "EmptyBoxId": "箱の id が空",
    "DuplicateBoxId": "箱の id が前の箱と重複",
    "InvalidBoxSize": "箱の幅・高さ・奥行きのどれかが 0 以下",
    "BoxOutsideBounds": "箱の底面の一部が bounds の外"
  },
  "補足": [
    "副作用はない。同じ入力には同じ順番の結果を返す",
    "箱の寸法の上限・数の上限・座標の刻みは未決のため、ここでは検査しない",
    "重複の判定は BTreeSet を使い、順序に依存しない"
  ]
}
*/
pub fn map_check(file: &MapFile) -> Vec<MapFileError> {
    // 見つかった失敗を、見つかった順に集める
    let mut errors = Vec::new();
    // 形式の版を確かめる。知らない版は読み込みを拒否する
    if file.format_version != FORMAT_VERSION {
        errors.push(MapFileError::UnsupportedFormatVersion {
            found: file.format_version,
        });
    }
    // map_id は空であってはならない
    if file.map_id.is_empty() {
        errors.push(MapFileError::EmptyMapId);
    }
    // 範囲は両方向に正の幅を持つこと
    let b = &file.bounds;
    if b.min_x >= b.max_x || b.min_z >= b.max_z {
        errors.push(MapFileError::InvalidBounds);
    }
    // 既に見た箱の id。重複の判定に使う
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (index, spec) in file.boxes.iter().enumerate() {
        // id は空であってはならない。この箱の他の検査は行わない
        if spec.id.is_empty() {
            errors.push(MapFileError::EmptyBoxId { index });
            continue;
        }
        // 同じ id が前にあれば重複。この箱の他の検査は行わない
        if !seen.insert(spec.id.as_str()) {
            errors.push(MapFileError::DuplicateBoxId {
                id: spec.id.clone(),
            });
            continue;
        }
        // 寸法は全て正の値であること
        if spec.size_x <= 0 || spec.size_y <= 0 || spec.size_z <= 0 {
            errors.push(MapFileError::InvalidBoxSize {
                id: spec.id.clone(),
            });
            continue;
        }
        // 底面が bounds の内側に収まるかを、中心の 2 倍の値で確かめる（半センチを丸めない）
        let left2 = 2 * i64::from(spec.center_x) - i64::from(spec.size_x);
        let right2 = 2 * i64::from(spec.center_x) + i64::from(spec.size_x);
        let near2 = 2 * i64::from(spec.center_z) - i64::from(spec.size_z);
        let far2 = 2 * i64::from(spec.center_z) + i64::from(spec.size_z);
        if left2 < 2 * i64::from(b.min_x)
            || right2 > 2 * i64::from(b.max_x)
            || near2 < 2 * i64::from(b.min_z)
            || far2 > 2 * i64::from(b.max_z)
        {
            errors.push(MapFileError::BoxOutsideBounds {
                id: spec.id.clone(),
            });
        }
    }
    errors
}

/*
{
  "責務": { "validate": "マップファイルの内容が形式の決まりに合うかを確かめる" },
  "処理": [
    "形式の版が FORMAT_VERSION と一致するかを確かめる",
    "map_id が空でないかを確かめる",
    "bounds の min が max より小さいかを確かめる",
    "boxes を先頭から順に調べ、id の空・重複、寸法の正値、bounds の内側かを確かめる",
    "最初に見つけた失敗を返す"
  ],
  "引数": { "file": "検証するマップファイル" },
  "戻り値": { "result": "問題がなければ Ok(())。最初の失敗は MapFileError" },
  "エラー": {
    "UnsupportedFormatVersion": "形式の版が対応外",
    "EmptyMapId": "map_id が空",
    "InvalidBounds": "bounds が空の範囲",
    "EmptyBoxId": "箱の id が空",
    "DuplicateBoxId": "箱の id が前の箱と重複",
    "InvalidBoxSize": "箱の幅・高さ・奥行きのどれかが 0 以下",
    "BoxOutsideBounds": "箱の底面の一部が bounds の外"
  },
  "補足": [
    "副作用はない。同じ入力には同じ結果を返す",
    "箱の底面の内側判定は、中心の 2 倍の値を使って整数だけで行う（半センチの位置を丸めない）",
    "重複の判定は BTreeSet を使い、順序に依存しない"
  ]
}
*/
pub fn validate(file: &MapFile) -> Result<(), MapFileError> {
    // map_check の結果の先頭を返す。失敗がなければ Ok
    match map_check(file).into_iter().next() {
        Some(first) => Err(first),
        None => Ok(()),
    }
}

/*
{
  "責務": { "content_hash": "マップファイルの内容から、決まった順の直列化を経て決定的な 64 ビットの値を作る" },
  "処理": [
    "postcard で MapFile を直列化する。フィールドは宣言の順、配列は並びのままの順で書かれる",
    "直列化したバイト列に FNV-1a（64 ビット）を掛けて値を作る",
    "作った値を返す"
  ],
  "引数": { "file": "ハッシュを作るマップファイル" },
  "戻り値": { "hash": "内容から作った 64 ビットの値。同じ内容なら同じ値" },
  "エラー": { "直列化の失敗": "postcard の直列化が失敗したとき（通常は起きない）" },
  "副作用": "なし",
  "補足": [
    "暗号学的な強さはない。同じ内容かを確かめる一致の確認にだけ使う",
    "JSON の空白や改行は内容に含まれないため、ファイルの書式が違っても同じ値になる",
    "箱の並び順は内容の一部なので、並べ替えると値が変わる",
    "整数は固定の表現で書かれ、OS のバイト順に依存しない"
  ]
}
*/
pub fn content_hash(file: &MapFile) -> Result<u64, postcard::Error> {
    // 決まった順の直列化。フィールドと配列の順番がそのまま入る
    let bytes = postcard::to_allocvec(file)?;
    // FNV-1a（64 ビット）で畳み込む。定数はアルゴリズムの標準値
    let mut hash: u64 = FNV_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    Ok(hash)
}

#[cfg(test)]
mod tests {
    // テスト専用の値（寸法・数の上限・刻みは未決。既定値としては使わない）
    use super::*;

    /// テスト専用の値の箱を 1 つ作る。
    fn sample_box(id: &str, center_x: i32, center_z: i32) -> BoxSpec {
        BoxSpec {
            id: id.to_string(),
            center_x,
            center_z,
            base_y: 0,
            size_x: 200,
            size_y: 300,
            size_z: 200,
        }
    }

    /// テスト専用の値のマップを作る。範囲は x・z とも -1000..=1000 cm。
    fn sample_file(boxes: Vec<BoxSpec>) -> MapFile {
        MapFile {
            format_version: FORMAT_VERSION,
            map_id: "test_map".to_string(),
            name: "テスト用".to_string(),
            bounds: MapBounds {
                min_x: -1000,
                max_x: 1000,
                min_z: -1000,
                max_z: 1000,
            },
            ground_y: 0,
            boxes,
        }
    }

    #[test]
    fn map_data_valid_file_passes() {
        // 正しい箱は検証を通る
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("b", 500, -500)]);
        assert_eq!(validate(&file), Ok(()));
    }

    #[test]
    fn map_data_unsupported_version_is_rejected() {
        // 知らない版は拒否する
        let mut file = sample_file(vec![]);
        file.format_version = 2;
        assert_eq!(
            validate(&file),
            Err(MapFileError::UnsupportedFormatVersion { found: 2 })
        );
    }

    #[test]
    fn map_data_empty_map_id_is_rejected() {
        // map_id が空は拒否する
        let mut file = sample_file(vec![]);
        file.map_id.clear();
        assert_eq!(validate(&file), Err(MapFileError::EmptyMapId));
    }

    #[test]
    fn map_data_inverted_bounds_are_rejected() {
        // min が max 以上の範囲は拒否する
        let mut file = sample_file(vec![]);
        file.bounds.min_x = file.bounds.max_x;
        assert_eq!(validate(&file), Err(MapFileError::InvalidBounds));
    }

    #[test]
    fn map_data_empty_box_id_is_rejected() {
        // 空の id は、boxes 内の位置つきで拒否する
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("", 0, 0)]);
        assert_eq!(validate(&file), Err(MapFileError::EmptyBoxId { index: 1 }));
    }

    #[test]
    fn map_data_duplicate_box_id_is_rejected() {
        // 重複した id は拒否する
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("a", 500, 500)]);
        assert_eq!(
            validate(&file),
            Err(MapFileError::DuplicateBoxId {
                id: "a".to_string()
            })
        );
    }

    #[test]
    fn map_data_zero_size_is_rejected() {
        // 0 以下の寸法は拒否する
        let mut spec = sample_box("a", 0, 0);
        spec.size_y = 0;
        let file = sample_file(vec![spec]);
        assert_eq!(
            validate(&file),
            Err(MapFileError::InvalidBoxSize {
                id: "a".to_string()
            })
        );
    }

    #[test]
    fn map_data_box_outside_bounds_is_rejected() {
        // 底面が範囲の外へはみ出す箱は拒否する（ちょうど内側に接するのは許す）
        let touching = sample_file(vec![sample_box("edge", 900, 0)]);
        assert_eq!(validate(&touching), Ok(()));
        let outside = sample_file(vec![sample_box("out", 901, 0)]);
        assert_eq!(
            validate(&outside),
            Err(MapFileError::BoxOutsideBounds {
                id: "out".to_string()
            })
        );
    }

    #[test]
    fn map_data_half_centimeter_edge_is_checked_exactly() {
        // 幅が奇数の箱の端は半センチの位置になる。丸めずに内側判定する
        let mut spec = sample_box("odd", 899, 0);
        spec.size_x = 201; // 左右の端は 798.5 と 999.5 で、範囲内
        assert_eq!(validate(&sample_file(vec![spec.clone()])), Ok(()));
        spec.center_x = 900; // 左右の端は 799.5 と 1000.5 で、範囲外
        assert_eq!(
            validate(&sample_file(vec![spec])),
            Err(MapFileError::BoxOutsideBounds {
                id: "odd".to_string()
            })
        );
    }

    #[test]
    fn map_data_same_input_gives_same_result() {
        // 同じ入力は何度検証しても同じ結果になる
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("a", 0, 0)]);
        assert_eq!(validate(&file), validate(&file.clone()));
    }

    #[test]
    fn map_data_check_valid_file_has_no_errors() {
        // 正しいマップは検査の失敗が 1 つもない
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("b", 500, -500)]);
        assert!(map_check(&file).is_empty());
    }

    #[test]
    fn map_data_check_unsupported_version_is_reported() {
        // テスト専用の値: 版 2 は対応外として種類を分けて拾う
        let mut file = sample_file(vec![]);
        file.format_version = 2;
        assert_eq!(
            map_check(&file),
            vec![MapFileError::UnsupportedFormatVersion { found: 2 }]
        );
    }

    #[test]
    fn map_data_check_empty_map_id_is_reported() {
        // map_id が空は EmptyMapId として拾う
        let mut file = sample_file(vec![]);
        file.map_id = String::new();
        assert_eq!(map_check(&file), vec![MapFileError::EmptyMapId]);
    }

    #[test]
    fn map_data_check_invalid_bounds_is_reported() {
        // テスト専用の値: min_x が max_x と等しい範囲は InvalidBounds
        let mut file = sample_file(vec![]);
        file.bounds.min_x = file.bounds.max_x;
        assert_eq!(map_check(&file), vec![MapFileError::InvalidBounds]);
    }

    #[test]
    fn map_data_check_empty_box_id_is_reported() {
        // 箱の id が空は、位置（index）つきで EmptyBoxId として拾う
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("", 500, 500)]);
        assert_eq!(
            map_check(&file),
            vec![MapFileError::EmptyBoxId { index: 1 }]
        );
    }

    #[test]
    fn map_data_check_duplicate_box_id_is_reported() {
        // 箱の id の重複は DuplicateBoxId として拾う
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("a", 500, 500)]);
        assert_eq!(
            map_check(&file),
            vec![MapFileError::DuplicateBoxId {
                id: "a".to_string()
            }]
        );
    }

    #[test]
    fn map_data_check_invalid_box_size_is_reported() {
        // 寸法が 0 以下は InvalidBoxSize として拾う
        let mut spec = sample_box("s", 0, 0);
        spec.size_y = 0;
        assert_eq!(
            map_check(&sample_file(vec![spec])),
            vec![MapFileError::InvalidBoxSize {
                id: "s".to_string()
            }]
        );
    }

    #[test]
    fn map_data_check_box_outside_bounds_is_reported() {
        // 底面の一部が範囲の外なら BoxOutsideBounds として拾う（右端が 1000 cm を 1 cm 超える）
        let file = sample_file(vec![sample_box("o", 901, 0)]);
        assert_eq!(
            map_check(&file),
            vec![MapFileError::BoxOutsideBounds {
                id: "o".to_string()
            }]
        );
    }

    #[test]
    fn map_data_check_collects_kinds_in_order() {
        // 複数の種類の失敗は、見つかった順にすべて返す。箱は 1 つにつき最初の失敗だけ
        let mut file = sample_file(vec![
            sample_box("", 0, 0),
            sample_box("a", 0, 0),
            sample_box("a", 0, 0),
            sample_box("s", 0, 0),
            sample_box("o", 901, 0),
        ]);
        file.format_version = 2;
        file.map_id = String::new();
        file.boxes[3].size_x = -1;
        assert_eq!(
            map_check(&file),
            vec![
                MapFileError::UnsupportedFormatVersion { found: 2 },
                MapFileError::EmptyMapId,
                MapFileError::EmptyBoxId { index: 0 },
                MapFileError::DuplicateBoxId {
                    id: "a".to_string()
                },
                MapFileError::InvalidBoxSize {
                    id: "s".to_string()
                },
                MapFileError::BoxOutsideBounds {
                    id: "o".to_string()
                },
            ]
        );
    }

    #[test]
    fn map_data_check_first_error_matches_validate() {
        // 検査の先頭の失敗は、従来の validate が返す失敗と同じ
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("a", 0, 0)]);
        assert_eq!(
            map_check(&file).first().cloned().map_or(Ok(()), Err),
            validate(&file)
        );
    }

    #[test]
    fn map_data_hash_same_content_gives_same_value() {
        // 同じ内容は、別々に作っても同じ値になる
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("b", 500, -500)]);
        let again = sample_file(vec![sample_box("a", 0, 0), sample_box("b", 500, -500)]);
        let first = content_hash(&file).expect("直列化できるはず");
        assert_eq!(first, content_hash(&again).expect("直列化できるはず"));
        assert_eq!(
            first,
            content_hash(&file.clone()).expect("直列化できるはず")
        );
    }

    #[test]
    fn map_data_hash_changes_when_one_value_changes() {
        // テスト専用の値: 1 か所変えるたびに値が変わる（箱の順番を含む）
        let base = sample_file(vec![sample_box("a", 0, 0), sample_box("b", 500, -500)]);
        let base_hash = content_hash(&base).expect("直列化できるはず");

        let mut name = base.clone();
        name.name = "別の名前".to_string();
        let mut size = base.clone();
        size.boxes[0].size_y += 1;
        let mut center = base.clone();
        center.boxes[1].center_x += 1;
        let mut order = base.clone();
        order.boxes.swap(0, 1);
        let mut ground = base.clone();
        ground.ground_y = 1;

        for changed in [name, size, center, order, ground] {
            assert_ne!(content_hash(&changed).expect("直列化できるはず"), base_hash);
        }
    }

    #[test]
    fn map_data_hash_fixed_value_for_sample() {
        // テスト専用の値のマップの固定の値。別の OS でも同じ値になることを確かめる
        let file = sample_file(vec![sample_box("a", 0, 0), sample_box("b", 500, -500)]);
        assert_eq!(
            content_hash(&file).expect("直列化できるはず"),
            0x3f18_7e67_ac07_1a50
        );
    }
}
