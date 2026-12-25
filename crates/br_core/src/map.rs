//! マップ生成。シードから高さマップ・建物・木・岩・拾得スポットを決定的に作る。

use crate::collision;
use crate::ring_map::{self, RingLayout};
use crate::rng::DetRng;

/// 島の一辺の長さ（m）。
pub const ISLAND_SIZE: f32 = 800.0;
/// 島の半分の長さ（m）。島の中心が原点。
pub const ISLAND_HALF: f32 = 400.0;
/// 高さ格子の間隔（m）。
pub const CELL: f32 = 2.0;
/// 高さ格子の一辺の点数。
pub const GRID_N: usize = 401;
/// 海面の高さ（m）。これより低い地点は海。
pub const SEA_LEVEL: f32 = 0.0;
/// 地形の最大の高さ（m）。
pub const MAX_HEIGHT: f32 = 30.0;
/// 傾斜の上限（高さ/水平距離）。約 35 度（tan35°≒0.70）に余裕を持たせた値。
pub const MAX_SLOPE: f32 = 0.48;
/// 建物の壁の高さ（m）。
pub const BUILDING_HEIGHT: f32 = 3.2;
/// 建物の壁の厚み（m）。
pub const WALL_THICKNESS: f32 = 0.5;
/// 建物の入口の幅（m）。
pub const DOOR_WIDTH: f32 = 2.4;
/// 木の幹の半径（m）。
pub const TREE_RADIUS: f32 = 0.4;
/// 木の高さ（m）。
pub const TREE_HEIGHT: f32 = 9.0;
/// 木の本数。
pub const TREE_COUNT: usize = 300;
/// 岩の個数。
pub const ROCK_COUNT: usize = 80;
/// 屋外の拾得スポット数。
pub const OUTDOOR_LOOT_COUNT: usize = 40;

/*
{
  "責務": { "BuildingTier": "建物の階級（小・中・大）" },
  "補足": ["階級でサイズと拾得スポット数が決まる"]
}
*/
/// 建物の階級。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingTier {
    Small,
    Medium,
    Large,
}

impl BuildingTier {
    /// 階級ごとの半サイズ（x 方向, z 方向）を返す。
    pub fn half_extents(self) -> (f32, f32) {
        match self {
            BuildingTier::Small => (5.0, 4.0),
            BuildingTier::Medium => (8.0, 6.5),
            BuildingTier::Large => (14.0, 11.0),
        }
    }

    /// 階級ごとの建物内の拾得スポット数を返す。
    pub fn loot_spots(self) -> usize {
        match self {
            BuildingTier::Small => 3,
            BuildingTier::Medium => 5,
            BuildingTier::Large => 8,
        }
    }
}

/*
{
  "責務": { "Aabb": "XZ 平面の軸平行な長方形と高さ範囲を持つ箱" },
  "フィールド": { "min_x": "x の最小", "max_x": "x の最大", "min_z": "z の最小", "max_z": "z の最大", "y0": "下端の高さ", "y1": "上端の高さ" }
}
*/
/// 軸平行な箱。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub y0: f32,
    pub y1: f32,
}

/*
{
  "責務": { "Building": "建物 1 棟（軸平行の矩形の壁と入口 1 か所）" },
  "フィールド": {
    "tier": "階級", "cx": "中心 x", "cz": "中心 z", "hx": "x 方向の半サイズ", "hz": "z 方向の半サイズ",
    "base": "床の高さ（平らに均した地面）", "door_side": "入口のある辺（0=-z 1=+z 2=-x 3=+x）"
  }
}
*/
/// 建物 1 棟。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Building {
    pub tier: BuildingTier,
    pub cx: f32,
    pub cz: f32,
    pub hx: f32,
    pub hz: f32,
    pub base: f32,
    pub door_side: u8,
}

