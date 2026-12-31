//! AI Position の静的特徴（段階1）。マップ生成時に一度だけ、候補点と方向別の遮蔽情報を計算する。
//! 純粋関数のみを置く。乱数・時刻・内部状態を使わず、同じマップと同じ引数から同じ結果を返す。
//! 数値（候補の密度・方向の数・距離・高低差の基準）は未決のため、すべて呼び出し側が引数で渡す。

use crate::collision::is_sea;
use crate::map::{Aabb, Map, ISLAND_HALF, WALL_THICKNESS};

/*
{
  "責務": { "CandidateKind": "候補点の出どころ（建物の中・入口・岩の周り・屋外の格子）" },
  "補足": ["出どころは分類のみに使い、採点には使わない"]
}
*/
/// 候補点の出どころ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateKind {
    /// 建物の中心。
    Indoor,
    /// 建物の入口の中央。
    Door,
    /// 岩の周り。
    RockSide,
    /// 屋外の粗い格子。
    Grid,
}

/*
{
  "責務": { "StaticFeatures": "候補点 1 つの静的特徴（すべて 0〜1 に正規化した値）" },
  "フィールド": {
    "cover": "遮蔽度。近距離（near_range 以内）で遮られる方向の割合",
    "exposure": "被射線方向数の割合。中距離（mid_range）まで遮られない方向の割合",
    "sight_range": "射線を通せる範囲。各方向の見通し距離（mid_range で頭打ち）の平均",
    "relief": "高低差。周囲（mid_range の円周）の平均地面との差の絶対値を relief_scale で割った値",
    "escape": "退路数。建物内は入口の数（1 か所なので 1）、屋外は exposure と同じ値（初版の案）"
  }
}
*/
/// 候補点 1 つの静的特徴。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaticFeatures {
    pub cover: f32,
    pub exposure: f32,
    pub sight_range: f32,
    pub relief: f32,
    pub escape: f32,
}

/*
{
  "責務": { "PositionParams": "静的特徴と候補の計算に必要な数値（呼び出し側が決めて渡す）" },
  "フィールド": {
    "grid_step": "屋外の格子の間隔（m）。0 より大きいこと",
    "rock_margin": "岩の周りの候補を岩の半径から離す距離（m）。0 以上",
    "dir_count": "方向の数（8 か 16 かは未決）。1 以上",
    "near_range": "近距離（m）。遮蔽度の判定に使う。mid_range 以下",
    "mid_range": "中距離（m）。被射線と見通しの判定に使う",
    "relief_scale": "高低差を 0〜1 にするときの基準（m）。0 より大きいこと"
  },
  "補足": ["値は仕様が未決のため、本番の既定値をここに置かない", "テストの値はテスト専用と明記する"]
}
*/
/// 静的特徴の計算に使う数値。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionParams {
    pub grid_step: f32,
    pub rock_margin: f32,
    pub dir_count: usize,
    pub near_range: f32,
    pub mid_range: f32,
    pub relief_scale: f32,
}

impl PositionParams {
    /*
    {
      "責務": { "is_valid": "数値が計算できる範囲にあるかを確かめる" },
      "処理": ["有限な値か確かめる", "格子の間隔・方向の数・基準の正の値を確かめる", "距離の大小関係を確かめる"],
      "戻り値": { "is_valid": "すべて満たせば true" }
    }
    */
    /// 数値が計算できる範囲にあれば true を返す。
    pub fn is_valid(&self) -> bool {
        // 有限な値かどうか（NaN と無限大を弾く）
        let finite = [
            self.grid_step,
            self.rock_margin,
            self.near_range,
            self.mid_range,
            self.relief_scale,
        ]
        .iter()
        .all(|v| v.is_finite());
        // 正・非負・大小関係の条件
        finite
            && self.grid_step > 0.0
            && self.rock_margin >= 0.0
            && self.dir_count >= 1
            && self.near_range > 0.0
            && self.mid_range >= self.near_range
            && self.relief_scale > 0.0
    }
}

