//! map_bridge: Godot へ地形・建物・木・岩・拾得スポットを渡す BrMap の橋渡し（W3-3）。
//!
//! 役割: br_core の `Map` を生成し、表示に必要な配列を 1 回の呼び出しでまとめて返す。
//! 座標の単位はメートル、Y が上。建物・木・岩の位置は「足元の中心」（y は底の高さ）。

use godot::prelude::*;

use br_core::map::{self, Building, Map, MapKind, BUILDING_HEIGHT, GRID_N};
use br_core::world::{initial_loot_for, RING_CAR_HEIGHT, RING_CAR_RADIUS};

/*
{
  "責務": { "BrMap": "1 つのシードのマップを保持し、Godot の配列として渡す" },
  "フィールド": {
    "map": "生成済みのマップ。generate の前は None",
    "seed": "マップを生成したシード（拾得の配置に使う）"
  },
  "補足": ["RefCounted。GDScript からは ClassDB.instantiate(\"BrMap\") で作る"]
}
*/
#[derive(GodotClass)]
#[class(base=RefCounted, init)]
pub struct BrMap {
    /// 生成済みのマップ。generate の前は None。
    map: Option<Map>,
    /// マップを生成したシード。
    seed: u64,
}

#[godot_api]
impl BrMap {
    /*
    {
      "責務": { "generate": "シードと地形の種類からマップを生成して保持する" },
      "処理": ["種類の番号を map_kind_from_code で MapKind に直す", "map::generate_kind で生成する"],
      "引数": {
        "seed": "マップのシード（クライアントとサーバーで同じ値）",
        "kind": "地形の種類の番号（0 は島、1 は環状道路）"
      },
      "戻り値": [],
      "副作用": { "状態": "既存のマップを捨てて生成し直す。未知の番号なら生成せず None にする" },
      "エラー": "未知の番号は Godot のエラーとして記録する"
    }
    */
    /// シードと地形の種類からマップを生成する。
    #[func]
    fn generate(&mut self, seed: i64, kind: i64) {
        self.seed = seed as u64;
        match map_kind_from_code(kind) {
            Some(k) => self.map = Some(map::generate_kind(self.seed, k)),
            None => {
                self.map = None;
                godot_error!("未知の地形の種類です: {kind}");
            }
        }
    }

    /*
    {
      "責務": { "height_grid": "高さ格子を行優先（z が行、x が列）の配列で返す" },
      "戻り値": { "heights": "GRID_N × GRID_N 個の高さ（m）。マップが無ければ空" }
    }
    */
    /// 高さ格子を返す。
    #[func]
    fn height_grid(&self) -> PackedFloat32Array {
        match &self.map {
            Some(m) => m.heights.iter().copied().collect(),
            None => PackedFloat32Array::new(),
        }
    }

    /*
    {
      "責務": { "grid_width": "高さ格子の列数を返す" },
      "戻り値": { "width": "列数（マップが無ければ 0）" }
    }
    */
    /// 高さ格子の列数を返す。
    #[func]
    fn grid_width(&self) -> i64 {
        if self.map.is_some() {
            GRID_N as i64
        } else {
            0
        }
    }

    /*
    {
      "責務": { "grid_depth": "高さ格子の行数を返す" },
      "戻り値": { "depth": "行数（マップが無ければ 0）" }
    }
    */
    /// 高さ格子の行数を返す。
    #[func]
    fn grid_depth(&self) -> i64 {
        if self.map.is_some() {
            GRID_N as i64
        } else {
            0
        }
    }

    /*
    {
      "責務": { "buildings": "建物の一覧を position（底の中心）と size（幅・高さ・奥行き）の辞書で返す" },
      "戻り値": { "buildings": "建物の辞書の配列（マップが無ければ空）" }
    }
    */
    /// 建物の一覧を返す。
    #[func]
    fn buildings(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for b in self.map.iter().flat_map(|m| m.buildings.iter()) {
            let (pos, size) = building_box(b);
            let mut dict = VarDictionary::new();
            dict.set("position", Vector3::new(pos[0], pos[1], pos[2]));
            dict.set("size", Vector3::new(size[0], size[1], size[2]));
            out.push(&dict);
        }
        out
    }

    /*
    {
      "責務": { "trees": "木の一覧を position（根元の中心）と height（高さ）の辞書で返す" },
      "戻り値": { "trees": "木の辞書の配列（マップが無ければ空）" }
    }
    */
    /// 木の一覧を返す。
    #[func]
    fn trees(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for t in self.map.iter().flat_map(|m| m.trees.iter()) {
            let mut dict = VarDictionary::new();
            dict.set("position", Vector3::new(t.x, t.base, t.z));
            dict.set("height", f64::from(t.height));
            out.push(&dict);
        }
        out
    }