impl Building {
    /*
    {
      "責務": { "walls": "建物の壁を入口の隙間つきの 5 個の箱として返す" },
      "処理": ["4 辺それぞれの壁の箱を作る", "入口のある辺は中央を DOOR_WIDTH 空けて 2 分割する"],
      "戻り値": { "walls": "壁の箱 5 個（入口の辺が 2 個、他が各 1 個）" }
    }
    */
    /// 壁の箱 5 個を返す。
    pub fn walls(&self) -> [Aabb; 5] {
        let t = WALL_THICKNESS;
        let (y0, y1) = (self.base - 1.0, self.base + BUILDING_HEIGHT);
        let (x0, x1, z0, z1) = (self.cx - self.hx, self.cx + self.hx, self.cz - self.hz, self.cz + self.hz);
        let bx = |a: f32, b: f32, c: f32, d: f32| Aabb { min_x: a, max_x: b, min_z: c, max_z: d, y0, y1 };
        let hd = DOOR_WIDTH * 0.5;
        // 辺ごとの壁（入口の辺は 2 分割、もう 1 個は空き）
        let n = if self.door_side == 0 { [bx(x0, self.cx - hd, z0, z0 + t), bx(self.cx + hd, x1, z0, z0 + t)] } else { [bx(x0, x1, z0, z0 + t), bx(0.0, 0.0, 0.0, 0.0)] };
        let s = if self.door_side == 1 { [bx(x0, self.cx - hd, z1 - t, z1), bx(self.cx + hd, x1, z1 - t, z1)] } else { [bx(x0, x1, z1 - t, z1), bx(0.0, 0.0, 0.0, 0.0)] };
        let w = if self.door_side == 2 { [bx(x0, x0 + t, z0, self.cz - hd), bx(x0, x0 + t, self.cz + hd, z1)] } else { [bx(x0, x0 + t, z0, z1), bx(0.0, 0.0, 0.0, 0.0)] };
        let e = if self.door_side == 3 { [bx(x1 - t, x1, z0, self.cz - hd), bx(x1 - t, x1, self.cz + hd, z1)] } else { [bx(x1 - t, x1, z0, z1), bx(0.0, 0.0, 0.0, 0.0)] };
        // 入口の辺の 2 分割 + 他 3 辺の計 5 個を並べる（空の箱は入口でない辺の 2 個目）
        let door = match self.door_side {
            0 => n,
            1 => s,
            2 => w,
            _ => e,
        };
        let mut out = [door[0]; 5];
        out[1] = door[1];
        let mut k = 2;
        for (i, side) in [n, s, w, e].iter().enumerate() {
            if i as u8 != self.door_side {
                out[k] = side[0];
                k += 1;
            }
        }
        out
    }
}

/// 木 1 本（幹の円柱）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tree {
    pub x: f32,
    pub z: f32,
    pub base: f32,
    pub radius: f32,
    pub height: f32,
}

/// 岩 1 個（円柱で近似）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rock {
    pub x: f32,
    pub z: f32,
    pub base: f32,
    pub radius: f32,
    pub height: f32,
}

/// 拾得スポットの種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootSpotKind {
    /// 建物内（建物の番号と階級）。
    Indoor { building: usize, tier: BuildingTier },
    /// 屋外。
    Outdoor,
}

/// 拾得スポット 1 か所。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootSpot {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub kind: LootSpotKind,
}

/*
{
  "責務": { "MapKind": "マップの地形の種類を表す" },
  "補足": ["Island は建物・木・岩のある既定の島", "Ring は環状道路（建物・木・岩は無い）"]
}
*/
/// 地形の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MapKind {
    /// 島（建物・木・岩のある既定のマップ）。
    Island,
    /// 環状道路（道路の輪だけが戦場で、建物・木・岩は無い）。
    Ring,
}

/*
{
  "責務": { "Map": "シードと地形の種類から生成した地形・建物・木・岩・拾得スポットの全体" },
  "フィールド": {
    "seed": "生成に使ったシード",
    "kind": "地形の種類",
    "heights": "高さ格子（GRID_N x GRID_N、行が z）",
    "buildings": "建物（島は 24 棟、環状道路は空）",
    "trees": "木（環状道路は空）",
    "rocks": "岩（環状道路は空）",
    "loot_spots": "拾得スポット（環状道路は武器の置き場所を屋外として入れる）",
    "ring": "環状道路の配置（島は None、環状道路は車と武器の置き場所を持つ）"
  }
}
*/
/// 生成されたマップ全体。
#[derive(Debug, Clone)]
pub struct Map {
    pub seed: u64,
    pub kind: MapKind,
    pub heights: Vec<f32>,
    pub buildings: Vec<Building>,
    pub trees: Vec<Tree>,
    pub rocks: Vec<Rock>,
    pub loot_spots: Vec<LootSpot>,
    pub ring: Option<RingLayout>,
}

