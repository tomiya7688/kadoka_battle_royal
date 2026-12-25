//! 水中のルール（段階1）。
//! 水面の高さと床の高さから水没・遊泳・潜水の状態を決め、呼吸残量と死亡を tick 単位で進める。
//! 数値（呼吸の持続時間・回復速度・遊泳と潜水の深さ）は設計書で未決のため、ここには定めず、呼び出し側から渡す。

/*
{
  "責務": { "is_flooded": "水面の高さが床の高さより高いかを判定し、水没しているかを返す（水没判定の共通関数）" },
  "処理": ["水面の高さと床の高さを比べる", "水面が床より高ければ true を返す"],
  "引数": {
    "water_level_m": "水面の高さ（m）",
    "floor_height_m": "床の高さ（m）"
  },
  "戻り値": { "flooded": "水面の高さが床の高さより大きい時 true" },
  "補足": ["水面と床が同じ高さの時は水没していないとみなす", "段階式（案A）でも連続式（案B）でも、この判定を共通に使う"]
}
*/
pub fn is_flooded(water_level_m: f32, floor_height_m: f32) -> bool {
    // 水面が床より高い時だけ水没とする
    water_level_m > floor_height_m
}

/*
{
  "責務": { "WaterRules": "水中の姿勢を決める深さの基準を保持する。値は呼び出し側が渡す" },
  "フィールド": {
    "swim_depth_m": "水深（m）がこの値以上になると足が床から離れ、遊泳になる",
    "submerge_depth_m": "水深（m）がこの値以上で潜水の入力がある時に潜水になる"
  },
  "補足": ["数値は設計書で未決のため、この型はデフォルト値を持たない", "テストでは「テスト専用の値」と明記した値を使う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterRules {
    /// 足が床から離れる水深（m）。これ以上で遊泳になる。
    pub swim_depth_m: f32,
    /// 潜水できる水深（m）。これ以上で潜水の入力があれば潜水になる。
    pub submerge_depth_m: f32,
}

/*
{
  "責務": { "BreathRules": "呼吸残量の上限と回復速度を保持する。値は呼び出し側が渡す" },
  "フィールド": {
    "max_ticks": "呼吸残量の上限（tick）。潜水の持続時間に当たる",
    "recover_per_tick": "潜水していない tick ごとに回復する呼吸残量（tick）"
  },
  "補足": ["潜水中の呼吸残量は 1 tick ごとに 1 減る", "数値は設計書で未決のため、この型はデフォルト値を持たない"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreathRules {
    /// 呼吸残量の上限（tick）。
    pub max_ticks: u32,
    /// 潜水していない tick ごとの回復量（tick）。
    pub recover_per_tick: u32,
}

/*
{
  "責務": { "WaterPosture": "水中での姿勢（陸・接地・遊泳・潜水）を表す" },
  "補足": ["Dry は水没していない状態", "Grounded は水没しているが足が床に着いている状態", "Swimming は足が床から離れ、頭は水面の上にある状態", "Submerged は頭まで水中にある状態"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterPosture {
    /// 水没していない。
    Dry,
    /// 水没しているが足が床に着いている（接地）。
    Grounded,
    /// 水面を泳いでいる（遊泳）。
    Swimming,
    /// 頭まで水中にある（潜水）。
    Submerged,
}

/*
{
  "責務": { "posture_of": "水面の高さ・床の高さ・潜水の入力から、水中の姿勢を決める" },
  "処理": [
    "水深（水面の高さ − 床の高さ）を求める",
    "水深が 0 以下なら Dry を返す",
    "潜水の入力があり水深が潜水の深さ以上なら Submerged を返す",
    "水深が遊泳の深さ以上なら Swimming を返す",
    "それ以外は Grounded を返す"
  ],
  "引数": {
    "water_level_m": "水面の高さ（m）",
    "floor_height_m": "床の高さ（m）",
    "dive_requested": "潜水の入力があるか",
    "rules": "水中の深さの基準"
  },
  "戻り値": { "posture": "水中の姿勢" },
  "補足": ["プレイヤーの入力と CPU の行動は、この関数の結果を同じ判定に通す"]
}
*/
pub fn posture_of(
    water_level_m: f32,
    floor_height_m: f32,
    dive_requested: bool,
    rules: &WaterRules,
) -> WaterPosture {
    // 水没していなければ陸にいる
    if !is_flooded(water_level_m, floor_height_m) {
        return WaterPosture::Dry;
    }
    // 水深は水面の高さと床の高さの差
    let depth_m = water_level_m - floor_height_m;
    // 潜水の入力があり、十分に深ければ頭まで水中にある
    if dive_requested && depth_m >= rules.submerge_depth_m {
        return WaterPosture::Submerged;
    }
    // 足が床から離れていれば遊泳
    if depth_m >= rules.swim_depth_m {
        return WaterPosture::Swimming;
    }
    // 水没しているが足が床に着いている
    WaterPosture::Grounded
}

