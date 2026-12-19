//! ストーム計算。
//! 6段階の安全地帯（円）の中心・半径を seed から決定的に作り、時刻から現在の段階と円を返す。

use crate::rng::DetRng;

/*
{
  "責務": { "StormStage": "1段階分の待機・縮小時間、縮小後の半径、ダメージ毎秒、中心の移動量の上限を保持する" },
  "フィールド": {
    "wait_s": "円が止まって次の安全地帯を表示している時間（秒）",
    "shrink_s": "次の円へ向かって縮小する時間（秒）",
    "radius_after": "この段階の縮小後の半径（m）",
    "damage_per_s": "この段階の円の外にいる時のダメージ（HP/s）",
    "center_move_max": "直前の円の中心からの最大移動量（m）"
  },
  "補足": ["出典は game-design.md の「7. ストーム」の表"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormStage {
    /// 待機時間（秒）。
    pub wait_s: f32,
    /// 縮小時間（秒）。
    pub shrink_s: f32,
    /// 縮小後の半径（m）。
    pub radius_after: f32,
    /// ダメージ毎秒（HP/s）。
    pub damage_per_s: f32,
    /// 直前の円の中心からの最大移動量（m）。
    pub center_move_max: f32,
}

/*
{
  "責務": { "STORM_STAGES": "1段階から6段階までの設計値を段階順に並べた表" },
  "補足": ["出典は game-design.md の「7. ストーム」の表（段階 1〜6）", "合計の待機は 330 秒、縮小は 265 秒で、合計 595 秒"]
}
*/
pub const STORM_STAGES: [StormStage; 6] = [
    // 段階1
    StormStage { wait_s: 90.0, shrink_s: 60.0, radius_after: 300.0, damage_per_s: 1.0, center_move_max: 80.0 },
    // 段階2
    StormStage { wait_s: 75.0, shrink_s: 60.0, radius_after: 200.0, damage_per_s: 2.0, center_move_max: 70.0 },
    // 段階3
    StormStage { wait_s: 60.0, shrink_s: 50.0, radius_after: 120.0, damage_per_s: 4.0, center_move_max: 50.0 },
    // 段階4
    StormStage { wait_s: 45.0, shrink_s: 40.0, radius_after: 60.0, damage_per_s: 6.0, center_move_max: 30.0 },
    // 段階5
    StormStage { wait_s: 35.0, shrink_s: 30.0, radius_after: 25.0, damage_per_s: 9.0, center_move_max: 15.0 },
    // 段階6（最終）
    StormStage { wait_s: 25.0, shrink_s: 25.0, radius_after: 5.0, damage_per_s: 12.0, center_move_max: 5.0 },
];

/*
{
  "責務": { "START_RADIUS": "試合開始時の安全地帯の半径（m）を定める" },
  "補足": ["開始時の中心は島の中心（0, 0）", "出典は game-design.md の「7. ストーム」の表（開始時）"]
}
*/
pub const START_RADIUS: f32 = 400.0;

/*
{
  "責務": { "Circle": "地面（x・z 平面）上の円を表し、中心と半径を保持する" },
  "フィールド": {
    "x": "中心の x 座標（m）",
    "z": "中心の z 座標（m）",
    "radius": "半径（m）"
  },
  "処理": ["contains で点が円の内側か判定する"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    /// 中心の x 座標（m）。
    pub x: f32,
    /// 中心の z 座標（m）。
    pub z: f32,
    /// 半径（m）。
    pub radius: f32,
}

impl Circle {
    /*
    {
      "責務": { "contains": "点 (x, z) が円の内側（境界を含む）にあるかを判定する" },
      "処理": ["中心からの差分の二乗和を求める", "半径の二乗以下なら内側とする"],
      "引数": { "x": "判定する点の x 座標（m）", "z": "判定する点の z 座標（m）" },
      "戻り値": { "inside": "内側（境界を含む）なら true" },
      "補足": ["平方根を使わず二乗で比べる"]
    }
    */
    /// 点 (x, z) が円の内側（境界を含む）にあるかを返す。
    pub fn contains(&self, x: f32, z: f32) -> bool {
        // 中心からの差分
        let dx = x - self.x;
        let dz = z - self.z;
        // 平方根を使わず二乗で比較する
        dx * dx + dz * dz <= self.radius * self.radius
    }
}