/*
{
  "責務": { "Candidate": "候補点 1 つと、その静的特徴" },
  "フィールド": {
    "id": "候補 ID（生成順の連番。同点の選択で小さい ID を使う）",
    "x": "x 座標", "z": "z 座標",
    "kind": "出どころ",
    "features": "静的特徴"
  }
}
*/
/// 候補点 1 つ。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    pub id: u32,
    pub x: f32,
    pub z: f32,
    pub kind: CandidateKind,
    pub features: StaticFeatures,
}

/*
{
  "責務": { "Obstacles": "視線を遮る障害物（建物の壁の箱と、木・岩の円柱）の一覧" },
  "フィールド": {
    "boxes": "壁の箱（厚みが 0 の箱は含めない）",
    "circles": "円柱の (x, z, 半径) の列"
  },
  "補足": ["高さは見ない。地形の高さも使わない（目の高さは未決）"]
}
*/
/// 2 次元（水平面）で見た障害物の一覧。
struct Obstacles {
    boxes: Vec<Aabb>,
    circles: Vec<(f32, f32, f32)>,
}

impl Obstacles {
    /*
    {
      "責務": { "from_map": "マップの建物・木・岩から障害物の一覧を作る" },
      "処理": ["建物の壁の箱を集め、厚みが 0 の placeholder を除く", "木と岩の円柱を集める"],
      "引数": { "map": "対象のマップ" },
      "戻り値": { "obstacles": "障害物の一覧" }
    }
    */
    /// マップから障害物の一覧を作る。
    fn from_map(map: &Map) -> Obstacles {
        let mut boxes = Vec::new();
        // 建物の壁（入口の辺の空きは placeholder の箱になるので除く）
        for b in &map.buildings {
            for w in b.walls() {
                if w.max_x > w.min_x && w.max_z > w.min_z {
                    boxes.push(w);
                }
            }
        }
        let mut circles = Vec::with_capacity(map.trees.len() + map.rocks.len());
        for t in &map.trees {
            circles.push((t.x, t.z, t.radius));
        }
        for r in &map.rocks {
            circles.push((r.x, r.z, r.radius));
        }
        Obstacles { boxes, circles }
    }

    /*
    {
      "責務": { "contains": "点が障害物の中にあるかを調べる" },
      "引数": { "x": "x 座標", "z": "z 座標" },
      "戻り値": { "contains": "いずれかの箱か円柱の中なら true" }
    }
    */
    /// 点 (x, z) が障害物の中にあれば true を返す。
    fn contains(&self, x: f32, z: f32) -> bool {
        // 箱の内側の判定
        let in_box = self
            .boxes
            .iter()
            .any(|b| x >= b.min_x && x <= b.max_x && z >= b.min_z && z <= b.max_z);
        // 円柱の内側の判定
        let in_circle = self.circles.iter().any(|&(cx, cz, r)| {
            let (dx, dz) = (x - cx, z - cz);
            dx * dx + dz * dz <= r * r
        });
        in_box || in_circle
    }

    /*
    {
      "責務": { "first_hit": "点から単位方向へ進んだとき、最初に障害物に当たる距離を返す" },
      "処理": ["各箱との交差を軸ごとの区間で調べる", "各円柱との交差を二次方程式で調べる", "最も近い距離を返す"],
      "引数": {
        "x": "始点の x", "z": "始点の z",
        "dx": "方向の x 成分（単位ベクトル）", "dz": "方向の z 成分（単位ベクトル）",
        "max": "調べる最大距離"
      },
      "戻り値": { "distance": "最初の障害物までの距離。当たらなければ無限大" }
    }
    */
    /// 最初に障害物に当たる距離を返す。当たらなければ無限大を返す。
    fn first_hit(&self, x: f32, z: f32, dx: f32, dz: f32) -> f32 {
        let mut best = f32::INFINITY;
        for b in &self.boxes {
            if let Some(t) = ray_box(b, x, z, dx, dz) {
                best = best.min(t);
            }
        }
        for &(cx, cz, r) in &self.circles {
            if let Some(t) = ray_circle(cx, cz, r, x, z, dx, dz) {
                best = best.min(t);
            }
        }
        best
    }
}