/*
{
  "責務": { "can_fire": "水中の姿勢から、銃を撃てるかを判定する（プレイヤーと CPU で共通）" },
  "処理": ["Dry と Grounded なら true を返す", "Swimming と Submerged なら false を返す"],
  "引数": { "posture": "判定する水中の姿勢" },
  "戻り値": { "can_fire": "銃を撃てる時 true" },
  "補足": ["射撃可否は水との接触ではなく、接地と遊泳の状態で決める"]
}
*/
pub fn can_fire(posture: WaterPosture) -> bool {
    // 接地していれば撃てる。遊泳と潜水では撃てない
    matches!(posture, WaterPosture::Dry | WaterPosture::Grounded)
}

/*
{
  "責務": { "BreathState": "呼吸残量と死亡の状態を保持する（tick 単位）" },
  "フィールド": {
    "remaining_ticks": "現在の呼吸残量（tick）",
    "drowned": "呼吸が切れて死亡したか。一度 true になると戻らない"
  },
  "補足": ["開始時は呼吸残量を上限いっぱいにして、死亡していない状態にする"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreathState {
    /// 現在の呼吸残量（tick）。
    pub remaining_ticks: u32,
    /// 呼吸が切れて死亡したか。
    pub drowned: bool,
}

impl BreathState {
    /*
    {
      "責務": { "full": "上限いっぱいの呼吸残量で、死亡していない状態を作る" },
      "処理": ["呼吸残量を上限にする", "死亡していない状態にする"],
      "引数": { "rules": "呼吸残量の上限を定める呼吸の基準" },
      "戻り値": { "state": "呼吸残量が上限で、死亡していない状態" }
    }
    */
    pub fn full(rules: &BreathRules) -> Self {
        // 開始時は呼吸残量を上限いっぱいにする
        Self {
            remaining_ticks: rules.max_ticks,
            drowned: false,
        }
    }
}