/*
{
  "責務": { "StormPhase": "現在の時刻で、段階が待機中・縮小中・全段階終了のどれかを表す" },
  "補足": ["Waiting は次の円を表示している時間", "Shrinking は円が次の円へ向かって動いている時間"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StormPhase {
    /// 待機中（円は止まっている）。
    Waiting,
    /// 縮小中（円が次の円へ向かって動いている）。
    Shrinking,
    /// 最終段階の縮小まで終わった。
    Finished,
}

/*
{
  "責務": { "StormState": "ある時刻のストームの状態（段階・位置・次の円・ダメージ）を保持する" },
  "フィールド": {
    "stage": "現在の段階（1〜6）。全段階が終わったら 6",
    "phase": "待機中・縮小中・終了のどれか",
    "circle": "現在の危険な境界の円。縮小中は直前の円から次の円へ補間した値",
    "target": "次の安全地帯（白い円）。終了後は None",
    "damage_per_s": "この段階の円の外にいる時のダメージ（HP/s）"
  },
  "補足": ["円の外の判定は is_outside を使う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormState {
    /// 現在の段階（1〜6）。
    pub stage: u8,
    /// 待機中・縮小中・終了。
    pub phase: StormPhase,
    /// 現在の境界の円。
    pub circle: Circle,
    /// 次の安全地帯。終了後は None。
    pub target: Option<Circle>,
    /// この段階のダメージ毎秒（HP/s）。
    pub damage_per_s: f32,
}

impl StormState {
    /*
    {
      "責務": { "is_outside": "点 (x, z) が現在の円の外にあるかを返す" },
      "処理": ["現在の円の contains を使う", "内側でなければ外とする"],
      "引数": { "x": "判定する点の x 座標（m）", "z": "判定する点の z 座標（m）" },
      "戻り値": { "outside": "円の外なら true" }
    }
    */
    /// 点 (x, z) が現在の円の外にあるかを返す。
    pub fn is_outside(&self, x: f32, z: f32) -> bool {
        // 円の内側でなければ外
        !self.circle.contains(x, z)
    }
}