/*
{
  "責務": { "ray_box": "始点から単位方向への光線と軸平行の箱の交差距離を求める" },
  "処理": ["x と z の各軸で入る距離と出る距離の区間を求める", "区間が空なら当たらない", "始点が箱の中なら 0 を返す"],
  "引数": { "b": "箱", "x": "始点の x", "z": "始点の z", "dx": "方向の x 成分", "dz": "方向の z 成分" },
  "戻り値": { "t": "交差する最初の距離（0 以上）。当たらなければ None" }
}
*/
/// 光線と箱の交差距離を返す（当たらなければ None）。
fn ray_box(b: &Aabb, x: f32, z: f32, dx: f32, dz: f32) -> Option<f32> {
    // 区間の初期値（始点から無限遠まで）
    let mut t0 = 0.0_f32;
    let mut t1 = f32::INFINITY;
    // x 軸の区間
    if dx.abs() < 1e-9 {
        if x < b.min_x || x > b.max_x {
            return None;
        }
    } else {
        let a = (b.min_x - x) / dx;
        let c = (b.max_x - x) / dx;
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
    }
    // z 軸の区間
    if dz.abs() < 1e-9 {
        if z < b.min_z || z > b.max_z {
            return None;
        }
    } else {
        let a = (b.min_z - z) / dz;
        let c = (b.max_z - z) / dz;
        t0 = t0.max(a.min(c));
        t1 = t1.min(a.max(c));
    }
    // 区間が空なら当たらない
    if t0 <= t1 {
        Some(t0)
    } else {
        None
    }
}

/*
{
  "責務": { "ray_circle": "始点から単位方向への光線と円柱（水平の円）の交差距離を求める" },
  "処理": ["始点が円の中なら 0 を返す", "二次方程式の判別式が負なら当たらない", "手前の交点が前方なら、その距離を返す"],
  "引数": {
    "cx": "円の中心 x", "cz": "円の中心 z", "r": "半径",
    "x": "始点の x", "z": "始点の z", "dx": "方向の x 成分", "dz": "方向の z 成分"
  },
  "戻り値": { "t": "交差する最初の距離（0 以上）。当たらなければ None" }
}
*/
/// 光線と円の交差距離を返す（当たらなければ None）。
fn ray_circle(cx: f32, cz: f32, r: f32, x: f32, z: f32, dx: f32, dz: f32) -> Option<f32> {
    // 始点から円の中心へのベクトル
    let (fx, fz) = (x - cx, z - cz);
    // 二次方程式の係数（方向は単位ベクトルなので a = 1）
    let b = fx * dx + fz * dz;
    let c = fx * fx + fz * fz - r * r;
    // 始点が円の中にあれば 0
    if c <= 0.0 {
        return Some(0.0);
    }
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    // 手前の交点（前方の場合のみ）
    let t = -b - disc.sqrt();
    if t >= 0.0 {
        Some(t)
    } else {
        None
    }
}

/*
{
  "責務": { "direction": "方向の番号から水平の単位ベクトルを求める" },
  "処理": ["番号を 2π の等分の角度に直す", "cos と sin で単位ベクトルにする"],
  "引数": { "i": "方向の番号（0 以上 n 未満）", "n": "方向の数" },
  "戻り値": { "dir": "(dx, dz) の単位ベクトル" }
}
*/
/// 方向の番号から (dx, dz) の単位ベクトルを返す。
fn direction(i: usize, n: usize) -> (f32, f32) {
    // 角度（ラジアン）。+z が 0 で、x 方向が正になるよう (cos, sin) を使う
    let a = std::f32::consts::TAU * (i as f32) / (n as f32);
    (libm::cosf(a), libm::sinf(a))
}