    /*
    {
      "責務": { "rocks": "岩の一覧を position（根元の中心）と radius（半径）の辞書で返す" },
      "戻り値": { "rocks": "岩の辞書の配列（マップが無ければ空）" }
    }
    */
    /// 岩の一覧を返す。
    #[func]
    fn rocks(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        for r in self.map.iter().flat_map(|m| m.rocks.iter()) {
            let mut dict = VarDictionary::new();
            dict.set("position", Vector3::new(r.x, r.base, r.z));
            dict.set("radius", f64::from(r.radius));
            out.push(&dict);
        }
        out
    }

    /*
    {
      "責務": { "loot_spots": "試合開始時に配置される拾得物を item_id と position の辞書で返す" },
      "処理": ["シードとマップから initial_loot_for で配置を得る（World::new と同じ結果）", "各拾得物の固定アイテムIDと位置を辞書にする"],
      "戻り値": { "loot_spots": "拾得物の辞書の配列（マップが無ければ空）" },
      "補足": ["残っている拾得物は BrWorld.loot_spots で取り出す（こちらは配置時点の一覧）"]
    }
    */
    /// 試合開始時に配置される拾得物の一覧を返す。
    #[func]
    fn loot_spots(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        if let Some(m) = self.map.as_ref() {
            for item in initial_loot_for(self.seed, m) {
                let mut dict = VarDictionary::new();
                dict.set("item_id", item.kind.id());
                dict.set(
                    "position",
                    Vector3::new(item.position[0], item.position[1], item.position[2]),
                );
                out.push(&dict);
            }
        }
        out
    }

    /*
    {
      "責務": { "ring_layout": "環状道路の道路の帯・車・武器の置き場所を辞書で返す（島では空）" },
      "処理": [
        "環状道路の配置が無ければ空の辞書を返す",
        "車は (x, 地面の高さ, z) の並びにし、円柱の半径と高さを br_core の既定値で付ける",
        "武器の置き場所は (x, 地面の高さ, z) の並びにする"
      ],
      "戻り値": {
        "ring": "radius（中心線の半径 m）、road_width（道路の幅 m）、car_radius・car_height（車の円柱 m）、cars（PackedVector3Array）、weapon_spots（PackedVector3Array）"
      },
      "副作用": {},
      "補足": ["地面の高さは Map::height_at で取る（World の車の障害物と同じ値）"]
    }
    */
    /// 環状道路の配置を表示用の辞書で返す。
    #[func]
    fn ring_layout(&self) -> VarDictionary {
        let mut dict = VarDictionary::new();
        let Some(map) = self.map.as_ref() else {
            return dict;
        };
        let Some(ring) = map.ring.as_ref() else {
            return dict;
        };
        let cars: PackedVector3Array = ring
            .cars
            .iter()
            .map(|&(x, z)| Vector3::new(x, map.height_at(x, z), z))
            .collect();
        let weapon_spots: PackedVector3Array = ring
            .weapon_spots
            .iter()
            .map(|&(x, z)| Vector3::new(x, map.height_at(x, z), z))
            .collect();
        dict.set("radius", ring.radius);
        dict.set("road_width", ring.road_width);
        dict.set("car_radius", RING_CAR_RADIUS);
        dict.set("car_height", RING_CAR_HEIGHT);
        dict.set("cars", &cars);
        dict.set("weapon_spots", &weapon_spots);
        dict
    }
}

/*
{
  "責務": { "map_kind_from_code": "Godot から渡す地形の種類の番号を MapKind に直す" },
  "処理": ["0 は Island、1 は Ring にする", "それ以外は None にする"],
  "引数": { "code": "地形の種類の番号（0 は島、1 は環状道路）" },
  "戻り値": { "kind": "地形の種類。未知の番号なら None" },
  "補足": ["番号は GDScript の定数（scripts/main.gd の MAP_KIND_ISLAND・MAP_KIND_RING）と揃える"]
}
*/
/// Godot の地形の種類の番号を MapKind に直す。
pub fn map_kind_from_code(code: i64) -> Option<MapKind> {
    match code {
        0 => Some(MapKind::Island),
        1 => Some(MapKind::Ring),
        _ => None,
    }
}

