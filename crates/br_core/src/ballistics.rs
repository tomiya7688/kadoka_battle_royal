//! 弾道・ヒット判定。レイと円柱（身体・頭）の交差、レイと地形・建物の遮蔽判定を行う。
//! 地形の高さと円柱は引数で受け取り、map.rs・collision.rs へ直接依存しない。

/// 地形の遮蔽判定で、レイを区切る歩幅（メートル）。薄い尾根を跨がないよう細かくする
const TERRAIN_STEP_M: f32 = 0.5;

/// 二分法で地形の交差点を絞り込む回数（0.5m の区間を約 0.002m まで詰める）
const REFINE_ITERATIONS: u32 = 8;

/// 方向の長さ・平行判定に使う小さな値
const EPS: f32 = 1e-9;

/*
{
  "責務": { "Ray": "原点と向きを持つ半直線（弾道）を表す" },
  "フィールド": {
    "origin": "レイの始点（x, y, z の順、メートル）",
    "dir": "レイの向き（単位ベクトル）。Ray::new で正規化する"
  },
  "処理": ["new で向きを正規化して作る"],
  "補足": ["距離（t）はメートルで、dir が単位ベクトルなら origin からの実距離になる"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
}

impl Ray {
    /*
    {
      "責務": { "new": "始点と向きからレイを作り、向きを単位ベクトルにする" },
      "処理": ["向きの長さを求める", "長さが 0 でなければ向きを割って正規化する"],
      "引数": {
        "origin": "レイの始点",
        "dir": "向き（長さは任意。0 の場合は正規化せずそのまま保持する）"
      },
      "戻り値": { "ray": "正規化したレイ" }
    }
    */
    /// 始点と向きからレイを作る。向きは単位ベクトルにする。
    pub fn new(origin: [f32; 3], dir: [f32; 3]) -> Self {
        let len = libm::sqrtf(dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]);
        let dir = if len > 0.0 {
            [dir[0] / len, dir[1] / len, dir[2] / len]
        } else {
            dir
        };
        Self { origin, dir }
    }

    /*
    {
      "責務": { "at": "レイ上で距離 t の点を返す" },
      "処理": ["origin + dir × t を成分ごとに求める"],
      "引数": { "t": "始点からの距離（メートル）" },
      "戻り値": { "point": "レイ上の点（x, y, z）" }
    }
    */
    /// レイ上で距離 t の点を返す。
    pub fn at(&self, t: f32) -> [f32; 3] {
        [
            self.origin[0] + self.dir[0] * t,
            self.origin[1] + self.dir[1] * t,
            self.origin[2] + self.dir[2] * t,
        ]
    }
}

/*
{
  "責務": { "Cylinder": "縦向きの円柱（身体・頭の当たり判定）を表す" },
  "フィールド": {
    "center_x": "円柱の中心の x 座標（メートル）",
    "center_z": "円柱の中心の z 座標（メートル）",
    "radius": "円柱の半径（メートル）",
    "y_min": "円柱の底の高さ（メートル）",
    "y_max": "円柱の上端の高さ（メートル）"
  },
  "補足": ["身体は足元から頭の手前まで、頭は頭部の高さの小さな円柱として別々に作る"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cylinder {
    pub center_x: f32,
    pub center_z: f32,
    pub radius: f32,
    pub y_min: f32,
    pub y_max: f32,
}

/*
{
  "責務": { "ray_cylinder": "レイと縦向きの円柱の交差を求め、最初に入る距離を返す" },
  "処理": [
    "水平面（xz）でレイと円の交差区間を求める。水平方向に動かない時は円の内外で判定する",
    "高さ（y）でレイが円柱の高さの範囲に入る区間を求める。鉛直に動かない時は高さの内外で判定する",
    "2つの区間の重なりを取る。重ならない、または全体が手前（負の距離）なら当たらない",
    "入る距離が最大距離より遠ければ当たらない",
    "入る距離を 0 以上にして返す（始点が円柱の中なら 0）"
  ],
  "引数": {
    "ray": "判定するレイ",
    "cyl": "判定する円柱",
    "max_dist": "判定する最大距離（メートル）。これより遠い交差は無視する"
  },
  "戻り値": { "distance": "レイが円柱に最初に入る距離（メートル）。当たらないなら None" }
}
*/
/// レイと円柱の交差を求め、最初に入る距離を返す。
pub fn ray_cylinder(ray: &Ray, cyl: &Cylinder, max_dist: f32) -> Option<f32> {
    let [ox, oy, oz] = ray.origin;
    let [dx, dy, dz] = ray.dir;

    // 水平面で、始点から円の中心へのずれ
    let cx = ox - cyl.center_x;
    let cz = oz - cyl.center_z;

    // 水平面での交差区間 [t0, t1] を求める（二次方程式の解）
    let a = dx * dx + dz * dz;
    let (t0, t1) = if a < EPS {
        // 水平に動かない時は、始点が円の中にあれば全区間、外なら当たらない
        if cx * cx + cz * cz <= cyl.radius * cyl.radius {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            return None;
        }
    } else {
        let b = 2.0 * (cx * dx + cz * dz);
        let c = cx * cx + cz * cz - cyl.radius * cyl.radius;
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            // 円と交わらない
            return None;
        }
        let sq = libm::sqrtf(disc);
        ((-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a))
    };

    // 高さで円柱の範囲に入る区間 [y0, y1] を求める
    let (y0, y1) = if dy.abs() < EPS {
        // 鉛直に動かない時は、高さが範囲内なら全区間、外なら当たらない
        if oy >= cyl.y_min && oy <= cyl.y_max {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            return None;
        }
    } else {
        let ta = (cyl.y_min - oy) / dy;
        let tb = (cyl.y_max - oy) / dy;
        (ta.min(tb), ta.max(tb))
    };

    // 2つの区間の重なりを取る
    let enter = t0.max(y0);
    let exit = t1.min(y1);
    if enter > exit {
        return None;
    }
    // 全体が始点より後ろ（負の距離）なら当たらない
    if exit < 0.0 {
        return None;
    }
    // 始点が円柱の中なら距離 0 で当たる
    let distance = enter.max(0.0);
    if distance > max_dist {
        return None;
    }
    Some(distance)
}