/*
{
  "責務": { "StormPlan": "試合ごとの6段階の円の列を seed から決定的に作って保持する" },
  "フィールド": {
    "circles": "添字0が開始時の円、添字 k が段階 k 終了後の円（長さ7）"
  },
  "処理": [
    "DetRng の split(\"storm\") から中心の乱数を作る",
    "段階ごとに直前の円の内側に収まる範囲で、移動量の上限内の中心を決める",
    "時刻から段階・円・次の円を求める"
  ],
  "補足": ["同じ seed なら同じ円の列になる", "各円は直前の円の内側に必ず収まる"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct StormPlan {
    /// 添字0が開始時の円、添字 k が段階 k 終了後の円。
    circles: [Circle; 7],
}

impl StormPlan {
    /*
    {
      "責務": { "new": "seed から6段階分の円の列を決定的に作る" },
      "処理": [
        "開始円（島の中心・半径 START_RADIUS）を置く",
        "DetRng を seed から作り split(\"storm\") で中心の乱数を派生させる",
        "段階ごとに直前の円と縮小後の半径から移動できる上限を求める",
        "上限内で一様な方向・距離の移動を選び、新しい中心にする"
      ],
      "引数": { "seed": "試合の乱数シード" },
      "戻り値": { "plan": "6段階分の円を持つストーム計画" },
      "補足": ["移動量は min(移動量の上限, 直前の半径 - 縮小後の半径) で抑え、新しい円が前の円の内側に収まるようにする", "三角関数は libm を使い、同じ入力で同じ結果になるようにする"]
    }
    */
    /// seed から6段階分の円の列を決定的に作る。
    pub fn new(seed: u64) -> Self {
        // 開始円は島の中心
        let start = Circle {
            x: 0.0,
            z: 0.0,
            radius: START_RADIUS,
        };
        // 中心の乱数は storm 用に派生させた生成器から取る
        let mut rng = DetRng::from_seed(seed).split("storm");
        let mut circles = [start; 7];
        let mut prev = start;
        for (i, stage) in STORM_STAGES.iter().enumerate() {
            // 直前の円の内側に収まる最大の移動量（前の半径 - 縮小後の半径）
            let room = (prev.radius - stage.radius_after).max(0.0);
            // 移動量の上限と room の小さい方を使う
            let max_shift = stage.center_move_max.min(room);
            // 方向は一様な角度
            let angle = rng.range_f32(0.0, core::f32::consts::TAU);
            // 距離は円盤内で一様になるように平方根を取る
            let dist = libm::sqrtf(rng.range_f32(0.0, 1.0)) * max_shift;
            let next = Circle {
                x: prev.x + dist * libm::cosf(angle),
                z: prev.z + dist * libm::sinf(angle),
                radius: stage.radius_after,
            };
            circles[i + 1] = next;
            prev = next;
        }
        Self { circles }
    }

    /*
    {
      "責務": { "circles": "開始時と各段階後の円の列を返す" },
      "戻り値": { "circles": "添字0が開始時、添字 k が段階 k 終了後の円（長さ7）" }
    }
    */
    /// 開始時と各段階後の円の列を返す。
    pub fn circles(&self) -> &[Circle; 7] {
        &self.circles
    }

    /*
    {
      "責務": { "total_duration_s": "全段階の待機と縮小を合わせた時間（秒）を返す" },
      "処理": ["各段階の待機時間と縮小時間を足し合わせる"],
      "戻り値": { "seconds": "全段階の合計時間（秒）。既定値では 595" }
    }
    */
    /// 全段階の待機と縮小を合わせた時間（秒）を返す。
    pub fn total_duration_s() -> f32 {
        STORM_STAGES
            .iter()
            .map(|s| s.wait_s + s.shrink_s)
            .sum::<f32>()
    }

    /*
    {
      "責務": { "state_at": "ストーム開始からの時刻（秒）で、段階・現在の円・次の円を求める" },
      "処理": [
        "負の時刻は 0 として扱う",
        "段階 1 から順に、待機と縮小の区間に時刻が入る段階を探す",
        "待機中は直前の円を止めて表示し、縮小中は直前の円から次の円へ補間する",
        "全段階の終了後は最終の円を返す"
      ],
      "引数": { "t_s": "ストーム開始からの経過時間（秒）" },
      "戻り値": { "state": "その時刻のストームの状態" },
      "補足": ["段階 k の区間は、直前の段階までの合計時間から始まる", "補間は直線で、縮小時間が 0 の段階は使わない（既定値に 0 は無い）"]
    }
    */
    /// ストーム開始からの時刻（秒）で、段階・現在の円・次の円を返す。
    pub fn state_at(&self, t_s: f32) -> StormState {
        // 負の時刻は開始時刻として扱う
        let t = if t_s < 0.0 { 0.0 } else { t_s };
        // 直前の段階が終わった時刻
        let mut stage_start = 0.0_f32;
        for (i, stage) in STORM_STAGES.iter().enumerate() {
            let stage_end = stage_start + stage.wait_s + stage.shrink_s;
            if t < stage_end {
                let stage_no = (i + 1) as u8;
                let prev = self.circles[i];
                let target = self.circles[i + 1];
                // この段階の中での経過時間
                let local = t - stage_start;
                if local < stage.wait_s {
                    // 待機中は直前の円を表示し、次の円を白い円として示す
                    return StormState {
                        stage: stage_no,
                        phase: StormPhase::Waiting,
                        circle: prev,
                        target: Some(target),
                        damage_per_s: stage.damage_per_s,
                    };
                }
                // 縮小の進み具合（0 以上 1 未満）
                let p = ((local - stage.wait_s) / stage.shrink_s).clamp(0.0, 1.0);
                return StormState {
                    stage: stage_no,
                    phase: StormPhase::Shrinking,
                    circle: lerp_circle(prev, target, p),
                    target: Some(target),
                    damage_per_s: stage.damage_per_s,
                };
            }
            stage_start = stage_end;
        }
        // 全段階が終わったので最終の円で固定する
        StormState {
            stage: STORM_STAGES.len() as u8,
            phase: StormPhase::Finished,
            circle: self.circles[STORM_STAGES.len()],
            target: None,
            damage_per_s: STORM_STAGES[STORM_STAGES.len() - 1].damage_per_s,
        }
    }
}

