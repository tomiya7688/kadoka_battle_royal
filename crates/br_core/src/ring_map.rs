//! マップ #39（環状道路）の配置。道路の輪だけが戦場で、建物は無く、中央は通行不可。固定の車と道路上の武器の置き場所を決定的に作る。

use crate::rng::DetRng;

/// 環の中心半径（m）。島の半分（400m）に収まる値。未確定の既定値。
pub const RING_RADIUS: f32 = 350.0;
/// 道路の幅（m）。未確定の既定値。
pub const ROAD_WIDTH: f32 = 16.0;
/// 固定の車の台数。未確定の既定値。
pub const CAR_COUNT: usize = 24;
/// 車の角度のずれの上限（度）。等間隔の位置から ±この角度だけずらす。未確定の既定値。
pub const CAR_JITTER_DEG: f32 = 5.0;
/// 武器の置き場所の数。未確定の既定値。
pub const WEAPON_SPOT_COUNT: usize = 40;

/*
{
  "責務": { "RingLayout": "環状道路の半径・道幅・車と武器の置き場所を保持する" },
  "フィールド": {
    "radius": "環の中心線の半径（m）",
    "road_width": "道路の幅（m）",
    "cars": "車の位置の並び（x, z）。中心線上に置く",
    "weapon_spots": "武器の置き場所の並び（x, z）。道路の帯の内側に置く"
  },
  "補足": ["中心は原点（0, 0）。中央は通行不可で、道路の帯の外側にあたる"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct RingLayout {
    /// 環の中心線の半径（m）。
    pub radius: f32,
    /// 道路の幅（m）。
    pub road_width: f32,
    /// 車の位置の並び（x, z）。
    pub cars: Vec<(f32, f32)>,
    /// 武器の置き場所の並び（x, z）。
    pub weapon_spots: Vec<(f32, f32)>,
}

/*
{
  "責務": { "layout": "シードから環状道路の配置（車 24 台・武器の置き場所 40 か所）を決定的に作る" },
  "処理": ["seed から DetRng を作り \"ring\" で分ける", "車は等間隔の角度に ±5 度のずれを加えて中心線上に置く", "武器の置き場所は角度を一様に選び、半径を道路の帯の内側に取る"],
  "引数": { "seed": "マップのシード（同じ値なら完全に同じ結果）" },
  "戻り値": { "layout": "生成された環状道路の配置" },
  "補足": ["乱数は DetRng を \"ring\" で分け、車と武器はさらに別の label で分ける", "三角関数は libm を使う"]
}
*/
/// シードから環状道路の配置を決定的に生成する。
pub fn layout(seed: u64) -> RingLayout {
    // 環状道路専用の乱数列を作る
    let rng = DetRng::from_seed(seed).split("ring");
    let mut car_rng = rng.split("cars");
    let mut weapon_rng = rng.split("weapons");

    // 車は等間隔の角度に、ずれ（±5 度）を加えて中心線上に置く
    let jitter = CAR_JITTER_DEG.to_radians();
    let step = core::f32::consts::TAU / CAR_COUNT as f32;
    let mut cars = Vec::with_capacity(CAR_COUNT);
    for i in 0..CAR_COUNT {
        let angle = i as f32 * step + car_rng.range_f32(-jitter, jitter);
        cars.push(point_on_ring(RING_RADIUS, angle));
    }

    // 武器の置き場所は角度を一様に選び、半径は道路の帯の内側から選ぶ
    let half = ROAD_WIDTH / 2.0;
    let mut weapon_spots = Vec::with_capacity(WEAPON_SPOT_COUNT);
    for _ in 0..WEAPON_SPOT_COUNT {
        let angle = weapon_rng.range_f32(0.0, core::f32::consts::TAU);
        let r = RING_RADIUS + weapon_rng.range_f32(-half, half);
        weapon_spots.push(point_on_ring(r, angle));
    }

    RingLayout {
        radius: RING_RADIUS,
        road_width: ROAD_WIDTH,
        cars,
        weapon_spots,
    }
}

/*
{
  "責務": { "point_on_ring": "中心からの半径と角度から、平面上の点（x, z）を求める" },
  "処理": ["x = r cos(角度)、z = r sin(角度) で求める"],
  "引数": {
    "r": "中心からの距離（m）",
    "angle": "x 軸からの角度（ラジアン）"
  },
  "戻り値": { "point": "平面上の点（x, z）" }
}
*/
/// 半径と角度から平面上の点（x, z）を返す。
fn point_on_ring(r: f32, angle: f32) -> (f32, f32) {
    // 三角関数は libm を使い、環境による差を避ける
    (r * libm::cosf(angle), r * libm::sinf(angle))
}