/*
{
  "責務": { "features_at": "障害物一覧を使い、1 点の静的特徴を計算する" },
  "処理": [
    "方向ごとに最初の障害物までの距離を求める",
    "近距離で遮られる方向を数える（遮蔽度）",
    "中距離まで遮られない方向を数える（被射線方向数）",
    "見通し距離を mid_range で頭打ちにして平均する（射線を通せる範囲）",
    "mid_range の円周の平均地面との差を relief_scale で割る（高低差）",
    "建物の中なら入口の数、屋外なら被射線の割合を退路とする"
  ],
  "引数": {
    "map": "対象のマップ", "obs": "障害物の一覧", "x": "点の x", "z": "点の z",
    "p": "数値（is_valid を満たすこと）"
  },
  "戻り値": { "features": "静的特徴" }
}
*/
/// 1 点の静的特徴を計算する。
fn features_at(map: &Map, obs: &Obstacles, x: f32, z: f32, p: &PositionParams) -> StaticFeatures {
    let n = p.dir_count;
    let nf = n as f32;
    let mut cover_n = 0_usize;
    let mut exposed_n = 0_usize;
    let mut sight_sum = 0.0_f32;
    let mut ring_sum = 0.0_f32;
    for i in 0..n {
        let (dx, dz) = direction(i, n);
        let d = obs.first_hit(x, z, dx, dz);
        // 近距離で遮られる方向
        if d <= p.near_range {
            cover_n += 1;
        }
        // 中距離まで遮られない方向
        if d > p.mid_range {
            exposed_n += 1;
        }
        // 見通し距離を mid_range で頭打ち
        sight_sum += d.min(p.mid_range) / p.mid_range;
        // mid_range の円周の地面の高さ
        ring_sum += map.height_at(x + dx * p.mid_range, z + dz * p.mid_range);
    }
    // 高低差（点の地面と円周の平均との差）
    let ring_mean = ring_sum / nf;
    let relief = (map.height_at(x, z) - ring_mean).abs() / p.relief_scale;
    // 建物の中かどうか（入口の数の判定に使う）
    let indoor = map
        .buildings
        .iter()
        .any(|b| (x - b.cx).abs() <= b.hx && (z - b.cz).abs() <= b.hz);
    let exposure = exposed_n as f32 / nf;
    StaticFeatures {
        cover: cover_n as f32 / nf,
        exposure,
        sight_range: sight_sum / nf,
        relief: relief.clamp(0.0, 1.0),
        // 建物内は入口が 1 か所なので 1。屋外は初版として被射線の割合を使う
        escape: if indoor { 1.0 } else { exposure },
    }
}

/*
{
  "責務": { "static_features": "1 点の静的特徴を求める（単独で使う場合の入口）" },
  "処理": ["数値が有効か確かめる", "マップから障害物の一覧を作る", "1 点の静的特徴を計算する"],
  "引数": { "map": "対象のマップ", "x": "点の x", "z": "点の z", "p": "数値" },
  "戻り値": { "features": "静的特徴。数値が不正なら None" },
  "エラー": { "None": "p.is_valid() が false のとき" },
  "補足": ["障害物の一覧を毎回作るため、多数の点は build_candidates を使う"]
}
*/
/// 1 点の静的特徴を求める。数値が不正なら None を返す。
pub fn static_features(map: &Map, x: f32, z: f32, p: &PositionParams) -> Option<StaticFeatures> {
    if !p.is_valid() {
        return None;
    }
    let obs = Obstacles::from_map(map);
    Some(features_at(map, &obs, x, z, p))
}

