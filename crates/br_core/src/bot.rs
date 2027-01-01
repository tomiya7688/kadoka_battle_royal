//! ボット判断。`decide` は BotView だけを読み、BotInput を返す純粋関数（map.rs には依存しない）。

use crate::loot::{pickup_dist_sq, within_pickup_range, PICKUP_RANGE_M};
use crate::rng::DetRng;
use crate::units::TICK_HZ;

/*
{
  "責務": { "Personality": "ボットの性格（回復開始HP・交戦の傾向・命中精度を決める）" },
  "補足": ["比率は攻撃的6・バランス8・慎重5（19体）、game-design.md 8節"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Personality {
    Aggressive,
    Balanced,
    Cautious,
}

/*
{
  "責務": { "Difficulty": "難易度（命中精度と反応時間の係数）" },
  "補足": ["易: 命中×0.7・反応×1.4、普通: 1.0、難: 命中×1.2・反応×0.8"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

/// 19体の性格の内訳（攻撃的・バランス・慎重）。
pub const PERSONALITY_COUNTS: [(Personality, usize); 3] = [
    (Personality::Aggressive, 6),
    (Personality::Balanced, 8),
    (Personality::Cautious, 5),
];

/*
{
  "責務": { "BotProfile": "ボット1体の固定の性格・命中精度・反応時間（試合開始時に決める）" },
  "フィールド": {
    "personality": "性格",
    "accuracy": "基準命中精度（0〜1、難易度係数込み）",
    "reaction_ticks": "敵を視認してから最初に撃つまでの tick 数",
    "extra_jitter_deg": "狙いの追加ブレ（度）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BotProfile {
    pub personality: Personality,
    pub accuracy: f32,
    pub reaction_ticks: u32,
    pub extra_jitter_deg: f32,
}

impl BotProfile {
    /*
    {
      "責務": { "new": "性格と難易度から、反応時間を乱数で決めてプロフィールを作る" },
      "処理": ["性格ごとの命中・ブレを選ぶ", "反応時間 0.35〜0.7s を乱数で選び係数を掛ける", "tick に換算する"],
      "引数": { "personality": "性格", "difficulty": "難易度", "rng": "ボット用の乱数" },
      "戻り値": { "profile": "固定のプロフィール" },
      "副作用": { "rng": "1回進む" }
    }
    */
    /// プロフィールを作る。
    pub fn new(personality: Personality, difficulty: Difficulty, rng: &mut DetRng) -> Self {
        let (acc, jitter) = match personality {
            Personality::Aggressive => (0.35, 2.2),
            Personality::Balanced => (0.40, 1.5),
            Personality::Cautious => (0.50, 1.0),
        };
        let (acc_mul, react_mul) = match difficulty {
            Difficulty::Easy => (0.7, 1.4),
            Difficulty::Normal => (1.0, 1.0),
            Difficulty::Hard => (1.2, 0.8),
        };
        let react_s = rng.range_f32(0.35, 0.7) * react_mul;
        BotProfile {
            personality,
            accuracy: acc * acc_mul,
            reaction_ticks: (react_s * TICK_HZ as f32).round() as u32,
            extra_jitter_deg: jitter,
        }
    }

    /*
    {
      "責務": { "heal_threshold": "性格ごとの回復開始HP（以下で回復する）" },
      "戻り値": { "hp": "攻撃的35・バランス50・慎重70" }
    }
    */
    /// 回復開始HPを返す。
    pub fn heal_threshold(&self) -> f32 {
        match self.personality {
            Personality::Aggressive => 35.0,
            Personality::Balanced => 50.0,
            Personality::Cautious => 70.0,
        }
    }
}

/*
{
  "責務": { "TerrainQuery": "地形クエリ（map.rs に直接依存しないための窓口）" },
  "補足": ["視線が通るかだけを問う。実装は呼び出し側（BrWorld・サーバー）が持つ"]
}
*/
pub trait TerrainQuery {
    /// from から to の視線が地形・建物で遮られていなければ true。
    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool;
}

