//! 地形・建物・木・岩の衝突。高さ取得と円柱衝突を提供する。

use crate::map::{Aabb, Map, CELL, GRID_N, ISLAND_HALF, SEA_LEVEL};

/// 衝突した相手の種類と番号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    Building(usize),
    Tree(usize),
    Rock(usize),
}

/// 円柱衝突の結果（相手と、XZ で押し戻すベクトル）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CylinderHit {
    pub kind: HitKind,
    pub push_x: f32,
    pub push_z: f32,
}

/*
{
  "責務": { "terrain_height": "座標 (x, z) の地形の高さをバイリニア補間で返す" },
  "処理": ["座標を格子の位置に変換し範囲内へ丸める", "4 隅の高さを補間する"],
  "引数": { "map": "マップ", "x": "x 座標（m）", "z": "z 座標（m）" },
  "戻り値": { "height": "地形の高さ（m）。島の外は縁の値"}
}
*/
/// 地形の高さを返す。
pub fn terrain_height(map: &Map, x: f32, z: f32) -> f32 {
    let max = (GRID_N - 1) as f32;
    let gx = ((x + ISLAND_HALF) / CELL).clamp(0.0, max);
    let gz = ((z + ISLAND_HALF) / CELL).clamp(0.0, max);
    let ix = (libm::floorf(gx) as usize).min(GRID_N - 2);
    let iz = (libm::floorf(gz) as usize).min(GRID_N - 2);
    let (u, v) = (gx - ix as f32, gz - iz as f32);
    let h = &map.heights;
    let a = h[iz * GRID_N + ix];
    let b = h[iz * GRID_N + ix + 1];
    let c = h[(iz + 1) * GRID_N + ix];
    let d = h[(iz + 1) * GRID_N + ix + 1];
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    top + (bot - top) * v
}

/// 座標が海（高さが海面より低い）かを返す。
pub fn is_sea(map: &Map, x: f32, z: f32) -> bool {
    terrain_height(map, x, z) < SEA_LEVEL
}

/// 円と軸平行矩形の XZ での重なりを調べ、押し戻しベクトルを返す（重ならなければ None）。
fn circle_vs_rect(cx: f32, cz: f32, r: f32, b: &Aabb) -> Option<(f32, f32)> {
    let px = cx.clamp(b.min_x, b.max_x);
    let pz = cz.clamp(b.min_z, b.max_z);
    let (dx, dz) = (cx - px, cz - pz);
    let d2 = dx * dx + dz * dz;
    if d2 >= r * r {
        return None;
    }
    if d2 > 1e-12 {
        // 円の中心が矩形の外：最近点から離れる向きへ押し戻す
        let d = libm::sqrtf(d2);
        let k = (r - d + 1e-3) / d;
        return Some((dx * k, dz * k));
    }
    // 中心が矩形の中：一番近い辺から出す
    let l = cx - b.min_x;
    let rr = b.max_x - cx;
    let t = cz - b.min_z;
    let bt = b.max_z - cz;
    let m = l.min(rr).min(t).min(bt);
    if m == l {
        Some((-(l + r + 1e-3), 0.0))
    } else if m == rr {
        Some((rr + r + 1e-3, 0.0))
    } else if m == t {
        Some((0.0, -(t + r + 1e-3)))
    } else {
        Some((0.0, bt + r + 1e-3))
    }
}

/// 円柱同士（XZ の円と高さ範囲）の重なりと押し戻しを返す。
fn circle_vs_circle(cx: f32, cz: f32, r: f32, ox: f32, oz: f32, or: f32) -> Option<(f32, f32)> {
    let (dx, dz) = (cx - ox, cz - oz);
    let sum = r + or;
    let d2 = dx * dx + dz * dz;
    if d2 >= sum * sum {
        return None;
    }
    if d2 < 1e-12 {
        return Some((sum, 0.0));
    }
    let d = libm::sqrtf(d2);
    let k = (sum - d + 1e-3) / d;
    Some((dx * k, dz * k))
}

/*
{
  "責務": { "cylinder_collision": "円柱（足元の高さ y から height、半径 radius）が建物・木・岩に重なるかを調べ、最初の相手を返す" },
  "処理": ["高さ範囲が重なる建物の壁を矩形と円で判定する", "木・岩を円と円で判定する", "最初に見つかった相手と押し戻しベクトルを返す"],
  "引数": { "map": "マップ", "x": "中心 x", "y": "足元の高さ", "z": "中心 z", "radius": "半径", "height": "円柱の高さ" },
  "戻り値": { "hit": "衝突したら相手と押し戻し量、なければ None" }
}
*/
/// 円柱との衝突を調べ、最初の相手を返す。
pub fn cylinder_collision(map: &Map, x: f32, y: f32, z: f32, radius: f32, height: f32) -> Option<CylinderHit> {
    let top = y + height;
    for (i, b) in map.buildings.iter().enumerate() {
        // 建物の外周より遠ければ壁の判定を省く
        if (x - b.cx).abs() > b.hx + radius || (z - b.cz).abs() > b.hz + radius {
            continue;
        }
        for w in b.walls().iter() {
            if w.max_x <= w.min_x || w.max_z <= w.min_z || y >= w.y1 || top <= w.y0 {
                continue;
            }
            if let Some((px, pz)) = circle_vs_rect(x, z, radius, w) {
                return Some(CylinderHit { kind: HitKind::Building(i), push_x: px, push_z: pz });
            }
        }
    }
    for (i, t) in map.trees.iter().enumerate() {
        if y >= t.base + t.height || top <= t.base {
            continue;
        }
        if let Some((px, pz)) = circle_vs_circle(x, z, radius, t.x, t.z, t.radius) {
            return Some(CylinderHit { kind: HitKind::Tree(i), push_x: px, push_z: pz });
        }
    }
    for (i, r) in map.rocks.iter().enumerate() {
        if y >= r.base + r.height || top <= r.base {
            continue;
        }
        if let Some((px, pz)) = circle_vs_circle(x, z, radius, r.x, r.z, r.radius) {
            return Some(CylinderHit { kind: HitKind::Rock(i), push_x: px, push_z: pz });
        }
    }
    None
}