impl Map {
    /// 座標 (x, z) の地形の高さ（バイリニア補間）を返す。
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        collision::terrain_height(self, x, z)
    }
}

/// 整数格子の乱数値 [0,1) を返す（ハッシュ。三角関数を使わない）。
fn lattice(salt: u32, ix: i32, iz: i32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x27d4_eb2d) ^ (iz as u32).wrapping_mul(0x1656_67b1) ^ salt;
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// 値ノイズ（滑らかな補間）。出力は [0,1]。
fn value_noise(salt: u32, x: f32, z: f32) -> f32 {
    let fx = libm::floorf(x);
    let fz = libm::floorf(z);
    let (ix, iz) = (fx as i32, fz as i32);
    let (u, v) = (x - fx, z - fz);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let a = lattice(salt, ix, iz);
    let b = lattice(salt, ix + 1, iz);
    let c = lattice(salt, ix, iz + 1);
    let d = lattice(salt, ix + 1, iz + 1);
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    top + (bot - top) * v
}

/// 傾斜の上限を満たすまで、高い方の点を下げて高さ格子を整える。
fn relax(h: &mut [f32], slope: f32) {
    let n = GRID_N;
    let axis = slope * CELL;
    let diag = axis * std::f32::consts::SQRT_2;
    // 隣接 2 点の差が上限を超えたら高い方を下げる
    fn clamp_pair(h: &mut [f32], i: usize, j: usize, lim: f32) -> bool {
        if h[i] > h[j] + lim {
            h[i] = h[j] + lim;
            true
        } else if h[j] > h[i] + lim {
            h[j] = h[i] + lim;
            true
        } else {
            false
        }
    }
    for _ in 0..400 {
        let mut changed = false;
        // 前方向（W, NW, N, NE）と後ろ方向を順に走査する
        for iz in 0..n {
            for ix in 0..n {
                let i = iz * n + ix;
                if ix > 0 {
                    changed |= clamp_pair(h, i, i - 1, axis);
                }
                if iz > 0 {
                    changed |= clamp_pair(h, i, i - n, axis);
                    if ix > 0 {
                        changed |= clamp_pair(h, i, i - n - 1, diag);
                    }
                    if ix + 1 < n {
                        changed |= clamp_pair(h, i, i - n + 1, diag);
                    }
                }
            }
        }
        for iz in (0..n).rev() {
            for ix in (0..n).rev() {
                let i = iz * n + ix;
                if ix + 1 < n {
                    changed |= clamp_pair(h, i, i + 1, axis);
                }
                if iz + 1 < n {
                    changed |= clamp_pair(h, i, i + n, axis);
                    if ix + 1 < n {
                        changed |= clamp_pair(h, i, i + n + 1, diag);
                    }
                    if ix > 0 {
                        changed |= clamp_pair(h, i, i + n - 1, diag);
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// 格子番号の範囲（座標の矩形を覆う）を返す。
fn cell_range(lo: f32, hi: f32) -> (usize, usize) {
    let a = libm::floorf((lo + ISLAND_HALF) / CELL).max(0.0) as usize;
    let b = libm::ceilf((hi + ISLAND_HALF) / CELL).min((GRID_N - 1) as f32) as usize;
    (a, b)
}

/// 矩形内の高さ格子の最小値を返す。
fn min_height(h: &[f32], x0: f32, x1: f32, z0: f32, z1: f32) -> f32 {
    let (ax, bx) = cell_range(x0, x1);
    let (az, bz) = cell_range(z0, z1);
    let mut m = f32::MAX;
    for iz in az..=bz {
        for ix in ax..=bx {
            m = m.min(h[iz * GRID_N + ix]);
        }
    }
    m
}

/// 点 (x, z) が建物の矩形（余白つき）の内側かを返す。
fn near_building(bs: &[Building], x: f32, z: f32, margin: f32) -> bool {
    bs.iter().any(|b| (x - b.cx).abs() < b.hx + margin && (z - b.cz).abs() < b.hz + margin)
}

/*
{
  "責務": { "generate": "シードから島のマップを決定的に生成する（generate_kind の Island の別名）" },
  "処理": ["generate_kind を Island で呼ぶ"],
  "引数": { "seed": "マップのシード（同じ値なら完全に同じ結果）" },
  "戻り値": { "map": "生成された島のマップ" },
  "補足": ["既存の出力を変えないため、島の生成は従来と同じ手順を通る"]
}
*/
/// シードから島のマップを生成する。
pub fn generate(seed: u64) -> Map {
    generate_kind(seed, MapKind::Island)
}

/*
{
  "責務": { "generate_kind": "シードと地形の種類からマップを決定的に生成する" },
  "処理": ["値ノイズと島の包絡線で高さを作り、傾斜を上限以下に整える", "Ring なら高さを使い、環状道路の配置を Map に入れて返す", "Island なら大・中・小の建物を間隔をあけて置き、足元を平らにする", "Island なら再び傾斜を整え、木・岩・屋内外の拾得スポットを置く"],
  "引数": {
    "seed": "マップのシード（同じ値なら完全に同じ結果）",
    "kind": "地形の種類"
  },
  "戻り値": { "map": "生成されたマップ" },
  "補足": ["乱数は DetRng を \"map\" で分けて使い、三角関数は libm を使う", "同じ seed と kind なら完全に同じ結果になる"]
}
*/
/// シードと地形の種類からマップを生成する。
pub fn generate_kind(seed: u64, kind: MapKind) -> Map {
    let mut rng = DetRng::from_seed(seed).split("map");
    let salts = [rng.next_u32(), rng.next_u32(), rng.next_u32()];
    let mut h = vec![0.0f32; GRID_N * GRID_N];
    // 値ノイズの丘に、島の縁へ向けて海へ沈む包絡線を掛ける
    for iz in 0..GRID_N {
        for ix in 0..GRID_N {
            let x = -ISLAND_HALF + ix as f32 * CELL;
            let z = -ISLAND_HALF + iz as f32 * CELL;
            let n = 0.6 * value_noise(salts[0], x / 160.0, z / 160.0)
                + 0.3 * value_noise(salts[1], x / 80.0, z / 80.0)
                + 0.1 * value_noise(salts[2], x / 40.0, z / 40.0);
            let n = ((n - 0.2) / 0.6).clamp(0.0, 1.0);
            let hills = 4.0 + (MAX_HEIGHT - 4.0) * n;
            let d = ISLAND_HALF - x.abs().max(z.abs());
            let t = ((d - 30.0) / 70.0).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            h[iz * GRID_N + ix] = -3.0 + t * (hills + 3.0);
        }
    }
    relax(&mut h, MAX_SLOPE);

    // 環状道路は建物・木・岩を置かず、島と同じ高さの上に配置だけを載せる
    if kind == MapKind::Ring {
        return generate_ring(seed, h);
    }

    // 建物の配置（大 4 → 中 8 → 小 12）
    let mut buildings: Vec<Building> = Vec::with_capacity(24);
    let skip = (rng.next_u32() % 4) as usize;
    let mut large_pos: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    for (k, (sx, sz)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().enumerate() {
        if k != skip {
            large_pos.push((sx * rng.range_f32(250.0, 300.0), sz * rng.range_f32(250.0, 300.0)));
        }
    }
    let plan: [(BuildingTier, usize); 3] = [(BuildingTier::Large, 4), (BuildingTier::Medium, 8), (BuildingTier::Small, 12)];
    // 大建物の座標は先頭から順に消費する（大建物は1回目の試行で必ず確定する）
    let mut large_iter = large_pos.iter().copied();
    for (tier, count) in plan {
        let (hx, hz) = tier.half_extents();
        for _ in 0..count {
            let mut min_dist = 60.0f32;
            let mut attempts = 0;
            let (cx, cz) = loop {
                let (cx, cz) = if tier == BuildingTier::Large {
                    large_iter.next().expect("大建物の座標が不足")
                } else {
                    (rng.range_f32(-300.0, 300.0), rng.range_f32(-300.0, 300.0))
                };
                attempts += 1;
                if tier == BuildingTier::Large {
                    break (cx, cz);
                }
                let far = buildings.iter().all(|b| {
                    let (dx, dz) = (b.cx - cx, b.cz - cz);
                    libm::sqrtf(dx * dx + dz * dz) >= min_dist
                });
                let pad = min_height(&h, cx - hx - 20.0, cx + hx + 20.0, cz - hz - 20.0, cz + hz + 20.0);
                if far && pad >= 2.0 {
                    break (cx, cz);
                }
                // 置けない時は間隔を少しずつ緩めて必ず 24 棟にする
                if attempts % 200 == 0 {
                    min_dist = (min_dist - 5.0).max(25.0);
                }
                if attempts > 20000 {
                    break (cx, cz);
                }
            };
            let door_side = (rng.next_u32() % 4) as u8;
            // 足元を、周囲の最小の高さで平らにする
            let pad = min_height(&h, cx - hx - 20.0, cx + hx + 20.0, cz - hz - 20.0, cz + hz + 20.0);
            let (ax, bx) = cell_range(cx - hx - 4.0, cx + hx + 4.0);
            let (az, bz) = cell_range(cz - hz - 4.0, cz + hz + 4.0);
            for iz in az..=bz {
                for ix in ax..=bx {
                    h[iz * GRID_N + ix] = pad;
                }
            }
            buildings.push(Building { tier, cx, cz, hx, hz, base: pad, door_side });
        }
    }
    relax(&mut h, MAX_SLOPE);

    let mut map = Map { seed, kind, heights: h, buildings, trees: Vec::new(), rocks: Vec::new(), loot_spots: Vec::new(), ring: None };
    // 建物の床の高さを均した後の値に合わせる
    for i in 0..map.buildings.len() {
        let b = map.buildings[i];
        let base = min_height(&map.heights, b.cx - b.hx, b.cx + b.hx, b.cz - b.hz, b.cz + b.hz);
        map.buildings[i].base = base;
    }

    // 木と岩（陸の上で、建物から離す）
    let mut trng = rng.split("trees");
    let mut guard = 0;
    while map.trees.len() < TREE_COUNT && guard < 100_000 {
        guard += 1;
        let (x, z) = (trng.range_f32(-380.0, 380.0), trng.range_f32(-380.0, 380.0));
        let gh = map.height_at(x, z);
        if gh < 1.5 || near_building(&map.buildings, x, z, 6.0) {
            continue;
        }
        map.trees.push(Tree { x, z, base: gh, radius: TREE_RADIUS, height: TREE_HEIGHT });
    }
    let mut rrng = rng.split("rocks");
    guard = 0;
    while map.rocks.len() < ROCK_COUNT && guard < 100_000 {
        guard += 1;
        let (x, z) = (rrng.range_f32(-380.0, 380.0), rrng.range_f32(-380.0, 380.0));
        let radius = rrng.range_f32(0.8, 2.2);
        let gh = map.height_at(x, z);
        if gh < 1.5 || near_building(&map.buildings, x, z, 6.0 + radius) {
            continue;
        }
        map.rocks.push(Rock { x, z, base: gh, radius, height: radius * 1.6 });
    }

    // 拾得スポット（建物内は壁の内側、屋外は陸の上）
    let mut lrng = rng.split("loot");
    for (bi, b) in map.buildings.clone().iter().enumerate() {
        for _ in 0..b.tier.loot_spots() {
            let x = lrng.range_f32(b.cx - b.hx + 1.0, b.cx + b.hx - 1.0);
            let z = lrng.range_f32(b.cz - b.hz + 1.0, b.cz + b.hz - 1.0);
            map.loot_spots.push(LootSpot { x, y: b.base, z, kind: LootSpotKind::Indoor { building: bi, tier: b.tier } });
        }
    }
    let mut outdoor = 0;
    guard = 0;
    while outdoor < OUTDOOR_LOOT_COUNT && guard < 100_000 {
        guard += 1;
        let (x, z) = (lrng.range_f32(-380.0, 380.0), lrng.range_f32(-380.0, 380.0));
        let gh = map.height_at(x, z);
        if gh < 1.5 || near_building(&map.buildings, x, z, 3.0) {
            continue;
        }
        map.loot_spots.push(LootSpot { x, y: gh, z, kind: LootSpotKind::Outdoor });
        outdoor += 1;
    }
    map
}

/*
{
  "責務": { "generate_ring": "環状道路の配置を Map にまとめる（建物・木・岩は空）" },
  "処理": ["ring_map::layout(seed) で車と武器の置き場所を作り、Map の ring に入れる", "武器の置き場所を屋外の拾得スポットとして loot_spots に入れる（高さは地形から求める）"],
  "引数": {
    "seed": "マップのシード（環状道路の配置の元）",
    "heights": "島と同じ手順で作った高さ格子（傾斜の調整まで済んだもの）"
  },
  "戻り値": { "map": "環状道路の Map" },
  "補足": ["地面を平らにするか島の地形を残すかは未決（ring-road-wiring.md の 5 節）で、段階1では島と同じ高さを使う", "車は障害物として段階2で扱い、ここでは Map の ring に持つだけ"]
}
*/
/// 環状道路の Map を、島と同じ高さの上に作る。
fn generate_ring(seed: u64, heights: Vec<f32>) -> Map {
    let layout = ring_map::layout(seed);
    // 武器の置き場所は、後で拾得スポットとして使うため先に複製しておく
    let weapon_spots = layout.weapon_spots.clone();
    let mut map = Map {
        seed,
        kind: MapKind::Ring,
        heights,
        buildings: Vec::new(),
        trees: Vec::new(),
        rocks: Vec::new(),
        loot_spots: Vec::new(),
        ring: Some(layout),
    };
    // 武器の置き場所は屋外の拾得スポットとして、地形の高さを使って入れる
    for (x, z) in weapon_spots {
        let y = map.height_at(x, z);
        map.loot_spots.push(LootSpot { x, y, z, kind: LootSpotKind::Outdoor });
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    // 同じシードで完全に同じ結果になる
    #[test]
    fn map_same_seed_same_result() {
        let a = generate(7);
        let b = generate(7);
        assert_eq!(a.heights, b.heights);
        assert_eq!(a.buildings, b.buildings);
        assert_eq!(a.trees, b.trees);
        assert_eq!(a.rocks, b.rocks);
        assert_eq!(a.loot_spots, b.loot_spots);
    }

    // 違うシードで違う結果になる
    #[test]
    fn map_different_seed_differs() {
        let a = generate(1);
        let b = generate(2);
        assert_ne!(a.heights, b.heights);
        assert_ne!(a.buildings, b.buildings);
    }

    // 島の端は海（高さが海面より低い）
    #[test]
    fn map_edge_is_sea() {
        let m = generate(3);
        for i in 0..GRID_N {
            let e = [i, (GRID_N - 1) * GRID_N + i, i * GRID_N, i * GRID_N + GRID_N - 1];
            for k in e {
                assert!(m.heights[k] < SEA_LEVEL);
            }
        }
        assert!(m.height_at(0.0, 0.0) > SEA_LEVEL);
    }

    // 傾斜が上限（約 35 度）以下で、最大の高さが 30m 以下
    #[test]
    fn map_slope_limit() {
        for seed in [1u64, 2, 99] {
            let m = generate(seed);
            let lim = 0.7002;
            let e = 0.5;
            let mut x = -390.0;
            while x < 390.0 {
                let mut z = -390.0;
                while z < 390.0 {
                    let gx = (m.height_at(x + e, z) - m.height_at(x - e, z)) / (2.0 * e);
                    let gz = (m.height_at(x, z + e) - m.height_at(x, z - e)) / (2.0 * e);
                    assert!((gx * gx + gz * gz).sqrt() <= lim, "傾斜超過 seed={seed} ({x},{z})");
                    z += 3.7;
                }
                x += 3.7;
            }
            assert!(m.heights.iter().all(|&v| v <= MAX_HEIGHT));
        }
    }

    // 建物 24 棟（小 12・中 8・大 4）と木・岩・拾得スポットの数
    #[test]
    fn map_counts() {
        let m = generate(5);
        let c = |t| m.buildings.iter().filter(|b| b.tier == t).count();
        assert_eq!(m.buildings.len(), 24);
        assert_eq!((c(BuildingTier::Small), c(BuildingTier::Medium), c(BuildingTier::Large)), (12, 8, 4));
        assert_eq!(m.trees.len(), TREE_COUNT);
        assert_eq!(m.rocks.len(), ROCK_COUNT);
        let out = m.loot_spots.iter().filter(|s| s.kind == LootSpotKind::Outdoor).count();
        assert_eq!(out, OUTDOOR_LOOT_COUNT);
        assert_eq!(m.loot_spots.len(), 12 * 3 + 8 * 5 + 4 * 8 + OUTDOOR_LOOT_COUNT);
        // 中心に大型建物がある
        assert!(m.buildings.iter().any(|b| b.tier == BuildingTier::Large && b.cx == 0.0 && b.cz == 0.0));
    }

    // generate は島（Island）の generate_kind と同じ結果になる
    #[test]
    fn map_generate_is_island_kind() {
        let a = generate(9);
        let b = generate_kind(9, MapKind::Island);
        assert_eq!(a.kind, MapKind::Island);
        assert!(a.ring.is_none());
        assert_eq!(a.heights, b.heights);
        assert_eq!(a.buildings, b.buildings);
        assert_eq!(a.trees, b.trees);
        assert_eq!(a.rocks, b.rocks);
        assert_eq!(a.loot_spots, b.loot_spots);
    }

    // 環状道路は同じ seed と種類で同じ結果になる
    #[test]
    fn ring_map_same_seed_same_result() {
        let a = generate_kind(7, MapKind::Ring);
        let b = generate_kind(7, MapKind::Ring);
        assert_eq!(a.kind, MapKind::Ring);
        assert_eq!(a.heights, b.heights);
        assert_eq!(a.ring, b.ring);
        assert_eq!(a.loot_spots, b.loot_spots);
    }

    // 環状道路の車と武器の置き場所は ring_map::layout(seed) と一致する
    #[test]
    fn ring_map_matches_layout() {
        for seed in [7u64, 1234] {
            let m = generate_kind(seed, MapKind::Ring);
            let l = ring_map::layout(seed);
            assert_eq!(m.ring.as_ref(), Some(&l));
        }
    }

    // 環状道路には建物・木・岩が無い
    #[test]
    fn ring_map_has_no_structures() {
        let m = generate_kind(7, MapKind::Ring);
        assert!(m.buildings.is_empty());
        assert!(m.trees.is_empty());
        assert!(m.rocks.is_empty());
    }

    // 環状道路の拾得スポットは、武器の置き場所と同じ位置の屋外スポットになる
    #[test]
    fn ring_map_loot_matches_weapon_spots() {
        let m = generate_kind(7, MapKind::Ring);
        let l = ring_map::layout(7);
        assert_eq!(m.loot_spots.len(), ring_map::WEAPON_SPOT_COUNT);
        for (s, &(x, z)) in m.loot_spots.iter().zip(l.weapon_spots.iter()) {
            assert_eq!(s.kind, LootSpotKind::Outdoor);
            assert_eq!((s.x, s.z), (x, z));
            assert_eq!(s.y, m.height_at(x, z));
        }
    }

    // 島と環状道路は違う地形の種類になる（同じ seed でも建物の有無が違う）
    #[test]
    fn island_and_ring_differ() {
        let island = generate_kind(3, MapKind::Island);
        let ring = generate_kind(3, MapKind::Ring);
        assert_ne!(island.buildings.len(), ring.buildings.len());
        assert!(island.ring.is_none());
        assert!(ring.ring.is_some());
    }

    // 生成時間（リリースビルドで 100ms 以下）
    #[test]
    fn map_generate_time() {
        let t = std::time::Instant::now();
        let _ = generate(11);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("map generate: {ms:.1} ms");
        if !cfg!(debug_assertions) {
            assert!(ms <= 100.0, "生成が遅い: {ms}ms");
        }
    }
}