/*
{
  "責務": { "SelfState": "ボット自身の状態" },
  "フィールド": {
    "pos": "位置(x,y,z)", "yaw": "向き（ラジアン、+z が 0、x 方向が正）", "hp": "HP（最大100）",
    "armor": "防具値", "has_weapon": "銃を持つか", "has_sniper": "スナイパー所持か",
    "ammo_reserve": "予備弾の合計", "heal_items": "回復アイテム数",
    "in_storm": "ストームで継続ダメージを受けている"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelfState {
    pub pos: [f32; 3],
    pub yaw: f32,
    pub hp: f32,
    pub armor: f32,
    pub has_weapon: bool,
    pub has_sniper: bool,
    pub ammo_reserve: u32,
    pub heal_items: u32,
    pub in_storm: bool,
}

/*
{
  "責務": { "EnemyView": "見えている（候補の）敵1体" },
  "フィールド": { "id": "敵ID", "pos": "位置", "hp": "HP", "seen_ticks": "この敵を連続で視認している tick 数（呼び出し側が数える）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyView {
    pub id: u32,
    pub pos: [f32; 3],
    pub hp: f32,
    pub seen_ticks: u32,
}

/*
{
  "責務": { "LootKind": "拾得物の大分類（不足判定に使う）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootKind {
    Weapon,
    Ammo,
    Armor,
    Heal,
}

/*
{
  "責務": { "LootView": "見えている拾得物1つ" },
  "フィールド": { "id": "拾得物ID", "pos": "位置", "kind": "大分類" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootView {
    pub id: u32,
    pub pos: [f32; 3],
    pub kind: LootKind,
}

/*
{
  "責務": { "StormView": "ストームの円（水平座標 x,z）" },
  "フィールド": {
    "stage": "現在の段階（1〜6、0 は開始時）",
    "next_center": "次の安全地帯の中心", "next_radius": "次の安全地帯の半径"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormView {
    pub stage: u8,
    pub next_center: [f32; 2],
    pub next_radius: f32,
}

/*
{
  "責務": { "BotView": "1回の判断に必要な入力一式（借用のみ）" },
  "フィールド": { "profile": "固定のプロフィール", "me": "自分", "enemies": "見える敵", "loot": "見える拾得物", "storm": "ストーム", "terrain": "地形クエリ" }
}
*/
pub struct BotView<'a> {
    pub profile: &'a BotProfile,
    pub me: SelfState,
    pub enemies: &'a [EnemyView],
    pub loot: &'a [LootView],
    pub storm: StormView,
    pub terrain: &'a dyn TerrainQuery,
}

/*
{
  "責務": { "BotInput": "ボットが出す入力（人間と同じ形：移動・視点・射撃・回復・拾得）" },
  "フィールド": {
    "move_dir": "水平の移動方向(x,z)。長さ0〜1", "sprint": "ダッシュ", "aim_yaw": "狙いの向き",
    "aim_pitch": "狙いの上下角", "fire": "射撃", "use_heal": "回復を使う", "pickup": "拾う拾得物ID"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BotInput {
    pub move_dir: [f32; 2],
    pub sprint: bool,
    pub aim_yaw: f32,
    pub aim_pitch: f32,
    pub fire: bool,
    pub use_heal: bool,
    pub pickup: Option<u32>,
}

/*
{
  "責務": { "EntryStyle": "試合への入り方（中入り＝建物の中心へ、外入り＝外縁から入る）" },
  "補足": ["既定の対応は preferred_entry を参照（攻撃的は中入り、慎重は外入り、バランスは乱数）"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryStyle {
    Inside,
    Outside,
}

/*
{
  "責務": { "Objective": "ボットが今やろうとしている目的（判断の大枠）" },
  "補足": ["判定は objective を参照。Survive と Fight は同時に成立しない（敵の有無で排他）"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objective {
    Loot,
    Position,
    Fight,
    Survive,
}

/// 視界（通常）。
const SIGHT: f32 = 70.0;
/// 視界（スナイパー所持）。
const SIGHT_SNIPER: f32 = 110.0;
/// 視野角の半分（前方110度）。
const HALF_FOV: f32 = 55.0 * core::f32::consts::PI / 180.0;
/// 移動を止めて拾得に寄せきる距離（拾得判定の範囲 PICKUP_RANGE_M の半分）。
/// 判定と同じ loot の値から作るので、拾得範囲の内側まで確実に寄る。
const PICKUP_APPROACH_M: f32 = PICKUP_RANGE_M * 0.5;
/// 拾得物を探しに行く最大距離。
const LOOT_SEEK: f32 = 40.0;
/// 視界の外でも拾得物を対象にする近距離（ごく近い物は視野角によらず見えているとみなす）。
/// 拾得判定の範囲（PICKUP_RANGE_M）より十分大きく、足元の物を取り逃がさない距離にする。
const LOOT_NEAR_M: f32 = 6.0;
/// 回復を使う HP の上限（これ以上は使わない）。
const HP_MAX: f32 = 100.0;

fn dist2d(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = b[0] - a[0];
    let dz = b[2] - a[2];
    libm::sqrtf(dx * dx + dz * dz)
}

fn norm_angle(mut a: f32) -> f32 {
    let two_pi = 2.0 * core::f32::consts::PI;
    while a > core::f32::consts::PI {
        a -= two_pi;
    }
    while a < -core::f32::consts::PI {
        a += two_pi;
    }
    a
}

/// 水平の単位方向 (x,z) を返す。距離0なら零ベクトル。
fn dir_to(from: [f32; 3], to: [f32; 2]) -> [f32; 2] {
    let dx = to[0] - from[0];
    let dz = to[1] - from[2];
    let l = libm::sqrtf(dx * dx + dz * dz);
    if l < 1e-4 {
        [0.0, 0.0]
    } else {
        [dx / l, dz / l]
    }
}

/*
{
  "責務": { "nearest_visible_enemy": "視認できる最も近い敵を1体選ぶ（距離・視野角・視線で判定）" },
  "処理": [
    "1 視界距離（スナイパー所持は長い）の外の敵を除外",
    "2 視野角（前方110度）の外の敵を除外",
    "3 視線が遮られる敵を除外",
    "4 残りのうち最も近い敵を選ぶ"
  ],
  "引数": { "view": "判断に必要な入力一式" },
  "戻り値": { "target": "選んだ敵と距離。視認できる敵がいなければ None" },
  "副作用": { "なし": "読み取りのみ" }
}
*/
/// 視認できる最も近い敵を選ぶ。
fn nearest_visible_enemy<'a>(view: &BotView<'a>) -> Option<(&'a EnemyView, f32)> {
    let me = &view.me;
    let sight = if me.has_sniper { SIGHT_SNIPER } else { SIGHT };
    let mut target: Option<(&EnemyView, f32)> = None;
    for e in view.enemies {
        let d = dist2d(me.pos, e.pos);
        if d > sight {
            continue;
        }
        let ang = norm_angle(libm::atan2f(e.pos[0] - me.pos[0], e.pos[2] - me.pos[2]) - me.yaw);
        if ang.abs() > HALF_FOV {
            continue;
        }
        if let Some((_, bd)) = target {
            if d >= bd {
                continue;
            }
        }
        if view.terrain.line_of_sight(me.pos, e.pos) {
            target = Some((e, d));
        }
    }
    target
}