/*
{
  "責務": { "resolve_horizontal": "円柱を建物・木・岩から XZ で押し戻した位置を返す（壁ずりの元になる）" },
  "処理": ["衝突があれば押し戻す", "最大 4 回まで繰り返す"],
  "引数": { "map": "マップ", "x": "中心 x", "y": "足元の高さ", "z": "中心 z", "radius": "半径", "height": "円柱の高さ" },
  "戻り値": { "pos": "押し戻し後の (x, z)" }
}
*/
/// 衝突を解消した (x, z) を返す。
pub fn resolve_horizontal(map: &Map, mut x: f32, y: f32, mut z: f32, radius: f32, height: f32) -> (f32, f32) {
    for _ in 0..4 {
        match cylinder_collision(map, x, y, z, radius, height) {
            Some(h) => {
                x += h.push_x;
                z += h.push_z;
            }
            None => break,
        }
    }
    (x, z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{generate, BUILDING_HEIGHT};

    // 高さ取得：格子点で値が一致し、中間は補間される
    #[test]
    fn collision_terrain_height_interpolates() {
        let m = generate(21);
        let gx = 100;
        let gz = 200;
        let x = -ISLAND_HALF + gx as f32 * CELL;
        let z = -ISLAND_HALF + gz as f32 * CELL;
        assert!((terrain_height(&m, x, z) - m.heights[gz * GRID_N + gx]).abs() < 1e-4);
        let mid = terrain_height(&m, x + CELL * 0.5, z);
        let (a, b) = (m.heights[gz * GRID_N + gx], m.heights[gz * GRID_N + gx + 1]);
        assert!((mid - (a + b) * 0.5).abs() < 1e-3);
        assert!(is_sea(&m, ISLAND_HALF, 0.0));
        assert!(!is_sea(&m, 0.0, 0.0));
    }

    // 壁に円柱が当たる例（正）と、離れた例・入口を通る例（負）
    #[test]
    fn collision_building_wall_positive_negative() {
        let m = generate(22);
        let b = m.buildings[0];
        let y = b.base;
        // 入口と反対側の辺の壁へ食い込む位置
        let (wx, wz, nx, nz) = match b.door_side {
            0 => (b.cx, b.cz + b.hz - 0.7, 0.0, 1.0),
            1 => (b.cx, b.cz - b.hz + 0.7, 0.0, -1.0),
            2 => (b.cx + b.hx - 0.7, b.cz, 1.0, 0.0),
            _ => (b.cx - b.hx + 0.7, b.cz, -1.0, 0.0),
        };
        let hit = cylinder_collision(&m, wx, y, wz, 0.4, 1.8).expect("壁に当たるはず");
        assert!(matches!(hit.kind, HitKind::Building(0)));
        // 押し戻しは壁の法線方向（内側→外側の逆）に向く
        assert!(hit.push_x * nx + hit.push_z * nz < 0.0);
        // 建物の中央（壁から離れた内部）は当たらない
        assert!(cylinder_collision(&m, b.cx, y, b.cz, 0.4, 1.8).is_none());
        // 屋根より上の高さなら当たらない
        assert!(cylinder_collision(&m, wx, y + BUILDING_HEIGHT + 1.0, wz, 0.4, 1.8).is_none());
        // 入口の中央は通れる
        let (dx, dz) = match b.door_side {
            0 => (b.cx, b.cz - b.hz + 0.25),
            1 => (b.cx, b.cz + b.hz - 0.25),
            2 => (b.cx - b.hx + 0.25, b.cz),
            _ => (b.cx + b.hx - 0.25, b.cz),
        };
        assert!(cylinder_collision(&m, dx, y, dz, 0.4, 1.8).is_none());
        // 押し戻した後は衝突しない
        let (rx, rz) = resolve_horizontal(&m, wx, y, wz, 0.4, 1.8);
        assert!(cylinder_collision(&m, rx, y, rz, 0.4, 1.8).is_none());
    }

    // 木と岩への衝突（正負）
    #[test]
    fn collision_tree_and_rock() {
        let m = generate(23);
        let t = m.trees[0];
        let hit = cylinder_collision(&m, t.x + 0.3, t.base, t.z, 0.4, 1.8).expect("木に当たるはず");
        assert!(matches!(hit.kind, HitKind::Tree(_)));
        assert!(hit.push_x > 0.0);
        assert!(cylinder_collision(&m, t.x + 5.0, t.base + 20.0, t.z, 0.4, 1.8).is_none());
        let r = m.rocks[0];
        let hit = cylinder_collision(&m, r.x - r.radius * 0.5, r.base, r.z, 0.4, 1.8).expect("岩に当たるはず");
        assert!(matches!(hit.kind, HitKind::Rock(_) | HitKind::Tree(_) | HitKind::Building(_)));
        // 木より十分高い位置（地面から 30m 上）なら当たらない
        assert!(cylinder_collision(&m, r.x, r.base + 30.0, r.z, 0.4, 1.8).is_none());
    }
}