/*
{
  "責務": { "map_kind_to_code": "MapKind を Godot へ渡す地形の種類の番号に直す（map_kind_from_code の逆変換）" },
  "処理": ["Island は 0、Ring は 1 にする"],
  "引数": { "kind": "地形の種類" },
  "戻り値": { "code": "地形の種類の番号（0 は島、1 は環状道路）" }
}
*/
/// MapKind を Godot の地形の種類の番号に直す。
pub fn map_kind_to_code(kind: MapKind) -> i64 {
    match kind {
        MapKind::Island => 0,
        MapKind::Ring => 1,
    }
}

/*
{
  "責務": { "building_box": "建物の底の中心と大きさ（幅・高さ・奥行き）を返す" },
  "処理": [
    "位置は (cx, base, cz) とする（底の中心）",
    "大きさは幅 2×hx、高さ BUILDING_HEIGHT、奥行き 2×hz とする"
  ],
  "引数": { "b": "建物" },
  "戻り値": { "position": "底の中心 [x, y, z]（m）", "size": "大きさ [幅, 高さ, 奥行き]（m）" }
}
*/
pub fn building_box(b: &Building) -> ([f32; 3], [f32; 3]) {
    (
        [b.cx, b.base, b.cz],
        [2.0 * b.hx, BUILDING_HEIGHT, 2.0 * b.hz],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /*
    {
      "責務": { "building_box の検査": "大きさが建物の半径の 2 倍になり、位置が底の中心になる" },
      "処理": ["既知の建物 1 棟を作り、位置と大きさを確かめる"]
    }
    */
    /// 建物の箱の位置と大きさが正しい。
    #[test]
    fn building_box_uses_center_and_full_size() {
        let b = Building {
            tier: map::BuildingTier::Small,
            cx: 10.0,
            cz: -20.0,
            hx: 4.0,
            hz: 3.0,
            base: 1.5,
            door_side: 0,
        };
        let (pos, size) = building_box(&b);
        assert_eq!(pos, [10.0, 1.5, -20.0]);
        assert_eq!(size, [8.0, BUILDING_HEIGHT, 6.0]);
    }

    /*
    {
      "責務": { "generate の格子の大きさ": "同じシードの高さ格子は GRID_N の二乗の長さになる" },
      "処理": ["シード 1 でマップを作り、格子の長さを確かめる", "同じシードでもう一度作り、高さが同じことを確かめる"]
    }
    */
    /// 格子の長さと同じシードでの一致を確かめる。
    #[test]
    fn height_grid_has_full_size_and_is_deterministic() {
        let a = map::generate(1);
        let b = map::generate(1);
        assert_eq!(a.heights.len(), GRID_N * GRID_N);
        assert_eq!(a.heights, b.heights);
    }

    /*
    {
      "責務": { "LootSpot の型確認": "拾得スポットは座標を持つ（テストで型の参照のみ）" },
      "処理": ["LootSpot を作り、座標が保たれることを確かめる"]
    }
    */
    /// 拾得スポットの座標がそのまま保たれる。
    #[test]
    fn loot_spot_keeps_coordinates() {
        let s = map::LootSpot {
            x: 1.0,
            y: 2.0,
            z: 3.0,
            kind: map::LootSpotKind::Outdoor,
        };
        assert_eq!([s.x, s.y, s.z], [1.0, 2.0, 3.0]);
    }

    /*
    {
      "責務": { "map_kind_from_code の検査": "番号 0 と 1 が島と環状道路に対応し、未知の番号は None になる" },
      "処理": ["0 と 1 を変換して Island と Ring を確かめる", "2 と負の番号が None になることを確かめる"]
    }
    */
    /// 地形の種類の番号が正しく変換される。
    #[test]
    fn map_kind_codes_convert_and_reject_unknown() {
        assert_eq!(map_kind_from_code(0), Some(MapKind::Island));
        assert_eq!(map_kind_from_code(1), Some(MapKind::Ring));
        assert_eq!(map_kind_from_code(2), None);
        assert_eq!(map_kind_from_code(-1), None);
    }

    /*
    {
      "責務": { "Tree・Rock の型確認": "木と岩の根元と寸法を型のまま参照できる" },
      "処理": ["木と岩を作り、フィールドの値を確かめる"]
    }
    */
    /// 木と岩のフィールドが参照できる。
    #[test]
    fn tree_and_rock_fields_are_readable() {
        let t = map::Tree {
            x: 0.0,
            z: 1.0,
            base: 0.0,
            radius: 0.4,
            height: 9.0,
        };
        let r = map::Rock {
            x: 2.0,
            z: 3.0,
            base: 0.5,
            radius: 1.2,
            height: 2.0,
        };
        assert_eq!(t.height, 9.0);
        assert_eq!((r.x, r.z, r.base, r.radius), (2.0, 3.0, 0.5, 1.2));
    }
}