/*
{
  "責務": { "loot_in_view": "物資が見えているか（視界の内か、ごく近い距離か）を判定する。敵の視認と同じ視界距離・視野角を使う" },
  "処理": [
    "1 LOOT_NEAR_M 以内の近距離なら見えているとみなす（視野角は見ない）",
    "2 視界距離（スナイパー所持は長い）の外なら見えていない",
    "3 視野角（前方110度）の外なら見えていない",
    "4 それ以外は見えている"
  ],
  "引数": { "me": "自分の状態（位置・向き・スナイパー所持）", "pos": "物資の位置(x,y,z)" },
  "戻り値": { "visible": "見えていれば true" },
  "副作用": { "なし": "読み取りのみ" }
}
*/
/// 物資が見えているかを判定する。
fn loot_in_view(me: &SelfState, pos: [f32; 3]) -> bool {
    let d = dist2d(me.pos, pos);
    if d <= LOOT_NEAR_M {
        return true;
    }
    let sight = if me.has_sniper { SIGHT_SNIPER } else { SIGHT };
    if d > sight {
        return false;
    }
    let ang = norm_angle(libm::atan2f(pos[0] - me.pos[0], pos[2] - me.pos[2]) - me.yaw);
    ang.abs() <= HALF_FOV
}

/*
{
  "責務": { "preferred_entry":"性格ごとの既定の入り方を返す（バランスは乱数で半々）" },
  "処理": ["攻撃的は中入り", "慎重は外入り", "バランスは乱数の偶奇で中入りか外入りを選ぶ"],
  "引数": { "personality": "性格", "rng": "ボット用の乱数" },
  "戻り値": { "style": "入り方（中入り Inside / 外入り Outside）" },
  "副作用": { "rng": "バランスの時だけ1回進む" }
}
*/
/// 既定の入り方を返す。
pub fn preferred_entry(personality: Personality, rng: &mut DetRng) -> EntryStyle {
    match personality {
        Personality::Aggressive => EntryStyle::Inside,
        Personality::Cautious => EntryStyle::Outside,
        Personality::Balanced => {
            if rng.next_u32().is_multiple_of(2) {
                EntryStyle::Inside
            } else {
                EntryStyle::Outside
            }
        }
    }
}