/*
{
  "責務": { "nearest_cylinder_hit": "複数の円柱のうち、レイが最初に当たる距離を返す" },
  "処理": ["各円柱について ray_cylinder を求める", "当たった中で最も近い距離を返す"],
  "引数": {
    "ray": "判定するレイ",
    "cylinders": "判定する円柱の一覧",
    "max_dist": "判定する最大距離（メートル）"
  },
  "戻り値": { "distance": "最も近い当たりの距離（メートル）。1つも当たらないなら None" },
  "補足": ["first_block に渡すクロージャの中で使うと、建物・木・岩の遮蔽判定に使える"]
}
*/
/// 複数の円柱のうち最も近い当たりの距離を返す。
pub fn nearest_cylinder_hit(ray: &Ray, cylinders: &[Cylinder], max_dist: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for cyl in cylinders {
        if let Some(d) = ray_cylinder(ray, cyl, max_dist) {
            best = Some(match best {
                Some(b) => b.min(d),
                None => d,
            });
        }
    }
    best
}

/*
{
  "責務": { "first_block": "レイが地形または建物に遮られる最初の距離を返す" },
  "処理": [
    "始点の高さが地形より低ければ、距離 0 で遮られたとみなす",
    "レイを TERRAIN_STEP_M ごとに区切り、地形の高さより低くなる最初の区間を探す",
    "見つけた区間を二分法で絞り込み、地形との交差距離を求める",
    "円柱の判定クロージャで得た距離と比べ、近い方を返す"
  ],
  "引数": {
    "ray": "判定するレイ",
    "max_dist": "判定する最大距離（メートル）。目標までの距離を渡すと、目標の手前の遮蔽だけを見る",
    "terrain_height": "地点（x, z）の地形の高さ（y）を返すクロージャ",
    "cylinder_hit": "レイと最大距離を受けて、建物・木・岩などの最初の当たり距離を返すクロージャ"
  },
  "戻り値": { "distance": "最初に遮られる距離（メートル）。遮られないなら None" },
  "補足": [
    "地形の交差は歩幅で近似し、区間内は二分法で詰める",
    "地形の高さと円柱は引数で受けるので、map.rs や collision.rs へ直接依存しない"
  ]
}
*/
/// レイが地形または建物に遮られる最初の距離を返す。
pub fn first_block<H, C>(
    ray: &Ray,
    max_dist: f32,
    terrain_height: H,
    cylinder_hit: C,
) -> Option<f32>
where
    H: Fn(f32, f32) -> f32,
    C: Fn(&Ray, f32) -> Option<f32>,
{
    // 地形の下にある点かどうか（y が地形の高さより低い）
    let below = |t: f32| {
        let p = ray.at(t);
        p[1] < terrain_height(p[0], p[2])
    };

    // 地形との交差を求める。始点が地中なら 0
    let terrain_t = if below(0.0) {
        Some(0.0)
    } else {
        find_terrain_crossing(max_dist, &below)
    };

    // 建物・木・岩などの円柱との交差
    let cyl_t = cylinder_hit(ray, max_dist);

    // 地形と円柱のうち近い方
    match (terrain_t, cyl_t) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/*
{
  "責務": { "is_clear": "始点から目標までの間に遮蔽がないかを返す" },
  "処理": ["first_block を目標までの距離で呼ぶ", "遮蔽が見つからなければ true を返す"],
  "引数": {
    "ray": "判定するレイ",
    "target_dist": "目標までの距離（メートル）",
    "terrain_height": "地点（x, z）の地形の高さ（y）を返すクロージャ",
    "cylinder_hit": "レイと最大距離を受けて、最初の当たり距離を返すクロージャ"
  },
  "戻り値": { "clear": "目標までの間に遮るものがなければ true" }
}
*/
/// 始点から目標までの間に遮蔽がないかを返す。
pub fn is_clear<H, C>(ray: &Ray, target_dist: f32, terrain_height: H, cylinder_hit: C) -> bool
where
    H: Fn(f32, f32) -> f32,
    C: Fn(&Ray, f32) -> Option<f32>,
{
    first_block(ray, target_dist, terrain_height, cylinder_hit).is_none()
}

/*
{
  "責務": { "find_terrain_crossing": "レイが地中に入る最初の距離を、歩幅と二分法で求める" },
  "処理": [
    "レイを歩幅ごとに進め、地中の点を見つける",
    "見つからなければ None を返す",
    "直前の空中の点と地中の点の間を二分法で狭める"
  ],
  "引数": {
    "max_dist": "探す最大距離（メートル）",
    "below": "距離 t の点が地中なら true を返すクロージャ"
  },
  "戻り値": { "distance": "地中に入る距離（メートル）。見つからなければ None" },
  "副作用": {},
  "補足": ["歩幅は TERRAIN_STEP_M（0.5m）。最大距離が歩幅の整数倍でない時は最後の区間を max_dist で止める"]
}
*/
/// レイが地中に入る最初の距離を求める。
fn find_terrain_crossing<F>(max_dist: f32, below: &F) -> Option<f32>
where
    F: Fn(f32) -> bool,
{
    // 距離 0 から歩幅ごとに進める。直前の点は空中であることがわかっている
    let mut clear_t = 0.0f32;
    let mut t = TERRAIN_STEP_M;
    loop {
        // 最大距離を超えないように区切る
        let probe = t.min(max_dist);
        if below(probe) {
            // 空中の点と地中の点の間を二分法で狭める
            let mut lo = clear_t;
            let mut hi = probe;
            for _ in 0..REFINE_ITERATIONS {
                let mid = 0.5 * (lo + hi);
                if below(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            return Some(hi);
        }
        if probe >= max_dist {
            return None;
        }
        clear_t = probe;
        t += TERRAIN_STEP_M;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 判定の誤差を許す比較
    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() <= tol
    }

    // 胴の円柱（中心 (0,0)、半径 0.5、高さ 0〜2）
    fn body() -> Cylinder {
        Cylinder {
            center_x: 0.0,
            center_z: 0.0,
            radius: 0.5,
            y_min: 0.0,
            y_max: 2.0,
        }
    }

    // 正面から水平に撃つと円柱に当たり、距離が正しいことを確認する
    #[test]
    fn ballistics_ray_hits_cylinder() {
        let ray = Ray::new([-10.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        let d = ray_cylinder(&ray, &body(), 100.0).expect("当たるはず");
        // 円の手前の端は x = -0.5 なので、距離は 9.5
        assert!(near(d, 9.5, 1e-4));
    }

    // 横にずれたレイは円柱に当たらないことを確認する
    #[test]
    fn ballistics_ray_misses_cylinder_sideways() {
        let ray = Ray::new([-10.0, 1.0, 2.0], [1.0, 0.0, 0.0]);
        assert!(ray_cylinder(&ray, &body(), 100.0).is_none());
    }

    // 円柱の高さより上を通るレイは当たらないことを確認する
    #[test]
    fn ballistics_ray_misses_cylinder_above() {
        let ray = Ray::new([-10.0, 3.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(ray_cylinder(&ray, &body(), 100.0).is_none());
    }

    // 最大距離より遠い交差は無視されることを確認する
    #[test]
    fn ballistics_ray_beyond_max_dist_misses() {
        let ray = Ray::new([-10.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(ray_cylinder(&ray, &body(), 5.0).is_none());
    }

    // 円柱の背後（レイの後ろ側）にあるものは当たらないことを確認する
    #[test]
    fn ballistics_ray_behind_misses() {
        let ray = Ray::new([10.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(ray_cylinder(&ray, &body(), 100.0).is_none());
    }

    // 始点が円柱の中にあれば距離 0 で当たることを確認する
    #[test]
    fn ballistics_ray_starting_inside_hits_at_zero() {
        let ray = Ray::new([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        let d = ray_cylinder(&ray, &body(), 100.0).expect("当たるはず");
        assert!(near(d, 0.0, 1e-6));
    }

    // 頭の小さな円柱に真上から当たることを確認する（頭は身体と別の円柱）
    #[test]
    fn ballistics_vertical_ray_hits_head() {
        let head = Cylinder {
            center_x: 0.0,
            center_z: 0.0,
            radius: 0.3,
            y_min: 1.5,
            y_max: 2.0,
        };
        let ray = Ray::new([0.0, 10.0, 0.0], [0.0, -1.0, 0.0]);
        let d = ray_cylinder(&ray, &head, 100.0).expect("頭に当たるはず");
        assert!(near(d, 8.0, 1e-4));
    }

    // 真上から降ろすレイは身体の上端（y=2.0）で最初に当たることを確認する
    #[test]
    fn ballistics_vertical_ray_hits_body_top() {
        let ray = Ray::new([0.0, 10.0, 0.0], [0.0, -1.0, 0.0]);
        let d = ray_cylinder(&ray, &body(), 100.0).expect("身体の上端に当たるはず");
        // 身体の上端 y=2.0 に当たるので距離は 8.0
        assert!(near(d, 8.0, 1e-4));
    }

    // 水平な地形の上を水平に進むレイは地形に遮られないことを確認する
    #[test]
    fn ballistics_terrain_clear_when_above_ground() {
        let ray = Ray::new([0.0, 5.0, 0.0], [1.0, 0.0, 0.0]);
        let flat = |_x: f32, _z: f32| 0.0;
        let none_cyl = |_r: &Ray, _d: f32| None;
        assert!(is_clear(&ray, 50.0, flat, none_cyl));
    }

    // 地形の高い壁（x が 5〜6 の範囲）に遮られ、交差距離がほぼ 5 になることを確認する
    #[test]
    fn ballistics_terrain_wall_blocks() {
        let ray = Ray::new([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        let wall = |x: f32, _z: f32| if (5.0..6.0).contains(&x) { 3.0 } else { 0.0 };
        let none_cyl = |_r: &Ray, _d: f32| None;
        let d = first_block(&ray, 10.0, wall, none_cyl).expect("壁に遮られるはず");
        assert!(near(d, 5.0, 0.01), "距離は約5m: {d}");
        assert!(!is_clear(&ray, 10.0, wall, none_cyl));
    }

    // 壁の手前で止まる目標なら遮られないことを確認する
    #[test]
    fn ballistics_terrain_wall_beyond_target_is_clear() {
        let ray = Ray::new([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        let wall = |x: f32, _z: f32| if (5.0..6.0).contains(&x) { 3.0 } else { 0.0 };
        let none_cyl = |_r: &Ray, _d: f32| None;
        assert!(is_clear(&ray, 4.0, wall, none_cyl));
    }

    // 建物の円柱に遮られ、手前の円柱だけで距離が決まることを確認する
    #[test]
    fn ballistics_cylinder_occludes_target() {
        let ray = Ray::new([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        let flat = |_x: f32, _z: f32| 0.0;
        let wall_cyl = Cylinder {
            center_x: 3.0,
            center_z: 0.0,
            radius: 0.5,
            y_min: 0.0,
            y_max: 2.0,
        };
        let cyls = [wall_cyl];
        let hit = |r: &Ray, d: f32| nearest_cylinder_hit(r, &cyls, d);
        // 円柱の手前の端は x = 2.5
        let d = first_block(&ray, 10.0, flat, hit).expect("円柱に遮られるはず");
        assert!(near(d, 2.5, 0.01));
        // 円柱より手前の目標（2m）は遮られない
        assert!(is_clear(&ray, 2.0, flat, hit));
        // 円柱より奥の目標（4m）は遮られる
        assert!(!is_clear(&ray, 4.0, flat, hit));
    }

    // 最も近い円柱の距離が返ることを確認する
    #[test]
    fn ballistics_nearest_cylinder_wins() {
        let ray = Ray::new([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
        let near_c = Cylinder {
            center_x: 2.0,
            center_z: 0.0,
            radius: 0.5,
            y_min: 0.0,
            y_max: 2.0,
        };
        let far_c = Cylinder {
            center_x: 8.0,
            center_z: 0.0,
            radius: 0.5,
            y_min: 0.0,
            y_max: 2.0,
        };
        let d = nearest_cylinder_hit(&ray, &[far_c, near_c], 100.0).expect("当たるはず");
        assert!(near(d, 1.5, 1e-4));
    }
}