/*
{
  "責務": { "step_breath": "1 tick 分の呼吸残量を進め、呼吸が切れたら死亡させる（決定的）" },
  "処理": [
    "既に死亡していれば、そのまま返す",
    "潜水中なら呼吸残量を 1 減らし、0 になったら死亡にする",
    "潜水中でなければ呼吸残量を回復量だけ増やし、上限で止める"
  ],
  "引数": {
    "state": "現在の呼吸残量と死亡の状態",
    "posture": "この tick の水中の姿勢",
    "rules": "呼吸残量の上限と回復速度"
  },
  "戻り値": { "state": "1 tick 進めた後の呼吸残量と死亡の状態" },
  "副作用": { "なし": "引数を書き換えず、新しい値を返す" },
  "補足": ["同じ入力には必ず同じ出力を返す", "潜水を続けて呼吸残量が 0 になった tick に死亡する"]
}
*/
pub fn step_breath(state: BreathState, posture: WaterPosture, rules: &BreathRules) -> BreathState {
    // 死亡は取り消されない
    if state.drowned {
        return state;
    }
    if posture == WaterPosture::Submerged {
        // 潜水中は呼吸残量を 1 tick 分減らす
        let remaining_ticks = state.remaining_ticks.saturating_sub(1);
        BreathState {
            remaining_ticks,
            // 呼吸が切れた時点で死亡する
            drowned: remaining_ticks == 0,
        }
    } else {
        // 潜水していない間は回復し、上限を超えない
        let remaining_ticks = state
            .remaining_ticks
            .saturating_add(rules.recover_per_tick)
            .min(rules.max_ticks);
        BreathState {
            remaining_ticks,
            drowned: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // テスト専用の値（設計未決のため、ゲームの数値ではない）
    const TEST_WATER: WaterRules = WaterRules {
        swim_depth_m: 1.0,
        submerge_depth_m: 1.5,
    };

    // テスト専用の値（設計未決のため、ゲームの数値ではない）
    const TEST_BREATH: BreathRules = BreathRules {
        max_ticks: 3,
        recover_per_tick: 1,
    };

    #[test]
    fn flooded_only_when_water_above_floor() {
        assert!(is_flooded(2.0, 1.0));
        assert!(!is_flooded(1.0, 1.0));
        assert!(!is_flooded(0.5, 1.0));
    }

    #[test]
    fn dry_when_not_flooded() {
        assert_eq!(posture_of(1.0, 1.0, true, &TEST_WATER), WaterPosture::Dry);
        assert_eq!(posture_of(0.0, 1.0, false, &TEST_WATER), WaterPosture::Dry);
    }

    #[test]
    fn grounded_can_fire() {
        // 水深 0.5 は遊泳の深さ 1.0 より浅い
        let p = posture_of(1.5, 1.0, false, &TEST_WATER);
        assert_eq!(p, WaterPosture::Grounded);
        assert!(can_fire(p));
    }

    #[test]
    fn swimming_cannot_fire() {
        // 水深 1.2 は遊泳の深さ 1.0 以上、潜水の深さ 1.5 未満
        let p = posture_of(2.2, 1.0, false, &TEST_WATER);
        assert_eq!(p, WaterPosture::Swimming);
        assert!(!can_fire(p));
    }

    #[test]
    fn submerged_when_dive_and_deep_cannot_fire() {
        let p = posture_of(3.0, 1.0, true, &TEST_WATER);
        assert_eq!(p, WaterPosture::Submerged);
        assert!(!can_fire(p));
    }

    #[test]
    fn deep_without_dive_is_swimming() {
        let p = posture_of(3.0, 1.0, false, &TEST_WATER);
        assert_eq!(p, WaterPosture::Swimming);
    }

    #[test]
    fn dive_too_shallow_is_swimming() {
        // 水深 1.2 は潜水の深さ 1.5 未満
        let p = posture_of(2.2, 1.0, true, &TEST_WATER);
        assert_eq!(p, WaterPosture::Swimming);
    }

    #[test]
    fn drowns_when_breath_runs_out() {
        let mut s = BreathState::full(&TEST_BREATH);
        assert_eq!(s.remaining_ticks, 3);
        s = step_breath(s, WaterPosture::Submerged, &TEST_BREATH);
        assert_eq!((s.remaining_ticks, s.drowned), (2, false));
        s = step_breath(s, WaterPosture::Submerged, &TEST_BREATH);
        assert_eq!((s.remaining_ticks, s.drowned), (1, false));
        s = step_breath(s, WaterPosture::Submerged, &TEST_BREATH);
        assert_eq!((s.remaining_ticks, s.drowned), (0, true));
    }

    #[test]
    fn breath_recovers_up_to_max() {
        let mut s = BreathState {
            remaining_ticks: 1,
            drowned: false,
        };
        s = step_breath(s, WaterPosture::Grounded, &TEST_BREATH);
        assert_eq!(s.remaining_ticks, 2);
        s = step_breath(s, WaterPosture::Swimming, &TEST_BREATH);
        assert_eq!(s.remaining_ticks, 3);
        s = step_breath(s, WaterPosture::Dry, &TEST_BREATH);
        assert_eq!(s.remaining_ticks, 3);
    }

    #[test]
    fn drowned_stays_drowned() {
        let dead = BreathState {
            remaining_ticks: 0,
            drowned: true,
        };
        let s = step_breath(dead, WaterPosture::Dry, &TEST_BREATH);
        assert_eq!(s, dead);
    }

    #[test]
    fn deterministic_for_same_input() {
        let seq = [
            WaterPosture::Submerged,
            WaterPosture::Swimming,
            WaterPosture::Submerged,
            WaterPosture::Submerged,
        ];
        let run = || {
            let mut s = BreathState::full(&TEST_BREATH);
            let mut out = Vec::new();
            for p in seq {
                s = step_breath(s, p, &TEST_BREATH);
                out.push(s);
            }
            out
        };
        assert_eq!(run(), run());
    }
}