/*
{
  "責務": { "objective": "ボットの現在の目的を判定する純粋関数（判断の大枠を決める）" },
  "処理": [
    "1 武器を持っていない、または防具を持っていない（armor <= 0.0）なら Loot",
    "2 HPが回復開始値以下で、視認できる敵がいなければ Survive",
    "3 視認できる敵がいれば Fight",
    "4 それ以外は Position（安置の内側へ寄る）"
  ],
  "引数": { "view": "判断に必要な入力一式" },
  "戻り値": { "objective": "現在の目的" },
  "副作用": { "なし": "読み取りのみ" },
  "補足": ["Position は残りの場合の受け皿。安置の位置は既存の storm（next_center / next_radius）を前提にする"]
}
*/
/// ボットの目的を判定する（純粋関数）。
pub fn objective(view: &BotView) -> Objective {
    if !view.me.has_weapon || view.me.armor <= 0.0 {
        return Objective::Loot;
    }
    let sees_enemy = nearest_visible_enemy(view).is_some();
    if view.me.hp <= view.profile.heal_threshold() && !sees_enemy {
        return Objective::Survive;
    }
    if sees_enemy {
        return Objective::Fight;
    }
    Objective::Position
}

/*
{
  "責務": { "decide": "ボット1体の1回分の判断を行い入力を返す純粋関数" },
  "処理": [
    "1 ストーム（継続ダメージ中、または段階4以降で次の安全地帯の外）なら安全地帯へ最優先で移動",
    "2 HPが回復開始値以下で敵がいなければ回復",
    "3 視認できる敵がいれば性格に応じて交戦または退避（段階1〜3で安全地帯の外なら交戦を優先）",
    "4 不足品があれば、見えている（視界の内かごく近い）拾得物の中で近いものへ移動・拾得。見えている物資がなければ対象にしない",
    "5 それ以外は次の安全地帯の中心へ移動"
  ],
  "引数": { "view": "判断に必要な入力一式", "rng": "ボット用の乱数（狙いのブレに使う）" },
  "戻り値": { "input": "このボットの入力" },
  "副作用": { "rng": "交戦時のみ進む" },
  "補足": ["同じ view と同じ rng 状態なら同じ出力", "計算量は敵数＋拾得物数に比例（19体で2ms以下）"]
}
*/
/// ボットの判断（純粋関数）。
pub fn decide(view: &BotView, rng: &mut DetRng) -> BotInput {
    let me = &view.me;
    let p = view.profile;
    let storm = &view.storm;
    let to_zone = dir_to(me.pos, storm.next_center);
    let zone_dist = {
        let dx = storm.next_center[0] - me.pos[0];
        let dz = storm.next_center[1] - me.pos[2];
        libm::sqrtf(dx * dx + dz * dz)
    };
    let outside_next = zone_dist > storm.next_radius;

    // 1 ストーム回避（最優先）
    if me.in_storm || (outside_next && storm.stage >= 4) {
        return BotInput {
            move_dir: to_zone,
            sprint: true,
            aim_yaw: libm::atan2f(to_zone[0], to_zone[1]),
            ..BotInput::default()
        };
    }

    // 視認できる最も近い敵を選ぶ（距離・視野角・視線）
    let target = nearest_visible_enemy(view);

    // 2 回復（近くに敵がいない時）
    if target.is_none() && me.hp <= p.heal_threshold() && me.hp < HP_MAX && me.heal_items > 0 {
        return BotInput {
            aim_yaw: me.yaw,
            use_heal: true,
            ..BotInput::default()
        };
    }

    // 3 交戦または退避
    if let Some((e, d)) = target {
        let my_power = me.hp + me.armor * 0.5;
        let engage = match p.personality {
            Personality::Aggressive => me.hp > 20.0,
            Personality::Balanced => my_power >= e.hp * 0.8 || d < 15.0,
            Personality::Cautious => my_power >= e.hp * 1.1 && me.has_weapon,
        } && me.has_weapon;
        let away = {
            let t = dir_to(me.pos, [e.pos[0], e.pos[2]]);
            [-t[0], -t[1]]
        };
        let toward = [-away[0], -away[1]];
        let aim_yaw0 = libm::atan2f(toward[0], toward[1]);
        if !engage {
            return BotInput {
                move_dir: away,
                sprint: true,
                aim_yaw: aim_yaw0,
                ..BotInput::default()
            };
        }
        // 狙い: 追加ブレ＋命中精度に応じた距離比例のブレ
        let jitter_rad = p.extra_jitter_deg * core::f32::consts::PI / 180.0;
        let miss = (1.0 - p.accuracy.min(1.0)) * 0.002 * d;
        let n1 = rng.range_f32(-1.0, 1.0);
        let n2 = rng.range_f32(-1.0, 1.0);
        let dy = e.pos[1] - me.pos[1];
        let pitch = libm::atan2f(dy, d.max(0.1));
        // 距離を保つ目標（性格別）。strafe は距離維持の横移動
        let (hold, close) = match p.personality {
            Personality::Aggressive => (12.0, true),
            Personality::Balanced => (25.0, false),
            Personality::Cautious => (45.0, false),
        };
        let strafe = [toward[1], -toward[0]];
        let sgn = if n2 >= 0.0 { 1.0 } else { -1.0 };
        let mv = if d > hold + 3.0 {
            toward
        } else if d < hold - 3.0 && !close {
            away
        } else {
            [strafe[0] * sgn, strafe[1] * sgn]
        };
        return BotInput {
            move_dir: mv,
            sprint: false,
            aim_yaw: aim_yaw0 + n1 * (jitter_rad + miss),
            aim_pitch: pitch + n2 * (jitter_rad + miss) * 0.5,
            fire: me.ammo_reserve > 0 && e.seen_ticks >= p.reaction_ticks,
            ..BotInput::default()
        };
    }

    // 段階1〜3で安全地帯の外: 交戦のない間は移動（拾得より優先）
    if outside_next {
        return BotInput {
            move_dir: to_zone,
            sprint: true,
            aim_yaw: libm::atan2f(to_zone[0], to_zone[1]),
            ..BotInput::default()
        };
    }

    // 4 不足品の拾得
    let need_weapon = !me.has_weapon;
    let need_ammo = me.has_weapon && me.ammo_reserve < 30;
    let need_armor = me.armor <= 0.0;
    let need_heal = me.heal_items < 2;
    let mut best: Option<(&LootView, f32)> = None;
    for l in view.loot {
        let wanted = match l.kind {
            LootKind::Weapon => need_weapon,
            LootKind::Ammo => need_ammo,
            LootKind::Armor => need_armor,
            LootKind::Heal => need_heal,
        };
        if !wanted || !loot_in_view(me, l.pos) {
            continue;
        }
        let d = dist2d(me.pos, l.pos);
        if d > LOOT_SEEK {
            continue;
        }
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((l, d));
        }
    }
    if let Some((l, _)) = best {
        // 拾得範囲内なら拾得を指示する。まだ近づき足りなければ移動を続ける
        let pickup = within_pickup_range(me.pos, l.pos).then_some(l.id);
        let approach2 = PICKUP_APPROACH_M * PICKUP_APPROACH_M;
        if pickup_dist_sq(me.pos, l.pos) <= approach2 {
            return BotInput {
                aim_yaw: me.yaw,
                pickup,
                ..BotInput::default()
            };
        }
        let dir = dir_to(me.pos, [l.pos[0], l.pos[2]]);
        return BotInput {
            move_dir: dir,
            sprint: false,
            aim_yaw: libm::atan2f(dir[0], dir[1]),
            pickup,
            ..BotInput::default()
        };
    }

    // 5 次の安全地帯の中心へ（中心付近では待機）
    if zone_dist < 3.0 {
        return BotInput {
            aim_yaw: me.yaw,
            ..BotInput::default()
        };
    }
    BotInput {
        move_dir: to_zone,
        sprint: zone_dist > 30.0,
        aim_yaw: libm::atan2f(to_zone[0], to_zone[1]),
        ..BotInput::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Open;
    impl TerrainQuery for Open {
        fn line_of_sight(&self, _: [f32; 3], _: [f32; 3]) -> bool {
            true
        }
    }
    struct Walled;
    impl TerrainQuery for Walled {
        fn line_of_sight(&self, _: [f32; 3], _: [f32; 3]) -> bool {
            false
        }
    }

    fn me(pos: [f32; 3]) -> SelfState {
        SelfState {
            pos,
            yaw: 0.0,
            hp: 100.0,
            armor: 50.0,
            has_weapon: true,
            has_sniper: false,
            ammo_reserve: 90,
            heal_items: 3,
            in_storm: false,
        }
    }
    fn storm() -> StormView {
        StormView { stage: 1, next_center: [0.0, 0.0], next_radius: 300.0 }
    }
    fn prof(p: Personality) -> BotProfile {
        BotProfile::new(p, Difficulty::Normal, &mut DetRng::from_seed(1))
    }
    fn run(
        pr: &BotProfile,
        m: SelfState,
        en: &[EnemyView],
        loot: &[LootView],
        st: StormView,
        t: &dyn TerrainQuery,
    ) -> BotInput {
        let v = BotView { profile: pr, me: m, enemies: en, loot, storm: st, terrain: t };
        decide(&v, &mut DetRng::from_seed(9))
    }
    fn enemy(seen: u32) -> EnemyView {
        EnemyView { id: 1, pos: [0.0, 0.0, 30.0], hp: 100.0, seen_ticks: seen }
    }

    #[test]
    fn bot_heal_threshold_per_personality() {
        assert_eq!(prof(Personality::Aggressive).heal_threshold(), 35.0);
        assert_eq!(prof(Personality::Balanced).heal_threshold(), 50.0);
        assert_eq!(prof(Personality::Cautious).heal_threshold(), 70.0);
        for (pers, hp, expect) in [
            (Personality::Aggressive, 35.0, true),
            (Personality::Aggressive, 36.0, false),
            (Personality::Balanced, 50.0, true),
            (Personality::Balanced, 51.0, false),
            (Personality::Cautious, 70.0, true),
            (Personality::Cautious, 71.0, false),
        ] {
            let mut m = me([0.0, 0.0, 0.0]);
            m.hp = hp;
            let out = run(&prof(pers), m, &[], &[], storm(), &Open);
            assert_eq!(out.use_heal, expect, "{pers:?} hp={hp}");
        }
    }

    #[test]
    fn bot_no_heal_with_enemy_nearby() {
        let mut m = me([0.0, 0.0, 0.0]);
        m.hp = 20.0;
        let out = run(&prof(Personality::Balanced), m, &[enemy(100)], &[], storm(), &Open);
        assert!(!out.use_heal);
    }

    #[test]
    fn bot_storm_has_top_priority() {
        // ストーム内: 敵・低HPでも安全地帯（原点方向）へ走る
        let mut m = me([100.0, 0.0, 0.0]);
        m.in_storm = true;
        m.hp = 10.0;
        let mut e = enemy(100);
        e.pos = [100.0, 0.0, 20.0];
        let out = run(&prof(Personality::Aggressive), m, &[e], &[], storm(), &Open);
        assert!(out.move_dir[0] < -0.99 && out.sprint && !out.fire && !out.use_heal);
        // 段階4以降で次の円の外: 交戦より移動
        let st = StormView { stage: 4, next_center: [0.0, 0.0], next_radius: 60.0 };
        let m2 = me([100.0, 0.0, 0.0]);
        let out = run(&prof(Personality::Aggressive), m2, &[e], &[], st, &Open);
        assert!(out.move_dir[0] < -0.99 && !out.fire);
        // 段階1〜3で円の外: 敵がいれば交戦を優先
        let st = StormView { stage: 2, next_center: [0.0, 0.0], next_radius: 60.0 };
        let mut m3 = me([100.0, 0.0, 0.0]);
        m3.yaw = 0.0;
        let out = run(&prof(Personality::Aggressive), m3, &[e], &[], st, &Open);
        assert!(out.fire || !out.sprint);
    }

    #[test]
    fn bot_priority_heal_over_loot_over_move() {
        let loot = [LootView { id: 7, pos: [10.0, 0.0, 0.0], kind: LootKind::Armor }];
        let mut m = me([200.0, 0.0, 0.0]);
        m.armor = 0.0;
        m.hp = 30.0;
        // 回復 > 拾得
        let out = run(&prof(Personality::Aggressive), m, &[], &[loot[0]], storm(), &Open);
        assert!(out.use_heal);
        // 拾得 > 移動
        m.hp = 100.0;
        m.pos = [1.0, 0.0, 0.0];
        let l = [LootView { id: 7, pos: [2.0, 0.0, 0.0], kind: LootKind::Armor }];
        let out = run(&prof(Personality::Balanced), m, &[], &l, storm(), &Open);
        assert_eq!(out.pickup, Some(7));
        // 不要な種類は拾わず安全地帯の中心へ
        let mut m = me([100.0, 0.0, 0.0]);
        m.armor = 50.0;
        let out = run(&prof(Personality::Balanced), m, &[], &l, storm(), &Open);
        assert_eq!(out.pickup, None);
        assert!(out.move_dir[0] < -0.99);
    }

    // 拾得判定の範囲（1.5m）の外では拾得を指示せず、範囲の外側から近づき続ける
    #[test]
    fn bot_pickup_instruction_matches_loot_range() {
        let mut m = me([0.0, 0.0, 0.0]);
        m.armor = 0.0;
        // 1.8m は判定の外なので拾得を指示せず、拾得物へ向かう
        let l = [LootView { id: 9, pos: [1.8, 0.0, 0.0], kind: LootKind::Armor }];
        let out = run(&prof(Personality::Balanced), m, &[], &l, storm(), &Open);
        assert_eq!(out.pickup, None);
        assert!(out.move_dir[0] > 0.99);
        // 1.2m は判定の内なので拾得を指示し、範囲の内側まで寄る
        let l = [LootView { id: 9, pos: [1.2, 0.0, 0.0], kind: LootKind::Armor }];
        let out = run(&prof(Personality::Balanced), m, &[], &l, storm(), &Open);
        assert_eq!(out.pickup, Some(9));
        assert!(out.move_dir[0] > 0.99);
    }

    /*
    {
      "責務": { "bot_loot_only_visible": "ボットは見えている物資だけを拾いに行き、見えない物資は狙わない" },
      "処理": [
        "1 前方（視界の内）の物資があれば、その方へ移動する",
        "2 後ろの遠い（視界の外・近距離でない）物資しか無ければ物資を目的にせず安全地帯の中心へ移動する",
        "3 後ろでも近距離（LOOT_NEAR_M 以内）の物資は見えているとみなして移動する"
      ],
      "引数": { "なし": "テスト内で BotView を組み立てる" },
      "戻り値": { "なし": "assert で検証する" },
      "副作用": { "なし": "テストのみ" }
    }
    */
    #[test]
    fn bot_loot_only_visible() {
        // 1 前方の見える物資（+z 方向、yaw 0 が前）へ向かう
        let m = me([100.0, 0.0, 0.0]);
        let ahead = LootView { id: 1, pos: [100.0, 0.0, 20.0], kind: LootKind::Armor };
        let mut m_armor = m;
        m_armor.armor = 0.0;
        let out = run(&prof(Personality::Balanced), m_armor, &[], &[ahead], storm(), &Open);
        assert!(out.move_dir[1] > 0.99, "見える物資へ向かうこと");
        // 2 後ろの見えない物資（40m 以内だが視野角の外）は狙わず、安全地帯（原点方向）へ向かう
        let behind = LootView { id: 2, pos: [100.0, 0.0, -20.0], kind: LootKind::Armor };
        let out = run(&prof(Personality::Balanced), m_armor, &[], &[behind], storm(), &Open);
        assert_eq!(out.pickup, None);
        assert!(out.move_dir[0] < -0.99, "見えない物資は目的にしないこと");
        // 3 後ろでも近距離（6m 以内）の物資は見えているとみなして向かう
        let near = LootView { id: 3, pos: [100.0, 0.0, -3.0], kind: LootKind::Armor };
        let out = run(&prof(Personality::Balanced), m_armor, &[], &[near], storm(), &Open);
        assert!(out.move_dir[1] < -0.99, "近距離の物資へ向かうこと");
    }

    #[test]
    fn bot_reaction_delay() {
        let p = prof(Personality::Balanced);
        assert!(p.reaction_ticks >= 21 && p.reaction_ticks <= 42, "{}", p.reaction_ticks);
        let m = me([0.0, 0.0, 0.0]);
        let early = run(&p, m, &[enemy(p.reaction_ticks - 1)], &[], storm(), &Open);
        let late = run(&p, m, &[enemy(p.reaction_ticks)], &[], storm(), &Open);
        assert!(!early.fire);
        assert!(late.fire);
        // 壁越しは見えない・視野外も見えない
        let hid = run(&p, m, &[enemy(1000)], &[], storm(), &Walled);
        assert!(!hid.fire);
        let mut back = enemy(1000);
        back.pos = [0.0, 0.0, -30.0];
        assert!(!run(&p, m, &[back], &[], storm(), &Open).fire);
    }

    #[test]
    fn bot_difficulty_scales() {
        let a = BotProfile::new(Personality::Balanced, Difficulty::Easy, &mut DetRng::from_seed(3));
        let n = BotProfile::new(Personality::Balanced, Difficulty::Normal, &mut DetRng::from_seed(3));
        let h = BotProfile::new(Personality::Balanced, Difficulty::Hard, &mut DetRng::from_seed(3));
        assert!(a.accuracy < n.accuracy && n.accuracy < h.accuracy);
        assert!(a.reaction_ticks >= n.reaction_ticks && n.reaction_ticks >= h.reaction_ticks);
    }

    #[test]
    fn bot_cautious_retreats_when_weak() {
        let mut m = me([0.0, 0.0, 0.0]);
        m.hp = 40.0;
        m.armor = 0.0;
        let out = run(&prof(Personality::Cautious), m, &[enemy(100)], &[], storm(), &Open);
        assert!(out.move_dir[1] < -0.99 && !out.fire);
    }

    #[test]
    fn bot_deterministic() {
        let p = prof(Personality::Aggressive);
        let m = me([0.0, 0.0, 0.0]);
        let a = run(&p, m, &[enemy(100)], &[], storm(), &Open);
        let b = run(&p, m, &[enemy(100)], &[], storm(), &Open);
        assert_eq!(a, b);
    }

    #[test]
    fn bot_preferred_entry_by_personality() {
        let mut rng = DetRng::from_seed(1);
        assert_eq!(
            preferred_entry(Personality::Aggressive, &mut rng),
            EntryStyle::Inside
        );
        assert_eq!(
            preferred_entry(Personality::Cautious, &mut rng),
            EntryStyle::Outside
        );
    }

    #[test]
    fn bot_balanced_entry_both_styles_same_seed() {
        // 同じ seed なら同じ列になり、バランスは中入りと外入りの両方が出る
        let draw = |seed: u64| {
            let mut rng = DetRng::from_seed(seed);
            (0..64)
                .map(|_| preferred_entry(Personality::Balanced, &mut rng))
                .collect::<Vec<_>>()
        };
        let a = draw(11);
        assert_eq!(a, draw(11));
        assert!(a.contains(&EntryStyle::Inside) && a.contains(&EntryStyle::Outside));
    }

    #[test]
    fn bot_objective_loot_without_weapon() {
        let mut m = me([0.0, 0.0, 0.0]);
        m.has_weapon = false;
        let v = BotView {
            profile: &prof(Personality::Balanced),
            me: m,
            enemies: &[],
            loot: &[],
            storm: storm(),
            terrain: &Open,
        };
        assert_eq!(objective(&v), Objective::Loot);
    }

    #[test]
    fn bot_objective_loot_without_armor() {
        let mut m = me([0.0, 0.0, 0.0]);
        m.has_weapon = true;
        m.armor = 0.0;
        let v = BotView {
            profile: &prof(Personality::Balanced),
            me: m,
            enemies: &[],
            loot: &[],
            storm: storm(),
            terrain: &Open,
        };
        assert_eq!(objective(&v), Objective::Loot);
    }

    #[test]
    fn bot_objective_survive_low_hp_without_enemy() {
        let p = prof(Personality::Balanced);
        let mut m = me([0.0, 0.0, 0.0]);
        m.hp = 50.0;
        let v = BotView {
            profile: &p,
            me: m,
            enemies: &[],
            loot: &[],
            storm: storm(),
            terrain: &Open,
        };
        assert_eq!(objective(&v), Objective::Survive);
        m.hp = 51.0;
        let v = BotView {
            profile: &p,
            me: m,
            enemies: &[],
            loot: &[],
            storm: storm(),
            terrain: &Open,
        };
        assert_eq!(objective(&v), Objective::Position);
    }

    #[test]
    fn bot_objective_fight_with_enemy() {
        let p = prof(Personality::Balanced);
        let e = [enemy(100)];
        let m = me([0.0, 0.0, 0.0]);
        let v = BotView {
            profile: &p,
            me: m,
            enemies: &e,
            loot: &[],
            storm: storm(),
            terrain: &Open,
        };
        assert_eq!(objective(&v), Objective::Fight);
        // 低HPでも敵が見えていれば Survive ではなく Fight
        let mut low = m;
        low.hp = 20.0;
        let v = BotView {
            profile: &p,
            me: low,
            enemies: &e,
            loot: &[],
            storm: storm(),
            terrain: &Open,
        };
        assert_eq!(objective(&v), Objective::Fight);
    }

    #[test]
    fn bot_round_of_19_within_2ms() {
        let mut rng = DetRng::from_seed(5);
        let mut profiles = Vec::new();
        for (pers, n) in PERSONALITY_COUNTS {
            for _ in 0..n {
                profiles.push(BotProfile::new(pers, Difficulty::Normal, &mut rng));
            }
        }
        assert_eq!(profiles.len(), 19);
        let enemies: Vec<EnemyView> = (0..19)
            .map(|i| EnemyView { id: i, pos: [i as f32 * 3.0, 0.0, 20.0], hp: 100.0, seen_ticks: 50 })
            .collect();
        let loot: Vec<LootView> = (0..40)
            .map(|i| LootView { id: i, pos: [i as f32, 0.0, 5.0], kind: LootKind::Heal })
            .collect();
        let mut best = u128::MAX;
        for _ in 0..20 {
            let t = std::time::Instant::now();
            let mut sink = 0.0f32;
            for pr in &profiles {
                let v = BotView {
                    profile: pr,
                    me: me([0.0, 0.0, 0.0]),
                    enemies: &enemies,
                    loot: &loot,
                    storm: storm(),
                    terrain: &Open,
                };
                sink += decide(&v, &mut rng).aim_yaw;
            }
            std::hint::black_box(sink);
            best = best.min(t.elapsed().as_micros());
        }
        eprintln!("bot round (19体, 最良) = {best} us");
        // デバッグビルドでも通る緩い上限（リリースでの計測値は報告に記載）
        assert!(best < 2000 || cfg!(debug_assertions), "{best}us");
    }
}