/*
{
  "責務": { "is_on_road": "点が環状道路の帯の内側にあるかを判定する" },
  "処理": ["原点からの距離 r を求める", "|r - 半径| が道幅の半分以下なら道路の上とみなす"],
  "引数": {
    "layout": "判定に使う環状道路の配置",
    "x": "判定する点の x 座標（m）",
    "z": "判定する点の z 座標（m）"
  },
  "戻り値": { "on_road": "道路の帯の内側（境界を含む）なら true、中央や外側なら false" },
  "補足": ["中央（原点付近）は道路の外側として false になる"]
}
*/
/// 点が道路の帯の内側（境界を含む）にあるかを返す。
pub fn is_on_road(layout: &RingLayout, x: f32, z: f32) -> bool {
    // 原点からの距離を求める
    let r = (x * x + z * z).sqrt();
    // 中心線からの距離が道幅の半分以下なら道路の上
    (r - layout.radius).abs() <= layout.road_width / 2.0
}

/*
{
  "責務": { "ring_distance": "2 点の角度から、環に沿った最短の弧長を求める" },
  "処理": ["各点の中心からの角度を atan2 で求める", "角度差の絶対値を 0 から 2π の範囲にする", "2π から引いた方と小さい方を取る", "半径を掛けて弧長にする"],
  "引数": {
    "layout": "環の半径を持つ環状道路の配置",
    "a": "1 つ目の点（x, z）",
    "b": "2 つ目の点（x, z）"
  },
  "戻り値": { "distance": "環に沿った最短の弧長（m）" },
  "補足": ["中央の直線は使わない", "a と b の順を入れ替えても同じ値になる", "反対側の点の距離は πR 以下になる"]
}
*/
/// 2 点の間の環に沿った最短の弧長（m）を返す。
pub fn ring_distance(layout: &RingLayout, a: (f32, f32), b: (f32, f32)) -> f32 {
    // 各点の中心からの角度を求める
    let angle_a = libm::atan2f(a.1, a.0);
    let angle_b = libm::atan2f(b.1, b.0);
    // 角度差の絶対値（0 以上 2π 以下）
    let diff = (angle_a - angle_b).abs();
    // 逆回りの方が短い場合は 2π から引く
    let short = diff.min(core::f32::consts::TAU - diff);
    layout.radius * short
}

#[cfg(test)]
mod tests {
    use super::*;

    // 同じシードなら同じ配置になる
    #[test]
    fn ring_same_seed_same_layout() {
        assert_eq!(layout(12345), layout(12345));
    }

    // 車は 24 台、武器の置き場所は 40 か所になる
    #[test]
    fn ring_counts_match_defaults() {
        let l = layout(7);
        assert_eq!(l.cars.len(), CAR_COUNT);
        assert_eq!(l.weapon_spots.len(), WEAPON_SPOT_COUNT);
    }

    // 中央（0, 0）は通行不可で、道路の上ではない
    #[test]
    fn ring_center_is_not_road() {
        let l = layout(1);
        assert!(!is_on_road(&l, 0.0, 0.0));
    }

    // 車と武器の置き場所は道路の帯の内側にある
    #[test]
    fn ring_spots_are_on_road() {
        let l = layout(99);
        for &(x, z) in l.cars.iter().chain(l.weapon_spots.iter()) {
            assert!(is_on_road(&l, x, z), "({x}, {z}) が道路の上にない");
        }
    }

    // 環の上の点（半径 350m の点）は道路の上になる
    #[test]
    fn ring_point_on_circle_is_road() {
        let l = layout(3);
        assert!(is_on_road(&l, RING_RADIUS, 0.0));
        assert!(is_on_road(&l, 0.0, -RING_RADIUS));
    }

    // 島の 800m 四方（半分 400m）に収まる
    #[test]
    fn ring_fits_inside_island() {
        let l = layout(5);
        let outer = l.radius + l.road_width / 2.0;
        assert!(outer <= 400.0);
    }

    // 距離は対称で、反対側の点は環の半周（πR）以下になる
    #[test]
    fn ring_distance_symmetric_and_bounded() {
        let l = layout(42);
        let pi_r = core::f32::consts::PI * l.radius;
        for i in 0..l.cars.len() {
            for j in 0..l.cars.len() {
                let a = l.cars[i];
                let b = l.cars[j];
                let d_ab = ring_distance(&l, a, b);
                let d_ba = ring_distance(&l, b, a);
                assert_eq!(d_ab, d_ba);
                assert!(d_ab >= 0.0);
                assert!(d_ab <= pi_r + 1e-2, "距離 {d_ab} が πR を超えた");
            }
        }
        // 反対側（角度 0 と π）の距離はほぼ πR
        let d = ring_distance(&l, (RING_RADIUS, 0.0), (-RING_RADIUS, 0.0));
        assert!((d - pi_r).abs() < 1e-2);
    }
}