/*
{
  "責務": { "damage_per_s": "段階番号（1〜6）に対応するダメージ毎秒（HP/s）を返す" },
  "引数": { "stage": "段階番号（1〜6）" },
  "戻り値": { "damage": "対応するダメージ毎秒。範囲外の段階は None" }
}
*/
/// 段階番号（1〜6）に対応するダメージ毎秒（HP/s）を返す。範囲外は None。
pub fn damage_per_s(stage: u8) -> Option<f32> {
    // 段階番号を配列の添字に直す（段階 1 は添字 0）
    let index = (stage as usize).checked_sub(1)?;
    STORM_STAGES.get(index).map(|s| s.damage_per_s)
}

/*
{
  "責務": { "lerp_circle": "2つの円を割合 p で直線補間した円を返す" },
  "処理": ["中心の x・z と半径をそれぞれ直線で補間する"],
  "引数": {
    "from": "補間の始点（直前の円）",
    "to": "補間の終点（次の円）",
    "p": "進み具合（0 で from、1 で to）"
  },
  "戻り値": { "circle": "補間した円" }
}
*/
/// 2つの円を割合 p で直線補間した円を返す。
fn lerp_circle(from: Circle, to: Circle, p: f32) -> Circle {
    Circle {
        x: from.x + (to.x - from.x) * p,
        z: from.z + (to.z - from.z) * p,
        radius: from.radius + (to.radius - from.radius) * p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 許容誤差（f32 の計算誤差を吸収する）
    const EPS: f32 = 1e-3;

    // 段階の時刻と半径が game-design.md の表どおりであることを確認する
    #[test]
    fn storm_stage_table_matches_spec() {
        let waits: Vec<f32> = STORM_STAGES.iter().map(|s| s.wait_s).collect();
        let shrinks: Vec<f32> = STORM_STAGES.iter().map(|s| s.shrink_s).collect();
        let radii: Vec<f32> = STORM_STAGES.iter().map(|s| s.radius_after).collect();
        assert_eq!(waits, vec![90.0, 75.0, 60.0, 45.0, 35.0, 25.0]);
        assert_eq!(shrinks, vec![60.0, 60.0, 50.0, 40.0, 30.0, 25.0]);
        assert_eq!(radii, vec![300.0, 200.0, 120.0, 60.0, 25.0, 5.0]);
        assert!((StormPlan::total_duration_s() - 595.0).abs() < EPS);
    }

    // 段階の区間の境界で段階と円が正しく切り替わることを確認する
    #[test]
    fn storm_stage_boundaries() {
        let plan = StormPlan::new(1);
        // 開始直後は段階1の待機で、円は開始時の円
        let s0 = plan.state_at(0.0);
        assert_eq!(s0.stage, 1);
        assert_eq!(s0.phase, StormPhase::Waiting);
        assert!((s0.circle.radius - START_RADIUS).abs() < EPS);
        // 待機の終わり直前は縮小前、90s で縮小が始まる
        assert_eq!(plan.state_at(89.9).phase, StormPhase::Waiting);
        let s90 = plan.state_at(90.0);
        assert_eq!(s90.phase, StormPhase::Shrinking);
        assert!((s90.circle.radius - START_RADIUS).abs() < EPS);
        // 段階1の縮小の終わり（90+60=150s）で段階2の待機になり、半径は 300
        let s150 = plan.state_at(150.0);
        assert_eq!(s150.stage, 2);
        assert_eq!(s150.phase, StormPhase::Waiting);
        assert!((s150.circle.radius - 300.0).abs() < EPS);
    }

    // 縮小中の半径が直線補間になっていることを確認する（段階1の縮小の中間＝120s）
    #[test]
    fn storm_shrink_is_linear() {
        let plan = StormPlan::new(2);
        let mid = plan.state_at(120.0);
        assert_eq!(mid.phase, StormPhase::Shrinking);
        // 400 と 300 の中間は 350
        assert!((mid.circle.radius - 350.0).abs() < EPS);
        // 次の円は段階1の終了後の円
        assert_eq!(mid.target, Some(plan.circles()[1]));
    }

    // 終了後は最終円で固定され、次の円がないことを確認する
    #[test]
    fn storm_finished_holds_final_circle() {
        let plan = StormPlan::new(3);
        let end = plan.state_at(595.0);
        assert_eq!(end.stage, 6);
        assert_eq!(end.phase, StormPhase::Finished);
        assert!((end.circle.radius - 5.0).abs() < EPS);
        assert_eq!(end.target, None);
        assert_eq!(plan.state_at(10_000.0), end);
    }

    // 負の時刻は開始時刻として扱うことを確認する
    #[test]
    fn storm_negative_time_is_start() {
        let plan = StormPlan::new(4);
        assert_eq!(plan.state_at(-5.0), plan.state_at(0.0));
    }

    // ダメージ毎秒が段階ごとの値で、範囲外が None になることを確認する
    #[test]
    fn storm_damage_per_stage() {
        assert_eq!(damage_per_s(1), Some(1.0));
        assert_eq!(damage_per_s(3), Some(4.0));
        assert_eq!(damage_per_s(6), Some(12.0));
        assert_eq!(damage_per_s(0), None);
        assert_eq!(damage_per_s(7), None);
        assert_eq!(StormPlan::new(5).state_at(0.0).damage_per_s, 1.0);
    }

    // 円の内側・境界・外側の判定を確認する
    #[test]
    fn storm_circle_contains_and_outside() {
        let c = Circle { x: 10.0, z: -4.0, radius: 5.0 };
        assert!(c.contains(10.0, -4.0));
        // 境界上は内側
        assert!(c.contains(13.0, 0.0));
        // 半径を少し超えると外
        assert!(!c.contains(15.1, -4.0));
        let state = StormState {
            stage: 1,
            phase: StormPhase::Waiting,
            circle: c,
            target: None,
            damage_per_s: 1.0,
        };
        assert!(!state.is_outside(10.0, -4.0));
        assert!(state.is_outside(100.0, 100.0));
    }

    // 同じ seed から同じ円の列になり、違う seed では中心が変わることを確認する
    #[test]
    fn storm_plan_deterministic() {
        assert_eq!(StormPlan::new(42), StormPlan::new(42));
        assert_ne!(StormPlan::new(42).circles()[1], StormPlan::new(43).circles()[1]);
    }

    // 各段階の円が直前の円の内側に収まり、中心の移動量が上限以内であることを確認する
    #[test]
    fn storm_each_circle_inside_previous_and_limited_move() {
        for seed in 0..50u64 {
            let plan = StormPlan::new(seed);
            let circles = plan.circles();
            assert_eq!(circles[0].radius, START_RADIUS);
            for (i, stage) in STORM_STAGES.iter().enumerate() {
                let prev = circles[i];
                let next = circles[i + 1];
                let dx = next.x - prev.x;
                let dz = next.z - prev.z;
                let dist = libm::sqrtf(dx * dx + dz * dz);
                // 新しい円が前の円の内側に収まる
                assert!(dist + next.radius <= prev.radius + EPS, "seed {seed} stage {}", i + 1);
                // 中心の移動量が上限以内
                assert!(dist <= stage.center_move_max + EPS, "seed {seed} stage {}", i + 1);
            }
        }
    }
}