/*
{
  "責務": { "build_candidates": "マップから候補点を作り、それぞれの静的特徴を一度だけ計算する" },
  "処理": [
    "数値が不正なら空を返す",
    "障害物の一覧を一度だけ作る",
    "建物の中心と入口の中央を候補にする",
    "岩の周りを方向の数だけ候補にする",
    "島の内側を grid_step の格子で候補にする",
    "海・島の外・障害物の中の点を除く",
    "残った点に生成順の ID を振り、静的特徴を計算する"
  ],
  "引数": { "map": "対象のマップ", "p": "数値" },
  "戻り値": { "candidates": "候補点の列（ID の昇順）。数値が不正なら空" },
  "補足": [
    "乱数を使わず、同じマップと同じ数値から同じ列を返す",
    "判断時は、この列から近い候補だけを使う（採点は段階2）"
  ]
}
*/
/// マップから候補点と静的特徴の列を作る。
pub fn build_candidates(map: &Map, p: &PositionParams) -> Vec<Candidate> {
    if !p.is_valid() {
        return Vec::new();
    }
    let obs = Obstacles::from_map(map);
    // 置く点と出どころの一覧（生成順のまま使う）
    let mut raw: Vec<(f32, f32, CandidateKind)> = Vec::new();
    // 建物の中心と入口の中央
    for b in &map.buildings {
        raw.push((b.cx, b.cz, CandidateKind::Indoor));
        // 入口の中央（壁の厚みの中心線上。壁の空きの位置）
        let half_t = WALL_THICKNESS * 0.5;
        let door = match b.door_side {
            0 => (b.cx, b.cz - b.hz + half_t),
            1 => (b.cx, b.cz + b.hz - half_t),
            2 => (b.cx - b.hx + half_t, b.cz),
            _ => (b.cx + b.hx - half_t, b.cz),
        };
        raw.push((door.0, door.1, CandidateKind::Door));
    }
    // 岩の周り（岩の半径に余白を足した距離に方向の数だけ）
    for r in &map.rocks {
        let d = r.radius + p.rock_margin;
        for i in 0..p.dir_count {
            let (dx, dz) = direction(i, p.dir_count);
            raw.push((r.x + dx * d, r.z + dz * d, CandidateKind::RockSide));
        }
    }
    // 屋外の格子（島の範囲を grid_step で区切る）
    let steps = libm::floorf(2.0 * ISLAND_HALF / p.grid_step) as usize;
    for ix in 0..=steps {
        let x = -ISLAND_HALF + ix as f32 * p.grid_step;
        for iz in 0..=steps {
            let z = -ISLAND_HALF + iz as f32 * p.grid_step;
            raw.push((x, z, CandidateKind::Grid));
        }
    }
    // 有効な点だけを残し、生成順に ID を振る
    let mut out = Vec::new();
    for (x, z, kind) in raw {
        // 島の外・海・障害物の中は候補にしない
        if x.abs() > ISLAND_HALF || z.abs() > ISLAND_HALF {
            continue;
        }
        if is_sea(map, x, z) || obs.contains(x, z) {
            continue;
        }
        let features = features_at(map, &obs, x, z, p);
        out.push(Candidate {
            id: out.len() as u32,
            x,
            z,
            kind,
            features,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{generate, Building, BuildingTier, MapKind, Rock, GRID_N};

    /*
    {
      "責務": { "test_params": "テスト専用の数値を返す（本番の値ではない）" },
      "戻り値": { "p": "テスト専用の数値" }
    }
    */
    /// テスト専用の数値。
    fn test_params() -> PositionParams {
        PositionParams {
            grid_step: 40.0,
            rock_margin: 1.0,
            dir_count: 8,
            near_range: 2.0,
            mid_range: 8.0,
            relief_scale: 2.0,
        }
    }

    /*
    {
      "責務": { "flat_map": "障害物も高低差もない平らな合成マップを作る（テスト専用）" },
      "引数": { "buildings": "建物の列", "trees": "木の列", "rocks": "岩の列" },
      "戻り値": { "map": "合成マップ" }
    }
    */
    /// 平らな合成マップを作る（テスト専用）。
    fn flat_map(buildings: Vec<Building>, trees: Vec<crate::map::Tree>, rocks: Vec<Rock>) -> Map {
        Map {
            seed: 0,
            kind: MapKind::Island,
            heights: vec![0.0; GRID_N * GRID_N],
            buildings,
            trees,
            rocks,
            loot_spots: Vec::new(),
            ring: None,
        }
    }

    /// 浮動小数の比較（テスト専用の許容差）。
    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /*
    {
      "責務": { "position_same_map_same_candidates": "同じシードのマップから作った候補と静的特徴が同じ列・同じ値になることを確かめる" },
      "処理": ["同じマップ・同じ数値で2回計算し、比較する"]
    }
    */
    #[test]
    fn position_same_map_same_candidates() {
        // 同じシードのマップから作った候補と静的特徴は、同じ列になる
        let p = test_params();
        let a = build_candidates(&generate(7), &p);
        let b = build_candidates(&generate(7), &p);
        assert!(!a.is_empty());
        assert_eq!(a, b);
        // 同じ点の静的特徴も同じ値になる
        let m = generate(7);
        assert_eq!(
            static_features(&m, 1.0, 2.0, &p),
            static_features(&m, 1.0, 2.0, &p)
        );
    }

    /*
    {
      "責務": { "position_candidates_are_valid_and_in_range": "候補の ID・位置・静的特徴の範囲を確かめる" },
      "処理": ["ID の連番、海・島の外・障害物の中でないこと、0〜1 の範囲を確かめる"]
    }
    */
    #[test]
    fn position_candidates_are_valid_and_in_range() {
        // ID は生成順の連番。海・島の外・障害物の中は含まない。値は 0〜1 に収まる
        let m = generate(11);
        let cs = build_candidates(&m, &test_params());
        for (i, c) in cs.iter().enumerate() {
            assert_eq!(c.id as usize, i);
            assert!(!crate::collision::is_sea(&m, c.x, c.z));
            assert!(c.x.abs() <= ISLAND_HALF && c.z.abs() <= ISLAND_HALF);
            let f = c.features;
            for v in [f.cover, f.exposure, f.sight_range, f.relief, f.escape] {
                assert!((0.0..=1.0).contains(&v), "範囲外: {v}");
            }
        }
    }

    /*
    {
      "責務": { "position_open_field_features": "障害物も高低差もない屋外の静的特徴を確かめる" },
      "処理": ["平らな合成マップで 1 点を計算し、期待値（遮蔽なし・全方向通る・高低差 0）と比べる"]
    }
    */
    #[test]
    fn position_open_field_features() {
        // 障害物も高低差もない屋外では、遮蔽がなく全方向が通り、高低差は 0
        let m = flat_map(Vec::new(), Vec::new(), Vec::new());
        let f = static_features(&m, 0.0, 0.0, &test_params()).expect("有効な数値");
        assert!(close(f.cover, 0.0));
        assert!(close(f.exposure, 1.0));
        assert!(close(f.sight_range, 1.0));
        assert!(close(f.relief, 0.0));
        assert!(close(f.escape, 1.0));
    }

    /*
    {
      "責務": { "position_rock_within_near_range": "岩 1 個による遮蔽と被射線の計算を確かめる" },
      "処理": ["中心から 1.0 m の岩で +x 方向だけ近距離で遮られることを、期待値と比べる"]
    }
    */
    #[test]
    fn position_rock_within_near_range() {
        // 中心から 1.0 m の位置に半径 0.4 の岩がある（テスト専用の配置）。
        // 8 方向のうち +x 方向だけが近距離で遮られ（距離 0.6）、他は通る
        let rock = Rock {
            x: 1.0,
            z: 0.0,
            base: 0.0,
            radius: 0.4,
            height: 3.0,
        };
        let m = flat_map(Vec::new(), Vec::new(), vec![rock]);
        let f = static_features(&m, 0.0, 0.0, &test_params()).expect("有効な数値");
        assert!(close(f.cover, 1.0 / 8.0));
        assert!(close(f.exposure, 7.0 / 8.0));
        // +x 方向は 0.6 / 8、他は 1。平均は (0.075 + 7) / 8
        assert!(close(f.sight_range, (0.6 / 8.0 + 7.0) / 8.0));
    }

    /*
    {
      "責務": { "position_building_door_opens_one_direction": "建物の入口の方向だけが見通せることと、候補の出どころを確かめる" },
      "処理": ["入口が +x 側の建物で、被射線の割合と退路、候補の種類と位置を比べる"]
    }
    */
    #[test]
    fn position_building_door_opens_one_direction() {
        // 半サイズ 5 m の建物で、入口は +x 側（テスト専用の配置）。
        // 中心から +x 方向だけが入口の隙間を通り抜けて見通せる
        let b = Building {
            tier: BuildingTier::Small,
            cx: 0.0,
            cz: 0.0,
            hx: 5.0,
            hz: 5.0,
            base: 0.0,
            door_side: 3,
        };
        let m = flat_map(vec![b], Vec::new(), Vec::new());
        let p = test_params();
        let f = static_features(&m, 0.0, 0.0, &p).expect("有効な数値");
        assert!(close(f.exposure, 1.0 / 8.0));
        assert!(close(f.cover, 0.0));
        // 建物の中なので退路は入口の 1 か所
        assert!(close(f.escape, 1.0));
        // 候補には建物の中心と入口の中央が出どころ付きで含まれる
        let cs = build_candidates(&m, &p);
        assert!(cs
            .iter()
            .any(|c| c.kind == CandidateKind::Indoor && c.x == 0.0 && c.z == 0.0));
        assert!(cs
            .iter()
            .any(|c| c.kind == CandidateKind::Door && close(c.x, 4.75) && close(c.z, 0.0)));
    }

    /*
    {
      "責務": { "position_relief_from_raised_ground": "周囲より高い地面の高低差が数値どおりになることを確かめる" },
      "処理": ["原点の格子点だけを高くした合成マップで高低差を比べる"]
    }
    */
    #[test]
    fn position_relief_from_raised_ground() {
        // 原点の格子点だけを高さ 1.0 にする（テスト専用）。
        // 円周（8 m）は高さ 0 なので、高低差は 1.0 / relief_scale(2.0) = 0.5
        let mut m = flat_map(Vec::new(), Vec::new(), Vec::new());
        let center = GRID_N / 2 * GRID_N + GRID_N / 2;
        m.heights[center] = 1.0;
        let f = static_features(&m, 0.0, 0.0, &test_params()).expect("有効な数値");
        assert!(close(f.relief, 0.5));
    }

    /*
    {
      "責務": { "position_invalid_params_are_rejected": "不正な数値では候補が空、1 点の計算が None になることを確かめる" },
      "処理": ["格子の間隔が 0、近距離が中距離より大きい場合を試す"]
    }
    */
    #[test]
    fn position_invalid_params_are_rejected() {
        // 数値が不正なら、候補は空で、1 点の計算は None を返す（テスト専用の不正値）
        let m = flat_map(Vec::new(), Vec::new(), Vec::new());
        let bad = PositionParams {
            grid_step: 0.0,
            ..test_params()
        };
        assert!(build_candidates(&m, &bad).is_empty());
        assert!(static_features(&m, 0.0, 0.0, &bad).is_none());
        let bad_range = PositionParams {
            near_range: 9.0,
            ..test_params()
        };
        assert!(static_features(&m, 0.0, 0.0, &bad_range).is_none());
    }
}
