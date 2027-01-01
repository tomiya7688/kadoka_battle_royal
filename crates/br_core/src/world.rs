//! ワールド（1試合）の権威シミュレーション（W3-1）。
//! 入力・ボット判断・移動・弾道・ダメージ・ストーム・拾得・勝敗を 1 tick ずつ進める。
//! 乱数は DetRng だけを使い、HashMap の反復順や時刻は使わない。同じ seed と同じ入力列なら state_hash が一致する。

use crate::ballistics::{ray_cylinder, Cylinder, Ray};
use crate::bot::{
    decide, BotInput, BotProfile, BotView, Difficulty, EnemyView, LootKind, LootView, Personality,
    SelfState, StormView, TerrainQuery, PERSONALITY_COUNTS,
};
use crate::collision::{cylinder_collision, terrain_height};
use crate::config::GameConfig;
use crate::damage::{apply_damage, hit_damage, HitZone};
use crate::loot::{
    can_pick_up, generate_loot, AmmoKind, ArmorKind, BuildingSpots, BuildingTier as LootTier,
    HealKind, ItemKind, LootItem, WeaponKind as LootWeapon,
};
use crate::map::{self, Aabb, BuildingTier as MapTier, LootSpotKind, Map, MapKind};
use crate::match_state::{Elimination, MatchError, MatchPhase, MatchState};
use crate::movement::{
    self, MoveInput, MoveMode, MoveState, MoveWorld, Vec3, PLAYER_HEIGHT, PLAYER_RADIUS,
};
use crate::rng::DetRng;
use crate::storm::{StormPlan, StormState, STORM_STAGES};
use crate::units::{TICK_HZ, TICK_SECONDS};
use crate::weapons::{self, Aim, WeaponKind};

/// 降下を始める高さ（足元からの m）。W3-1 の暫定値。
const DROP_HEIGHT: f32 = 150.0;
/// 視線・弾道の判定間隔（m）。
const SAMPLE_STEP: f32 = 2.0;
/// 目の高さ（足元からの m）。
const EYE_HEIGHT: f32 = 1.5;
/// この高さより上に当たったら頭として扱う（足元からの m）。
const HEAD_ZONE_Y: f32 = 1.4;
/// ボットの判断周期（tick）。ボットごとに位相をずらして負荷を均す。
const DECIDE_PERIOD: u64 = 6;
/// ボットに見せる拾得物の距離（m）。
const LOOT_VIEW_RANGE: f32 = 60.0;
/// 視界（通常、m）。bot.rs の値と揃える。
const SIGHT: f32 = 70.0;
/// 視界（スナイパー所持、m）。bot.rs の値と揃える。
const SIGHT_SNIPER: f32 = 110.0;
/// 環状道路の固定の車を、障害物の円柱として見たときの半径（m）。未確定の既定値。
pub const RING_CAR_RADIUS: f32 = 1.5;
/// 環状道路の固定の車の高さ（m）。未確定の既定値。
pub const RING_CAR_HEIGHT: f32 = 1.5;
/// 武器の並び（添字）。弾薬と回復の添字も同じ並び（loot の ALL の順）に揃える。
const WEAPON_ORDER: [WeaponKind; 4] = [
    WeaponKind::Pistol,
    WeaponKind::AssaultRifle,
    WeaponKind::Shotgun,
    WeaponKind::Sniper,
];

/*
{
  "責務": { "PlayerInput": "1人分の1 tick の入力（人間の入力とボット判断の共通の形）" },
  "フィールド": {
    "id": "プレイヤーID",
    "move_dir": "水平の移動方向（ワールドの x, z）。長さ0〜1",
    "sprint": "ダッシュ", "jump": "ジャンプ", "crouch": "しゃがみ", "open_chute": "手動で開傘",
    "aim_yaw": "向き（ラジアン、x 方向が正）", "aim_pitch": "上下角（ラジアン、上が正）",
    "fire": "射撃", "use_heal": "回復を使う", "pickup": "拾う拾得物のID（無ければ None）"
  },
  "補足": ["人間の入力が無い tick はボットの直前の判断を使う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerInput {
    /// プレイヤーID。
    pub id: u32,
    /// 水平の移動方向（ワールドの x, z）。
    pub move_dir: [f32; 2],
    /// ダッシュ。
    pub sprint: bool,
    /// ジャンプ。
    pub jump: bool,
    /// しゃがみ。
    pub crouch: bool,
    /// 手動で開傘。
    pub open_chute: bool,
    /// 向き（ラジアン）。
    pub aim_yaw: f32,
    /// 上下角（ラジアン）。
    pub aim_pitch: f32,
    /// 射撃。
    pub fire: bool,
    /// 回復を使う。
    pub use_heal: bool,
    /// 拾う拾得物の ID。
    pub pickup: Option<u32>,
}

impl PlayerInput {
    /*
    {
      "責務": { "from_bot": "ボットの判断を共通の入力の形に変える" },
      "引数": { "id": "プレイヤーID", "input": "ボットの判断" },
      "戻り値": { "input": "同じ内容の入力" },
      "補足": ["ボットは跳躍・しゃがみ・開傘を使わない"]
    }
    */
    /// ボットの判断を共通の入力に変換する。
    pub fn from_bot(id: u32, input: BotInput) -> Self {
        Self {
            id,
            move_dir: input.move_dir,
            sprint: input.sprint,
            jump: false,
            crouch: false,
            open_chute: false,
            aim_yaw: input.aim_yaw,
            aim_pitch: input.aim_pitch,
            fire: input.fire,
            use_heal: input.use_heal,
            pickup: input.pickup,
        }
    }
}

/*
{
  "責務": { "Player": "試合中の1人のプレイヤーの状態（移動・体力・所持品・射撃の計時）" },
  "フィールド": {
    "id": "プレイヤーID", "mv": "移動の状態", "hp": "HP", "armor": "防具値",
    "aim_yaw": "向き", "aim_pitch": "上下角", "alive": "生存（脱落していない）",
    "dealt": "与えたダメージの合計", "owned": "武器を持っているか（WEAPON_ORDER の添字）",
    "mags": "弾倉の弾数（添字は WEAPON_ORDER）", "reserve": "予備弾（添字は WEAPON_ORDER）",
    "active": "構えている武器の添字", "fire_cooldown": "次に撃てるまでの残り tick",
    "reload_left": "装填の残り tick（0 で装填していない）", "heals": "回復アイテムの数（HealKind::ALL の順）",
    "profile": "ボットの性格（人間は None）", "last_bot": "ボットの直前の判断",
    "fatal": "致命傷の原因と撃破者（HP が 0 以下になった時に一度だけ入る）", "disconnected": "切断された（以後の入力とボット判断を受けない）"
  }
}
*/
#[derive(Debug, Clone)]
struct Player {
    /// プレイヤーID。
    id: u32,
    /// 移動の状態。
    mv: MoveState,
    /// HP。
    hp: f32,
    /// 防具値。
    armor: f32,
    /// 向き（ラジアン）。
    aim_yaw: f32,
    /// 上下角（ラジアン）。
    aim_pitch: f32,
    /// 生存（脱落していない）。
    alive: bool,
    /// 与えたダメージの合計。
    dealt: f32,
    /// 武器を持っているか（WEAPON_ORDER の添字）。
    owned: [bool; 4],
    /// 弾倉の弾数（WEAPON_ORDER の添字）。
    mags: [u32; 4],
    /// 予備弾（WEAPON_ORDER の添字）。
    reserve: [u32; 4],
    /// 構えている武器の添字。
    active: Option<usize>,
    /// 次に撃てるまでの残り tick。
    fire_cooldown: u32,
    /// 装填の残り tick（0 で装填していない）。
    reload_left: u32,
    /// 回復アイテムの数（HealKind::ALL の順）。
    heals: [u32; 4],
    /// ボットの性格（人間は None）。
    profile: Option<BotProfile>,
    /// ボットの直前の判断。
    last_bot: BotInput,
    /// 致命傷の原因と撃破者（HP が 0 以下になった時に一度だけ入る）。
    fatal: Option<(EliminationCause, Option<u32>)>,
    /// 切断された（以後の入力とボット判断を受けない）。
    disconnected: bool,
}

impl Player {
    /*
    {
      "責務": { "new": "スポーン位置と HP を与えて、何も持たない新しいプレイヤーを作る" },
      "引数": { "id": "プレイヤーID", "pos": "スポーン位置（x, y, z）", "max_hp": "最大HP", "profile": "ボットの性格（人間は None）" },
      "戻り値": { "player": "降下中の生存プレイヤー" }
    }
    */
    /// 降下中の新しいプレイヤーを作る。
    fn new(id: u32, pos: [f32; 3], max_hp: f32, profile: Option<BotProfile>) -> Self {
        Self {
            id,
            mv: MoveState::new_freefall(Vec3 {
                x: pos[0],
                y: pos[1],
                z: pos[2],
            }),
            hp: max_hp,
            armor: 0.0,
            aim_yaw: 0.0,
            aim_pitch: 0.0,
            alive: true,
            dealt: 0.0,
            owned: [false; 4],
            mags: [0; 4],
            reserve: [0; 4],
            active: None,
            fire_cooldown: 0,
            reload_left: 0,
            heals: [0; 4],
            profile,
            last_bot: BotInput::default(),
            fatal: None,
            disconnected: false,
        }
    }
}

/*
{
  "責務": { "World": "1試合の全状態を持ち、1 tick ずつ権威的に進める" },
  "フィールド": {
    "seed": "試合のシード", "map": "マップ", "storm": "ストームの計画", "walls": "建物の壁の箱",
    "trunks": "木と岩の円柱", "players": "プレイヤー（ID の昇順）", "seen": "視認の連続 tick（[i*n+j]）",
    "loot": "残っている拾得物", "matching": "試合の段階・順位・勝者", "tick": "現在の tick",
    "storm_start": "ストーム開始の tick（降下中は None）", "rng": "射撃の拡散に使う乱数",
    "max_hp": "最大HP", "heal_hp": "回復量（HealKind::ALL の順）", "armor_durability": "防具の耐久（ArmorKind::ALL の順）"
  }
}
*/
pub struct World {
    /// 試合のシード。
    seed: u64,
    /// マップ。
    map: Map,
    /// ストームの計画。
    storm: StormPlan,
    /// 建物の壁の箱。
    walls: Vec<Aabb>,
    /// 木と岩の円柱。
    trunks: Vec<Cylinder>,
    /// プレイヤー（ID の昇順）。
    players: Vec<Player>,
    /// 視認の連続 tick（[i*n+j]、i が見る側）。
    seen: Vec<u32>,
    /// 残っている拾得物。
    loot: Vec<LootItem>,
    /// 試合の段階・順位・勝者。
    matching: MatchState,
    /// 現在の tick。
    tick: u64,
    /// ストーム開始の tick（降下中は None）。
    storm_start: Option<u64>,
    /// 射撃の拡散に使う乱数。
    rng: DetRng,
    /// 最大HP。
    max_hp: f32,
    /// 回復量（HealKind::ALL の順）。
    heal_hp: [f32; 4],
    /// 防具の耐久（ArmorKind::ALL の順）。
    armor_durability: [f32; 2],
    /// 前回の take_events 以降に起きたイベント。
    events: Vec<WorldEvent>,
}

/*
{
  "責務": { "SelfView": "自分の状態の読み出し結果（HUD・ミニマップに渡す値）" },
  "フィールド": {
    "alive": "生存しているか", "hp": "HP", "max_hp": "最大HP", "armor": "防具値", "max_armor": "防具の最大値",
    "weapon": "構えている武器（未所持は None）", "ammo_mag": "弾倉の弾数", "ammo_reserve": "予備弾",
    "pos": "足元の位置（x, y, z）", "yaw": "向き（ラジアン）", "pitch": "上下角（ラジアン）"
  }
}
*/
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SelfView {
    /// 生存しているか。
    pub alive: bool,
    /// HP。
    pub hp: f32,
    /// 最大HP。
    pub max_hp: f32,
    /// 防具値。
    pub armor: f32,
    /// 防具の最大値。
    pub max_armor: f32,
    /// 構えている武器（未所持は None）。
    pub weapon: Option<WeaponKind>,
    /// 弾倉の弾数。
    pub ammo_mag: u32,
    /// 予備弾。
    pub ammo_reserve: u32,
    /// 足元の位置（x, y, z）。
    pub pos: [f32; 3],
    /// 向き（ラジアン）。
    pub yaw: f32,
    /// 上下角（ラジアン）。
    pub pitch: f32,
}

/*
{
  "責務": { "StormInfo": "ストームの読み出し結果（現在の円・次の円・次の縮小までの秒数）" },
  "フィールド": {
    "stage": "現在の段階（1〜6）", "center": "現在の円の中心（x, z）", "radius": "現在の円の半径",
    "next_center": "次の円の中心（x, z）。終了後は現在の円", "next_radius": "次の円の半径",
    "next_shrink_s": "次の縮小が始まるまでの秒数（終了後は 0）", "damage_per_s": "円の外のダメージ（HP/s）"
  }
}
*/
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StormInfo {
    /// 現在の段階（1〜6）。
    pub stage: u8,
    /// 現在の円の中心（x, z）。
    pub center: [f32; 2],
    /// 現在の円の半径。
    pub radius: f32,
    /// 次の円の中心（x, z）。
    pub next_center: [f32; 2],
    /// 次の円の半径。
    pub next_radius: f32,
    /// 次の縮小が始まるまでの秒数。
    pub next_shrink_s: f32,
    /// 円の外のダメージ（HP/s）。
    pub damage_per_s: f32,
}

/*
{
  "責務": { "OtherView": "見えている他者の読み出し結果" },
  "フィールド": { "id": "プレイヤーID", "pos": "足元の位置（x, y, z）", "hp": "HP" },
  "補足": ["見えていない者は含めない"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OtherView {
    /// プレイヤーID。
    pub id: u32,
    /// 足元の位置（x, y, z）。
    pub pos: [f32; 3],
    /// HP。
    pub hp: f32,
}

/*
{
  "責務": { "LootSpotView": "残っている拾得物の読み出し結果（スポット位置とアイテムID）" },
  "フィールド": { "id": "拾得物の番号", "item_id": "固定のアイテムID", "position": "位置（x, y, z）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootSpotView {
    /// 拾得物の番号。
    pub id: u32,
    /// 固定のアイテムID。
    pub item_id: &'static str,
    /// 位置（x, y, z）。
    pub position: [f32; 3],
}

/*
{
  "責務": { "EliminationCause": "脱落の原因（武器・ストーム・落下・切断）" },
  "バリアント": {
    "Weapon": "武器の弾で HP が尽きた（武器の種類つき）",
    "Storm": "ストームの外で HP が尽きた",
    "Fall": "着地の衝撃で HP が尽きた（設計書の原因に無いため追加。KillEvent では撃破者なしとして送る）",
    "Disconnect": "切断により脱落した（試合中に抜けた人）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EliminationCause {
    /// 武器の弾で HP が尽きた（武器の種類つき）。
    Weapon(WeaponKind),
    /// ストームの外で HP が尽きた。
    Storm,
    /// 着地の衝撃で HP が尽きた。
    Fall,
    /// 切断により脱落した。
    Disconnect,
}

/*
{
  "責務": { "WorldEvent": "tick の中で起きた出来事（撃破・被弾・拾得）を呼び出し側へ渡す" },
  "バリアント": {
    "Hit": "弾が当たった（shooter が target に damage の HP 損失を与えた。zone は当たった部位、weapon は撃った武器、dir は射手から被弾者へ向かう水平方向の向き）",
    "Eliminated": "脱落した（killer は武器による脱落の撃破者。武器以外の原因では None。cause は原因）",
    "Picked": "拾得物を拾った（item_id は固定のアイテムID、pickup_id は拾得物の番号、contents は中身）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorldEvent {
    /// 弾が当たった。
    Hit {
        /// 射撃者の ID。
        shooter: u32,
        /// 当てられた者の ID。
        target: u32,
        /// 与えた HP 損失。
        damage: f32,
        /// 当たった部位（頭・胴・手足）。
        zone: HitZone,
        /// 撃った武器。
        weapon: WeaponKind,
        /// 射手から被弾者へ向かう水平方向の向き（ラジアン、+z が 0、x 方向が正）。hit_yaw で求める。
        dir: f32,
    },
    /// 脱落した。
    Eliminated {
        /// 脱落した者の ID。
        victim: u32,
        /// 武器による脱落の撃破者（直近に当てた者）。武器以外の原因では None。
        killer: Option<u32>,
        /// 脱落の原因。
        cause: EliminationCause,
    },
    /// 拾得物を拾った。
    Picked {
        /// 拾った者の ID。
        player: u32,
        /// 固定のアイテムID。
        item_id: &'static str,
        /// 拾得物の番号（LootItem の id）。
        pickup_id: u32,
        /// 拾得物の中身。
        contents: ItemKind,
    },
}

/*
{
  "責務": { "SightQuery": "ボットの視線判定を World に委ねる窓口（decide に渡す）" },
  "フィールド": { "world": "判定に使う試合の状態" }
}
*/
struct SightQuery<'a> {
    /// 判定に使う試合の状態。
    world: &'a World,
}

impl TerrainQuery for SightQuery<'_> {
    /*
    {
      "責務": { "line_of_sight": "from から to まで地形・建物・木・岩に遮られていなければ true" },
      "引数": { "from": "始点（x, y, z）", "to": "終点（x, y, z）" },
      "戻り値": { "visible": "見通せれば true" }
    }
    */
    /// 視線が通るかを返す。
    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        !self.world.segment_blocked(from, to)
    }
}

/*
{
  "責務": { "WorldMove": "移動の地形・衝突の問い合わせをマップに委ねる" },
  "フィールド": { "map": "地形と建物・木・岩を持つマップ" }
}
*/
struct WorldMove<'a> {
    /// 地形と建物・木・岩を持つマップ。
    map: &'a Map,
}

impl MoveWorld for WorldMove<'_> {
    /*
    {
      "責務": { "ground_height": "水平位置の地面の高さを返す" },
      "引数": { "x": "x 座標（m）", "z": "z 座標（m）" },
      "戻り値": { "height": "地面の高さ（m）" }
    }
    */
    /// 水平位置 (x, z) の地面の高さ（m）を返す。
    fn ground_height(&self, x: f32, z: f32) -> f32 {
        terrain_height(self.map, x, z)
    }

    /*
    {
      "責務": { "blocked": "円柱が建物・木・岩・地形に重なるかを返す" },
      "引数": { "x": "足元の x", "y": "足元の y", "z": "足元の z", "r": "半径", "h": "高さ" },
      "戻り値": { "blocked": "重なれば true" }
    }
    */
    /// 足元 (x, y, z)、半径 r、高さ h の円柱が障害物と重なるかを返す。
    fn blocked(&self, x: f32, y: f32, z: f32, r: f32, h: f32) -> bool {
        cylinder_collision(self.map, x, y, z, r, h).is_some()
    }
}

impl World {
    /*
    {
      "責務": { "new": "シードと参加者 ID から、島の降下前の1試合を作る" },
      "処理": ["new_with_kind を MapKind::Island で呼ぶ（既存の島の試合と同じ結果）"],
      "引数": { "seed": "試合のシード", "players": "参加者の ID の列" },
      "戻り値": { "world": "降下段階の試合", "error": "参加者が不正なら MatchError" },
      "副作用": { "なし": "乱数は派生させた DetRng だけを使う" }
    }
    */
    /// シードと参加者 ID から、島の降下前の1試合を作る。
    pub fn new(seed: u64, players: &[u32]) -> Result<Self, MatchError> {
        Self::new_with_kind(seed, MapKind::Island, players)
    }

    /*
    {
      "責務": { "new_with_kind": "シードと地形の種類と参加者 ID から、降下前の1試合を作る" },
      "処理": [
        "MatchState を作り、待機から降下へ遷移する（人数0・ID重複は Err）",
        "シードと種類からマップを生成し、建物・屋外のスポットを集めて拾得物を配置する（環状道路の武器は屋外のスポット）",
        "環状道路の車を円柱の障害物として足す（島は車なし）",
        "ID の昇順に、性格つきのボットと陸地のスポーン位置を割り当てる（全員ボット）",
        "ストームの計画と、武器・防具・回復の数値を GameConfig から取る"
      ],
      "引数": { "seed": "試合のシード", "kind": "地形の種類", "players": "参加者の ID の列" },
      "戻り値": { "world": "降下段階の試合", "error": "参加者が不正なら MatchError" },
      "副作用": { "なし": "乱数は派生させた DetRng だけを使う" },
      "補足": ["同じ seed と kind なら、オフラインとオンラインの初期拾得物は同じになる（initial_loot_for と同じ入口）"]
    }
    */
    /// シードと地形の種類と参加者 ID から、降下前の1試合を作る。
    pub fn new_with_kind(seed: u64, kind: MapKind, players: &[u32]) -> Result<Self, MatchError> {
        let mut matching = MatchState::new(players)?;
        matching.transition(MatchPhase::Descent)?;

        let mut ids: Vec<u32> = players.to_vec();
        ids.sort_unstable();
        let cfg = GameConfig::default();
        let map = map::generate_kind(seed, kind);

        let loot = initial_loot_for(seed, &map);

        let mut walls = Vec::new();
        for b in &map.buildings {
            walls.extend_from_slice(&b.walls());
        }
        let mut trunks = Vec::with_capacity(map.trees.len() + map.rocks.len());
        for t in &map.trees {
            trunks.push(Cylinder {
                center_x: t.x,
                center_z: t.z,
                radius: t.radius,
                y_min: t.base,
                y_max: t.base + t.height,
            });
        }
        for r in &map.rocks {
            trunks.push(Cylinder {
                center_x: r.x,
                center_z: r.z,
                radius: r.radius,
                y_min: r.base,
                y_max: r.base + r.height,
            });
        }

        // 環状道路の車は、地面の高さの上に立つ円柱の障害物として足す
        if let Some(ring) = &map.ring {
            for &(x, z) in &ring.cars {
                let base = map.height_at(x, z);
                trunks.push(Cylinder {
                    center_x: x,
                    center_z: z,
                    radius: RING_CAR_RADIUS,
                    y_min: base,
                    y_max: base + RING_CAR_HEIGHT,
                });
            }
        }

        let mut spawn_rng = DetRng::from_seed(seed).split("spawn");
        let mut profile_rng = DetRng::from_seed(seed).split("profile");
        let max_hp = cfg.player.max_hp;
        let mut players_vec = Vec::with_capacity(ids.len());
        for (k, &id) in ids.iter().enumerate() {
            let profile = BotProfile::new(personality_for(k), Difficulty::Normal, &mut profile_rng);
            let pos = pick_spawn(&map, &mut spawn_rng);
            players_vec.push(Player::new(id, pos, max_hp, Some(profile)));
        }
        let n = players_vec.len();

        Ok(Self {
            seed,
            map,
            storm: StormPlan::new(seed),
            walls,
            trunks,
            players: players_vec,
            seen: vec![0; n * n],
            loot,
            matching,
            tick: 0,
            storm_start: None,
            rng: DetRng::from_seed(seed).split("shot"),
            max_hp,
            heal_hp: [0, 1, 2, 3].map(|k| cfg.heal_items[k].hp_restore),
            armor_durability: cfg.armors.map(|a| a.durability),
            events: Vec::new(),
        })
    }

    /*
    {
      "責務": { "step": "全員の入力（人間またはボット）で試合を 1 tick 進める" },
      "処理": [
        "結果段階なら tick だけ進めて戻る",
        "ボットのうち今 tick に判断する者（位相をずらした周期）の視認を更新して判断する",
        "人間の入力を優先し、無ければボットの直前の判断を使う",
        "回復と拾得、移動（着地ダメージ含む）、降下の終わり、射撃・装填、ストームのダメージ、脱落と勝敗の順に進める"
      ],
      "引数": { "inputs": "人間の入力の列（ID で指定。無い人はボット）" },
      "副作用": { "状態": "全員の位置・体力・弾・拾得物・試合段階が変わる" },
      "補足": ["同じ seed と同じ入力列なら、結果は常に同じ"]
    }
    */
    /// 全員の入力で試合を 1 tick 進める。
    pub fn step(&mut self, inputs: &[PlayerInput]) {
        if self.matching.phase() == MatchPhase::Result {
            self.tick += 1;
            return;
        }
        let n = self.players.len();

        // 切断された人の入力は無視する（脱落済みの人に入力を与えない）
        let inputs: Vec<PlayerInput> = inputs
            .iter()
            .copied()
            .filter(|x| !self.players.iter().any(|p| p.id == x.id && p.disconnected))
            .collect();

        // 今 tick に判断するボットを決める（生存・人間でない・切断でない・周期の位相が合う者）
        let deciding: Vec<usize> = (0..n)
            .filter(|&i| {
                let p = &self.players[i];
                p.profile.is_some()
                    && p.alive
                    && !p.disconnected
                    && !inputs.iter().any(|x| x.id == p.id)
                    && (self.tick + i as u64).is_multiple_of(DECIDE_PERIOD)
            })
            .collect();
        self.update_sight(&deciding);
        for &i in &deciding {
            let b = self.decide_for(i);
            self.players[i].last_bot = b;
        }

        // 人間の入力を優先し、無ければボットの直前の判断を使う
        let cmds: Vec<PlayerInput> = self
            .players
            .iter()
            .map(|p| match inputs.iter().find(|x| x.id == p.id) {
                Some(x) => *x,
                None => PlayerInput::from_bot(p.id, p.last_bot),
            })
            .collect();

        for (i, cmd) in cmds.iter().enumerate() {
            if self.players[i].alive {
                self.apply_aim_and_items(i, cmd);
            }
        }
        self.move_players(&cmds);
        self.check_landed();
        self.fire_players(&cmds);
        self.apply_storm();
        self.eliminate_dead();
        self.tick += 1;
    }

    /*
    {
      "責務": { "state_hash": "試合の状態を要約した 64bit のハッシュを返す" },
      "処理": ["tick・段階・勝者・ストーム開始を FNV-1a で畳み込む", "プレイヤーを ID 順に、拾得物を残り順に畳み込む"],
      "戻り値": { "hash": "状態の要約（同じ状態なら同じ値）" },
      "補足": ["浮動小数はビット列で畳み込む", "HashMap を使わないので反復順に依存しない"]
    }
    */
    /// 試合の状態を要約した 64bit のハッシュを返す。
    pub fn state_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        fold(&mut h, self.tick);
        fold(&mut h, phase_code(self.matching.phase()));
        fold(&mut h, self.matching.winner().map_or(u64::MAX, u64::from));
        fold(&mut h, self.storm_start.unwrap_or(u64::MAX));
        for p in &self.players {
            fold(&mut h, u64::from(p.id));
            fold_f(&mut h, p.mv.pos.x);
            fold_f(&mut h, p.mv.pos.y);
            fold_f(&mut h, p.mv.pos.z);
            fold_f(&mut h, p.mv.vel_y);
            fold(&mut h, mode_code(p.mv.mode));
            fold_f(&mut h, p.hp);
            fold_f(&mut h, p.armor);
            fold_f(&mut h, p.aim_yaw);
            fold_f(&mut h, p.aim_pitch);
            fold(&mut h, u64::from(p.alive));
            fold_f(&mut h, p.dealt);
            for v in p.owned.iter().map(|&b| u64::from(b)) {
                fold(&mut h, v);
            }
            for v in p.mags.iter().chain(p.reserve.iter()).chain(p.heals.iter()) {
                fold(&mut h, u64::from(*v));
            }
            fold(&mut h, p.active.map_or(0, |a| a as u64 + 1));
            fold(&mut h, u64::from(p.fire_cooldown));
            fold(&mut h, u64::from(p.reload_left));
        }
        for it in &self.loot {
            fold(&mut h, u64::from(it.id));
            fold_f(&mut h, it.position[0]);
            fold_f(&mut h, it.position[1]);
            fold_f(&mut h, it.position[2]);
        }
        for &s in &self.seen {
            fold(&mut h, u64::from(s));
        }
        h
    }

    /*
    {
      "責務": { "tick": "現在の tick 数を返す" },
      "戻り値": { "tick": "開始からの tick 数" }
    }
    */
    /// 現在の tick 数を返す。
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /*
    {
      "責務": { "phase": "試合の段階を返す" },
      "戻り値": { "phase": "待機・降下・探索・結果のどれか" }
    }
    */
    /// 試合の段階を返す。
    pub fn phase(&self) -> MatchPhase {
        self.matching.phase()
    }

    /*
    {
      "責務": { "winner": "優勝者の ID を返す" },
      "戻り値": { "winner": "優勝者の ID。未確定なら None" }
    }
    */
    /// 優勝者の ID を返す（未確定なら None）。
    pub fn winner(&self) -> Option<u32> {
        self.matching.winner()
    }

    /*
    {
      "責務": { "alive_count": "生存者の人数を返す" },
      "戻り値": { "count": "生存者数" }
    }
    */
    /// 生存者の人数を返す。
    pub fn alive_count(&self) -> usize {
        self.matching.alive_count()
    }

    /*
    {
      "責務": { "rank_of": "指定した ID の確定した順位を返す（読み出し専用）" },
      "引数": { "player": "順位を知りたいプレイヤーの ID" },
      "戻り値": { "rank": "確定している順位（1 が優勝）。未確定なら None" },
      "副作用": { "なし": "状態は変えない（MatchState::rank_of を読むだけ）" }
    }
    */
    /// 指定した ID の確定した順位を返す（未確定なら None）。
    pub fn rank_of(&self, player: u32) -> Option<u32> {
        self.matching.rank_of(player)
    }

    /*
    {
      "責務": { "self_view": "指定した ID の自分の状態を返す（読み出し専用）" },
      "引数": { "viewer": "プレイヤーID" },
      "戻り値": { "view": "自分の状態。その ID の参加者が無ければ None" },
      "副作用": { "なし": "状態は変えない" },
      "補足": ["防具の最大値は防具の耐久の最大（防具の種類は持たないため）", "予備弾・弾倉は構えている武器のもの（未所持は 0）"]
    }
    */
    /// 指定した ID の自分の状態を返す。
    pub fn self_view(&self, viewer: u32) -> Option<SelfView> {
        let p = self.players.iter().find(|p| p.id == viewer)?;
        let max_armor = self
            .armor_durability
            .iter()
            .copied()
            .fold(0.0_f32, f32::max);
        Some(SelfView {
            alive: p.alive,
            hp: p.hp,
            max_hp: self.max_hp,
            armor: p.armor,
            max_armor,
            weapon: p.active.map(|a| WEAPON_ORDER[a]),
            ammo_mag: p.active.map_or(0, |a| p.mags[a]),
            ammo_reserve: p.active.map_or(0, |a| p.reserve[a]),
            pos: pos_arr(p),
            yaw: p.aim_yaw,
            pitch: p.aim_pitch,
        })
    }

    /*
    {
      "責務": { "storm_view": "ストームの現在の円・次の円・次の縮小までの秒数を返す" },
      "処理": ["現在の状態を storm_now で求める", "次の円が無ければ現在の円を次の円とする", "次の縮小までの秒数は storm_next_shrink_s で求める"],
      "戻り値": { "view": "ストームの読み出し結果" },
      "副作用": { "なし": "状態は変えない" }
    }
    */
    /// ストームの現在の円・次の円・次の縮小までの秒数を返す。
    pub fn storm_view(&self) -> StormInfo {
        let st = self.storm_now();
        let elapsed = match self.storm_start {
            Some(s) => self.tick.saturating_sub(s) as f32 * TICK_SECONDS,
            None => 0.0,
        };
        let next = st.target.unwrap_or(st.circle);
        StormInfo {
            stage: st.stage,
            center: [st.circle.x, st.circle.z],
            radius: st.circle.radius,
            next_center: [next.x, next.z],
            next_radius: next.radius,
            next_shrink_s: storm_next_shrink_s(elapsed),
            damage_per_s: st.damage_per_s,
        }
    }

    /*
    {
      "責務": { "others_view": "指定した ID から見えている他者の一覧を返す" },
      "処理": ["viewer の添字を探す（無ければ空）", "自分以外の各参加者について can_see で見えるかを調べ、見えるものだけ集める"],
      "引数": { "viewer": "見る側のプレイヤーID" },
      "戻り値": { "others": "見えている他者の一覧（ID の昇順）" },
      "副作用": { "なし": "状態は変えない（視線は can_see で都度求める）" }
    }
    */
    /// 指定した ID から見えている他者の一覧を返す。
    pub fn others_view(&self, viewer: u32) -> Vec<OtherView> {
        let Some(i) = self.players.iter().position(|p| p.id == viewer) else {
            return Vec::new();
        };
        self.players
            .iter()
            .enumerate()
            .filter(|&(j, _)| j != i && self.can_see(i, j))
            .map(|(_, e)| OtherView {
                id: e.id,
                pos: pos_arr(e),
                hp: e.hp,
            })
            .collect()
    }

    /*
    {
      "責務": { "loot_view": "残っている拾得物の一覧（スポット位置とアイテムID）を返す" },
      "戻り値": { "items": "残っている拾得物の一覧（配置の順）" },
      "副作用": { "なし": "状態は変えない" }
    }
    */
    /// 残っている拾得物の一覧を返す。
    pub fn loot_view(&self) -> Vec<LootSpotView> {
        self.loot
            .iter()
            .map(|it| LootSpotView {
                id: it.id,
                item_id: it.kind.id(),
                position: it.position,
            })
            .collect()
    }

    /*
    {
      "責務": { "take_events": "前回の呼び出し以降に溜まったイベントを取り出す" },
      "処理": ["溜めていた一覧を取り出し、内部の一覧を空にする"],
      "戻り値": { "events": "起きた順のイベント" },
      "副作用": { "状態": "イベントの一覧が空になる" }
    }
    */
    /// 前回以降のイベントを取り出す。
    pub fn take_events(&mut self) -> Vec<WorldEvent> {
        std::mem::take(&mut self.events)
    }

    /*
    {
      "責務": { "segment_blocked": "始点から終点までを1点ずつ調べ、遮るものがあれば true" },
      "処理": ["長さを SAMPLE_STEP で割って区間数を決め、両端を除いた各点を point_blocked で調べる"],
      "引数": { "a": "始点（x, y, z）", "b": "終点（x, y, z）" },
      "戻り値": { "blocked": "遮られていれば true" }
    }
    */
    /// 線分 a-b を遮るものがあるかを返す。
    fn segment_blocked(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        let len = libm::sqrtf(dx * dx + dy * dy + dz * dz);
        if len <= SAMPLE_STEP {
            return false;
        }
        let steps = libm::ceilf(len / SAMPLE_STEP) as u32;
        for k in 1..steps {
            let t = k as f32 / steps as f32;
            if self.point_blocked(a[0] + dx * t, a[1] + dy * t, a[2] + dz * t) {
                return true;
            }
        }
        false
    }

    /*
    {
      "責務": { "point_blocked": "1点が地面の下、建物の壁の中、木・岩の中のいずれかなら true" },
      "引数": { "x": "x 座標", "y": "高さ", "z": "z 座標" },
      "戻り値": { "blocked": "遮られていれば true" }
    }
    */
    /// 1点が地形・建物・木・岩に遮られているかを返す。
    fn point_blocked(&self, x: f32, y: f32, z: f32) -> bool {
        if y < terrain_height(&self.map, x, z) {
            return true;
        }
        let in_wall = self.walls.iter().any(|w| {
            x >= w.min_x && x <= w.max_x && z >= w.min_z && z <= w.max_z && y >= w.y0 && y <= w.y1
        });
        if in_wall {
            return true;
        }
        self.trunks.iter().any(|c| {
            let (dx, dz) = (x - c.center_x, z - c.center_z);
            dx * dx + dz * dz <= c.radius * c.radius && y >= c.y_min && y <= c.y_max
        })
    }

    /*
    {
      "責務": { "storm_now": "現在の tick のストームの状態を返す" },
      "処理": ["ストーム開始からの経過秒を求め、StormPlan から状態を得る", "降下中は開始時刻として扱う"],
      "戻り値": { "state": "ストームの状態" }
    }
    */
    /// 現在の tick のストームの状態を返す。
    fn storm_now(&self) -> StormState {
        let t = match self.storm_start {
            Some(s) => self.tick.saturating_sub(s) as f32 * TICK_SECONDS,
            None => 0.0,
        };
        self.storm.state_at(t)
    }

    /*
    {
      "責務": { "can_see": "プレイヤー i からプレイヤー j が見えるかを返す" },
      "処理": ["相手が生存し HP があるか見る", "水平距離が視界（スナイパー所持なら長い）以内か見る", "目の高さ同士の線分が遮られていないか見る"],
      "引数": { "i": "見る側の添字", "j": "見られる側の添字" },
      "戻り値": { "visible": "見えれば true" }
    }
    */
    /// プレイヤー i からプレイヤー j が見えるかを返す。
    fn can_see(&self, i: usize, j: usize) -> bool {
        let (a, b) = (&self.players[i], &self.players[j]);
        if !b.alive || b.hp <= 0.0 {
            return false;
        }
        let range = if a.owned[weapon_index(WeaponKind::Sniper)] {
            SIGHT_SNIPER
        } else {
            SIGHT
        };
        if hdist(pos_arr(a), pos_arr(b)) > range {
            return false;
        }
        !self.segment_blocked(eye(a), eye(b))
    }

    /*
    {
      "責務": { "update_sight": "今 tick に判断するボットの視認の連続 tick を更新する" },
      "処理": ["判断するボットごとに、他の全員について見えるかを調べる", "見えれば連続数を増やし、見えなければ 0 にする"],
      "引数": { "deciding": "今 tick に判断するボットの添字" },
      "副作用": { "seen": "視認の連続 tick が変わる" }
    }
    */
    /// 判断するボットの視認の連続 tick を更新する。
    fn update_sight(&mut self, deciding: &[usize]) {
        let n = self.players.len();
        let mut updates: Vec<(usize, bool)> = Vec::new();
        for &i in deciding {
            for j in 0..n {
                if i != j {
                    updates.push((i * n + j, self.can_see(i, j)));
                }
            }
        }
        for (k, visible) in updates {
            self.seen[k] = if visible {
                self.seen[k].saturating_add(1)
            } else {
                0
            };
        }
    }

    /*
    {
      "責務": { "decision_seed": "ボットの判断に使う乱数のシードを tick と ID から決める" },
      "引数": { "i": "ボットの添字" },
      "戻り値": { "seed": "判断用のシード" },
      "補足": ["状態を持たないので、同じ試合・同じ tick・同じ ID なら同じ値になる"]
    }
    */
    /// ボットの判断に使う乱数のシードを tick と ID から決める。
    fn decision_seed(&self, i: usize) -> u64 {
        let id = u64::from(self.players[i].id);
        self.seed
            ^ self.tick.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ id.wrapping_mul(0xBF58_476D_1CE4_E5B9)
    }

    /*
    {
      "責務": { "decide_for": "ボット i の1回分の判断を bot::decide で求める" },
      "処理": [
        "自分の状態・見えている敵（視認の連続 tick 付き）・近くの拾得物・ストームを BotView にまとめる",
        "視線判定は SightQuery に委ねる",
        "判断用の乱数は decision_seed から作る"
      ],
      "引数": { "i": "ボットの添字" },
      "戻り値": { "input": "ボットの入力（プロフィールが無ければ既定値）" },
      "副作用": { "なし": "状態は変えない" }
    }
    */
    /// ボット i の1回分の判断を求める。
    fn decide_for(&self, i: usize) -> BotInput {
        let p = &self.players[i];
        let Some(profile) = p.profile.as_ref() else {
            return BotInput::default();
        };
        let n = self.players.len();
        let storm = self.storm_now();
        let pos = pos_arr(p);

        let enemies: Vec<EnemyView> = self
            .players
            .iter()
            .enumerate()
            .filter(|(j, e)| *j != i && e.alive && e.hp > 0.0 && self.seen[i * n + *j] > 0)
            .map(|(j, e)| EnemyView {
                id: e.id,
                pos: pos_arr(e),
                hp: e.hp,
                seen_ticks: self.seen[i * n + j],
            })
            .collect();

        let loot: Vec<LootView> = self
            .loot
            .iter()
            .filter(|it| hdist(pos, it.position) <= LOOT_VIEW_RANGE)
            .map(|it| LootView {
                id: it.id,
                pos: it.position,
                kind: loot_kind(it.kind),
            })
            .collect();

        let active_reserve = p.active.map_or(0, |a| p.reserve[a]);
        let me = SelfState {
            pos,
            yaw: p.aim_yaw,
            hp: p.hp,
            armor: p.armor,
            has_weapon: p.active.is_some(),
            has_sniper: p.owned[weapon_index(WeaponKind::Sniper)],
            ammo_mag: p.active.map_or(0, |a| p.mags[a]),
            ammo_reserve: active_reserve,
            heal_items: p.heals.iter().sum(),
            in_storm: storm.is_outside(p.mv.pos.x, p.mv.pos.z),
        };
        let next = storm.target.unwrap_or(storm.circle);
        let storm_view = StormView {
            stage: storm.stage,
            next_center: [next.x, next.z],
            next_radius: next.radius,
        };
        let sight = SightQuery { world: self };
        let view = BotView {
            profile,
            me,
            enemies: &enemies,
            loot: &loot,
            storm: storm_view,
            terrain: &sight,
        };
        let mut rng = DetRng::from_seed(self.decision_seed(i));
        decide(&view, &mut rng)
    }

    /*
    {
      "責務": { "apply_aim_and_items": "向きを更新し、回復と拾得を行う" },
      "処理": ["向きは有限の値だけ受け入れる", "回復は HP が最大未満で持っている時だけ使う", "拾得は範囲内なら try_pickup に任せる"],
      "引数": { "i": "プレイヤーの添字", "cmd": "そのプレイヤーの入力" },
      "副作用": { "player": "向き・HP・所持品が変わる" }
    }
    */
    /// 向きを更新し、回復と拾得を行う。
    fn apply_aim_and_items(&mut self, i: usize, cmd: &PlayerInput) {
        let max = self.max_hp;
        let heal = self.heal_hp;
        {
            let p = &mut self.players[i];
            p.aim_yaw = finite(cmd.aim_yaw);
            p.aim_pitch = finite(cmd.aim_pitch);
            if cmd.use_heal && p.hp < max {
                if let Some(k) = (0..4).find(|&k| p.heals[k] > 0) {
                    p.heals[k] -= 1;
                    p.hp = (p.hp + heal[k]).min(max);
                }
            }
        }
        if let Some(item_id) = cmd.pickup {
            self.try_pickup(i, item_id);
        }
    }

    /*
    {
      "責務": { "try_pickup": "範囲内の拾得物を拾い、拾えたら残り物から外す" },
      "処理": ["ID の拾得物を探す", "拾得の範囲を can_pick_up で調べる", "give が成功したら残り物から取り除く"],
      "引数": { "i": "拾うプレイヤーの添字", "item_id": "拾得物の ID" },
      "副作用": { "loot": "拾えたら取り除かれる", "player": "所持品が変わる" }
    }
    */
    /// 範囲内の拾得物を拾い、拾えたら残り物から外す。
    fn try_pickup(&mut self, i: usize, item_id: u32) {
        let pos = pos_arr(&self.players[i]);
        let Some(idx) = self.loot.iter().position(|it| it.id == item_id) else {
            return;
        };
        if !can_pick_up(pos, &self.loot[idx]) {
            return;
        }
        let kind = self.loot[idx].kind;
        if self.give(i, kind) {
            self.loot.remove(idx);
            self.events.push(WorldEvent::Picked {
                player: self.players[i].id,
                item_id: kind.id(),
                pickup_id: item_id,
                contents: kind,
            });
        }
    }

    /*
    {
      "責務": { "give": "拾得物の中身をプレイヤーの所持品に入れる" },
      "処理": [
        "武器は未所持なら持って構える（既に持っていれば失敗）",
        "弾薬は予備弾に加え、回復は個数を増やす",
        "防具は耐久の大きい方を装着する"
      ],
      "引数": { "i": "プレイヤーの添字", "kind": "拾得物の中身" },
      "戻り値": { "ok": "拾えたら true" },
      "補足": ["武器枠の上限は W3-1 では持たず、拾った武器を構える"]
    }
    */
    /// 拾得物の中身をプレイヤーの所持品に入れる。
    fn give(&mut self, i: usize, kind: ItemKind) -> bool {
        let durability = self.armor_durability;
        let p = &mut self.players[i];
        match kind {
            ItemKind::Weapon(w) => {
                let a = weapon_index(to_weapon(w));
                if p.owned[a] {
                    return false;
                }
                p.owned[a] = true;
                p.mags[a] = weapons::spec(WEAPON_ORDER[a]).magazine;
                p.active = Some(a);
                true
            }
            ItemKind::Ammo { kind: ammo, amount } => {
                let a = index_of(&AmmoKind::ALL, ammo);
                p.reserve[a] = p.reserve[a].saturating_add(amount);
                true
            }
            ItemKind::Heal(h) => {
                let k = index_of(&HealKind::ALL, h);
                p.heals[k] = p.heals[k].saturating_add(1);
                true
            }
            ItemKind::Armor(a) => {
                let k = index_of(&ArmorKind::ALL, a);
                p.armor = p.armor.max(durability[k]);
                true
            }
        }
    }

    /*
    {
      "責務": { "move_players": "生存者を入力どおりに移動させ、着地ダメージを与える" },
      "処理": [
        "入力の世界方向を、向き（yaw）基準の前後左右に直す",
        "movement::step で移動し、着地ダメージがあれば HP から引く"
      ],
      "引数": { "cmds": "全員の入力（添字はプレイヤーと同じ）" },
      "副作用": { "players": "位置・速度・HP が変わる" }
    }
    */
    /// 生存者を入力どおりに移動させ、着地ダメージを与える。
    fn move_players(&mut self, cmds: &[PlayerInput]) {
        let map = &self.map;
        for (p, c) in self.players.iter_mut().zip(cmds.iter().copied()) {
            if !p.alive {
                continue;
            }
            let (sy, cy) = (libm::sinf(c.aim_yaw), libm::cosf(c.aim_yaw));
            let (dx, dz) = (c.move_dir[0], c.move_dir[1]);
            // 前方は (sin yaw, cos yaw)、右方は (cos yaw, -sin yaw)。世界方向をこの基底に分解する
            let input = MoveInput {
                move_x: dx * cy - dz * sy,
                move_z: dx * sy + dz * cy,
                yaw: c.aim_yaw,
                dash: c.sprint,
                jump: c.jump,
                crouch: c.crouch,
                open_chute: c.open_chute,
            };
            let res = movement::step(&mut p.mv, &input, &WorldMove { map }, TICK_SECONDS);
            if res.landing_damage > 0.0 {
                p.hp -= res.landing_damage;
                record_fatal(p, EliminationCause::Fall, None);
            }
        }
    }

    /*
    {
      "責務": { "check_landed": "全員が着地したら降下を終えて探索に入り、ストームを始める" },
      "処理": ["降下段階で、生存者が全員接地していれば探索へ遷移する", "遷移したら今の tick をストーム開始とする"],
      "副作用": { "matching": "段階が探索になる", "storm_start": "開始 tick が入る" }
    }
    */
    /// 全員が着地したら探索へ遷移し、ストームを始める。
    fn check_landed(&mut self) {
        if self.matching.phase() != MatchPhase::Descent {
            return;
        }
        let all_grounded = self
            .players
            .iter()
            .filter(|p| p.alive)
            .all(|p| p.mv.mode == MoveMode::Grounded);
        if all_grounded && self.matching.transition(MatchPhase::Exploring).is_ok() {
            self.storm_start = Some(self.tick);
        }
    }

    /*
    {
      "責務": { "fire_players": "全員の射撃・装填の計時を進め、撃つ者の弾を発射する" },
      "処理": [
        "撃てる間隔と装填の残りを1 tick 減らす",
        "弾倉が空で予備があれば装填を始める（装填完了時に弾を移す）",
        "射撃の入力があり、撃てる状態なら shoot を呼ぶ"
      ],
      "引数": { "cmds": "全員の入力" },
      "副作用": { "players": "弾・計時が変わる", "seen": "なし" }
    }
    */
    /// 全員の射撃・装填の計時を進め、撃つ者の弾を発射する。
    fn fire_players(&mut self, cmds: &[PlayerInput]) {
        for (i, cmd) in cmds.iter().enumerate() {
            {
                let p = &mut self.players[i];
                p.fire_cooldown = p.fire_cooldown.saturating_sub(1);
                if p.reload_left > 0 {
                    p.reload_left -= 1;
                    if p.reload_left == 0 {
                        if let Some(a) = p.active {
                            let magazine = weapons::spec(WEAPON_ORDER[a]).magazine;
                            let take = magazine.saturating_sub(p.mags[a]).min(p.reserve[a]);
                            p.mags[a] += take;
                            p.reserve[a] -= take;
                        }
                    }
                }
            }
            let p = &self.players[i];
            let Some(a) = p.active else {
                continue;
            };
            if p.alive && p.hp > 0.0 && p.mags[a] == 0 && p.reserve[a] > 0 && p.reload_left == 0 {
                let secs = weapons::spec(WEAPON_ORDER[a]).reload_s;
                self.players[i].reload_left = secs_to_ticks(secs);
            }
            let p = &self.players[i];
            if !(p.alive && p.hp > 0.0 && cmd.fire) {
                continue;
            }
            if p.fire_cooldown > 0 || p.reload_left > 0 || p.mags[a] == 0 {
                continue;
            }
            self.shoot(i, a, cmd);
        }
    }

    /*
    {
      "責務": { "shoot": "プレイヤー i が構えた武器で1発撃つ（散弾は弾丸ごとに拡散）" },
      "処理": [
        "弾倉を1つ減らし、連射間隔を設定する",
        "基準の向きに武器の拡散を加えて、弾丸の数だけ apply_pellet を呼ぶ"
      ],
      "引数": { "i": "射撃者の添字", "a": "構えた武器の添字", "cmd": "射撃者の入力（向き）" },
      "副作用": { "players": "弾・連射の計時が変わる", "rng": "拡散で進む" }
    }
    */
    /// プレイヤー i が構えた武器で1発撃つ。
    fn shoot(&mut self, i: usize, a: usize, cmd: &PlayerInput) {
        let w = WEAPON_ORDER[a];
        let spec = weapons::spec(w);
        let aim = if w == WeaponKind::Sniper {
            Aim::Ads
        } else {
            Aim::Hip
        };
        let spread = weapons::spread_deg(w, aim);
        let base = aim_dir(finite(cmd.aim_yaw), finite(cmd.aim_pitch));
        let origin = {
            let p = &mut self.players[i];
            p.mags[a] -= 1;
            p.fire_cooldown = secs_to_ticks(spec.fire_interval_s);
            [p.mv.pos.x, p.mv.pos.y + EYE_HEIGHT, p.mv.pos.z]
        };
        for _ in 0..spec.pellets {
            let dir = weapons::perturb_direction(base, spread, &mut self.rng);
            self.apply_pellet(i, w, origin, dir, spec.range_m);
        }
    }

    /*
    {
      "責務": { "apply_pellet": "弾丸1発の当たりを求め、部位と距離に応じたダメージを与える" },
      "処理": [
        "生存者の胴の円柱との交差を調べ、最も近い敵を選ぶ",
        "途中に地形・建物・木・岩があれば外れ",
        "当たった高さで頭か胴かを決め、hit_damage と apply_damage で HP と防具を減らす",
        "与えたダメージを射撃者の合計に足す"
      ],
      "引数": { "shooter": "射撃者の添字", "w": "武器", "origin": "発射位置", "dir": "弾丸の向き（単位ベクトル）", "range": "射程（m）" },
      "副作用": { "players": "敵の HP・防具と射撃者の与ダメージが変わる" }
    }
    */
    /// 弾丸1発の当たりを求め、部位と距離に応じたダメージを与える。
    fn apply_pellet(
        &mut self,
        shooter: usize,
        w: WeaponKind,
        origin: [f32; 3],
        dir: [f32; 3],
        range: f32,
    ) {
        let ray = Ray::new(origin, dir);
        let mut best: Option<(usize, f32)> = None;
        for (j, e) in self.players.iter().enumerate() {
            if j == shooter || !e.alive || e.hp <= 0.0 {
                continue;
            }
            let cyl = Cylinder {
                center_x: e.mv.pos.x,
                center_z: e.mv.pos.z,
                radius: PLAYER_RADIUS,
                y_min: e.mv.pos.y,
                y_max: e.mv.pos.y + PLAYER_HEIGHT,
            };
            if let Some(d) = ray_cylinder(&ray, &cyl, range) {
                if best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((j, d));
                }
            }
        }
        let Some((j, d)) = best else {
            return;
        };
        let hit = ray.at(d);
        if self.segment_blocked(origin, hit) {
            return;
        }
        let target_y = self.players[j].mv.pos.y;
        let zone = if hit[1] - target_y > HEAD_ZONE_Y {
            HitZone::Head
        } else {
            HitZone::Body
        };
        let amount = hit_damage(w, d, zone);
        let dir = Self::hit_yaw(self.players[shooter].mv.pos, self.players[j].mv.pos);
        let (hp, armor) = (self.players[j].hp, self.players[j].armor);
        let out = apply_damage(hp, armor, amount);
        self.players[j].hp = out.hp;
        self.players[j].armor = out.armor;
        self.players[shooter].dealt += out.hp_loss;
        let shooter_id = self.players[shooter].id;
        record_fatal(
            &mut self.players[j],
            EliminationCause::Weapon(w),
            Some(shooter_id),
        );
        self.events.push(WorldEvent::Hit {
            shooter: shooter_id,
            target: self.players[j].id,
            damage: out.hp_loss,
            zone,
            weapon: w,
            dir,
        });
    }

    /*
    {
      "責務": { "hit_yaw": "射手から被弾者へ向かう水平方向の向きを、yaw と同じ規則（+z が 0、x 方向が正）でラジアンにする" },
      "処理": ["水平の差 (to.x - from.x, to.z - from.z) の atan2 を返す（y は使わない）"],
      "引数": { "from": "射手の足元位置", "to": "被弾者の足元位置" },
      "戻り値": { "yaw": "向き（ラジアン、-π〜π）" },
      "補足": ["同じ位置のときは atan2(0, 0) の 0 を返す", "絶対の向き（世界座標）で、被弾者の向きには依らない"]
    }
    */
    /// 射手から被弾者へ向かう水平方向の向きを求める。
    fn hit_yaw(from: Vec3, to: Vec3) -> f32 {
        libm::atan2f(to.x - from.x, to.z - from.z)
    }

    /*
    {
      "責務": { "apply_storm": "ストームの外にいる生存者の HP を、段階のダメージ分だけ減らす" },
      "処理": ["探索段階でなければ何もしない", "現在の円の外にいる生存者に、毎秒ダメージ × 1 tick を与える"],
      "副作用": { "players": "HP が減る（防具は通さない）" }
    }
    */
    /// ストームの外にいる生存者の HP を減らす。
    fn apply_storm(&mut self) {
        if self.matching.phase() != MatchPhase::Exploring {
            return;
        }
        let st = self.storm_now();
        let per_tick = st.damage_per_s * TICK_SECONDS;
        for p in self.players.iter_mut().filter(|p| p.alive) {
            if st.is_outside(p.mv.pos.x, p.mv.pos.z) {
                p.hp -= per_tick;
                record_fatal(p, EliminationCause::Storm, None);
            }
        }
    }

    /*
    {
      "責務": { "eliminate_dead": "脱落すべき者（HP が尽きた者・切断された者）を脱落させ、順位と勝敗を確定させる" },
      "処理": [
        "探索段階でなければ何もしない（降下中の死亡・切断は探索に入ってから扱う）",
        "切断者は、まだ試合の生存者として登録されていれば原因=切断・撃破者なしとして集める",
        "HP が 0 以下の生存者は、致命傷の原因（fatal）を使って集める（撃破者は武器の時だけ）",
        "集めた者を Eliminated として積み、MatchState::eliminate に渡す"
      ],
      "副作用": { "players": "脱落者は alive が false になる", "events": "Eliminated が積まれる", "matching": "順位と勝者が確定する" },
      "補足": ["HP が 0 以下なのに fatal が無い時は想定外なので、ストーム扱いにする"]
    }
    */
    /// 脱落すべき者を脱落させ、順位と勝敗を確定させる。
    fn eliminate_dead(&mut self) {
        if self.matching.phase() != MatchPhase::Exploring {
            return;
        }
        let mut list: Vec<Elimination> = Vec::new();
        for p in self.players.iter_mut() {
            let cause = if p.disconnected {
                // 生存者として登録されていなければ、脱落済みなので何もしない
                if !self.matching.is_alive(p.id) {
                    continue;
                }
                Some((EliminationCause::Disconnect, None))
            } else if p.alive && p.hp <= 0.0 {
                Some(p.fatal.unwrap_or((EliminationCause::Storm, None)))
            } else {
                None
            };
            let Some((cause, killer)) = cause else {
                continue;
            };
            p.alive = false;
            list.push(Elimination {
                player: p.id,
                damage_dealt: p.dealt as u32,
            });
            self.events.push(WorldEvent::Eliminated {
                victim: p.id,
                killer,
                cause,
            });
        }
        if list.is_empty() {
            return;
        }
        // 探索段階で生存者だけを渡しているので、失敗は内部の不整合を意味する
        let result = self.matching.eliminate(&list);
        debug_assert!(result.is_ok(), "脱落処理が失敗: {result:?}");
    }

    /*
    {
      "責務": { "remove_player": "切断した人を脱落（原因=切断）にし、以後その人の入力とボット判断を受けないようにする" },
      "処理": [
        "試合が結果段階なら何もしない",
        "その ID の人が生存中でなければ何もしない（無い人・既に脱落した人を含む）",
        "切断の印を付けて生存を外す",
        "探索段階なら eliminate_dead で順位を確定させる（降下中は探索に入った tick で確定する）"
      ],
      "引数": { "id": "切断したプレイヤーの ID" },
      "戻り値": { "was_alive": "切断前に生存中だったら true（対象が無い・既に脱落していれば false）" },
      "副作用": {
        "players": "切断の印と alive が変わる",
        "events": "Eliminated（原因=切断）が積まれる（探索段階のみ即時）",
        "matching": "探索段階なら脱落と順位が確定する"
      },
      "補足": ["降下中に切断された人は、生存者として登録されたままになり、探索に入った tick の eliminate_dead で脱落する"]
    }
    */
    /// 切断した人を脱落（原因=切断）にし、以後その人の入力とボット判断を受けないようにする。
    pub fn remove_player(&mut self, id: u32) -> bool {
        if self.matching.phase() == MatchPhase::Result {
            return false;
        }
        let Some(p) = self.players.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        if !p.alive {
            return false;
        }
        p.alive = false;
        p.disconnected = true;
        self.eliminate_dead();
        true
    }
}

/*
{
  "責務": { "record_fatal": "HP が 0 以下に初めてなった時に、その原因と撃破者を致命傷として記録する" },
  "処理": ["HP が 0 以下で、まだ致命傷が無ければ、原因と撃破者を入れる", "既に入っていれば変えない（最初の致命傷を保つ）"],
  "引数": { "p": "ダメージを受けたプレイヤー", "cause": "ダメージの原因", "killer": "撃破者（武器の時だけ撃った者の ID）" },
  "副作用": { "p": "fatal が入る" }
}
*/
/// HP が 0 以下に初めてなった時に、致命傷の原因と撃破者を記録する。
fn record_fatal(p: &mut Player, cause: EliminationCause, killer: Option<u32>) {
    if p.hp <= 0.0 && p.fatal.is_none() {
        p.fatal = Some((cause, killer));
    }
}

/*
{
  "責務": { "initial_loot_for": "マップと拾得のシードから、試合開始時の拾得物を配置する（World::new と BrMap が同じ結果を使う）" },
  "処理": ["建物と屋外のスポットを作る", "拾得用の乱数の派生から generate_loot で配置を得る"],
  "引数": { "seed": "試合のシード", "map": "そのシードで生成したマップ" },
  "戻り値": { "items": "配置された拾得物（id の順）" },
  "副作用": { "なし": "乱数は派生させた DetRng だけを使う" }
}
*/
/// マップと拾得のシードから、試合開始時の拾得物を配置する。
pub fn initial_loot_for(seed: u64, map: &Map) -> Vec<LootItem> {
    let (spots, outdoor) = building_spots(map);
    let mut loot_rng = DetRng::from_seed(seed).split("loot");
    generate_loot(u64::from(loot_rng.next_u32()), &spots, &outdoor)
}

/*
{
  "責務": { "storm_next_shrink_s": "ストーム開始からの時刻で、次の縮小が始まるまでの秒数を返す" },
  "処理": [
    "段階ごとに、待機の終わりと段階の終わりを順に調べる",
    "待機中なら待機の終わりまで、縮小中なら次の段階の待機の終わりまでを返す",
    "全段階が終わっていれば 0"
  ],
  "引数": { "t_s": "ストーム開始からの経過時間（秒）" },
  "戻り値": { "secs": "次の縮小までの秒数" }
}
*/
/// ストーム開始からの時刻で、次の縮小が始まるまでの秒数を返す。
fn storm_next_shrink_s(t_s: f32) -> f32 {
    let mut stage_start = 0.0_f32;
    for (i, stage) in STORM_STAGES.iter().enumerate() {
        let wait_end = stage_start + stage.wait_s;
        let stage_end = wait_end + stage.shrink_s;
        if t_s < wait_end {
            return wait_end - t_s;
        }
        if t_s < stage_end {
            // 縮小中: 次の段階の待機が終わるまで
            return match STORM_STAGES.get(i + 1) {
                Some(next) => stage_end + next.wait_s - t_s,
                None => 0.0,
            };
        }
        stage_start = stage_end;
    }
    0.0
}

/*
{
  "責務": { "building_spots": "マップの建物ごとの拾得スポットと、屋外のスポットを作る" },
  "処理": ["建物の階級を拾得用の階級に変え、建物の番号ごとにスポットを集める", "屋外のスポットは別の一覧にする"],
  "引数": { "map": "マップ" },
  "戻り値": { "buildings": "建物ごとのスポット", "outdoor": "屋外のスポット位置" }
}
*/
/// マップの建物ごとの拾得スポットと、屋外のスポットを作る。
fn building_spots(map: &Map) -> (Vec<BuildingSpots>, Vec<[f32; 3]>) {
    let mut buildings: Vec<BuildingSpots> = map
        .buildings
        .iter()
        .map(|b| BuildingSpots {
            tier: to_loot_tier(b.tier),
            spots: Vec::new(),
        })
        .collect();
    let mut outdoor = Vec::new();
    for s in &map.loot_spots {
        match s.kind {
            LootSpotKind::Indoor { building, .. } => {
                if let Some(b) = buildings.get_mut(building) {
                    b.spots.push([s.x, s.y, s.z]);
                }
            }
            LootSpotKind::Outdoor => outdoor.push([s.x, s.y, s.z]),
        }
    }
    (buildings, outdoor)
}

/*
{
  "責務": { "pick_spawn": "陸地の中からスポーン位置を決定的に選ぶ" },
  "処理": ["範囲内の乱数の位置を最大 512 回試し、地面が海面より十分高ければ採用する", "見つからなければ島の中央"],
  "引数": { "map": "マップ", "rng": "スポーン用の乱数" },
  "戻り値": { "pos": "降下を始める位置（x, y, z）" }
}
*/
/// 陸地の中からスポーン位置を決定的に選ぶ。
fn pick_spawn(map: &Map, rng: &mut DetRng) -> [f32; 3] {
    let lim = map::ISLAND_HALF * 0.9;
    for _ in 0..512 {
        let x = rng.range_f32(-lim, lim);
        let z = rng.range_f32(-lim, lim);
        if terrain_height(map, x, z) > map::SEA_LEVEL + 2.0 {
            return [x, DROP_HEIGHT, z];
        }
    }
    [0.0, DROP_HEIGHT, 0.0]
}

/*
{
  "責務": { "personality_for": "ボットの番号から性格を決める（PERSONALITY_COUNTS の内訳どおり）" },
  "引数": { "index": "ボットの番号（0 始まり）" },
  "戻り値": { "personality": "性格" },
  "補足": ["内訳を超える番号はバランス型にする"]
}
*/
/// ボットの番号から性格を決める。
fn personality_for(index: usize) -> Personality {
    let mut acc = 0usize;
    for (p, count) in PERSONALITY_COUNTS {
        acc += count;
        if index < acc {
            return p;
        }
    }
    Personality::Balanced
}

/*
{
  "責務": { "pos_arr": "プレイヤーの足元の位置を配列にする" },
  "引数": { "p": "プレイヤー" },
  "戻り値": { "pos": "位置（x, y, z）" }
}
*/
/// プレイヤーの足元の位置を配列にする。
fn pos_arr(p: &Player) -> [f32; 3] {
    [p.mv.pos.x, p.mv.pos.y, p.mv.pos.z]
}

/*
{
  "責務": { "eye": "プレイヤーの目の位置を返す" },
  "引数": { "p": "プレイヤー" },
  "戻り値": { "pos": "目の位置（x, y, z）" }
}
*/
/// プレイヤーの目の位置を返す。
fn eye(p: &Player) -> [f32; 3] {
    [p.mv.pos.x, p.mv.pos.y + EYE_HEIGHT, p.mv.pos.z]
}

/*
{
  "責務": { "hdist": "2点の水平距離（x, z）を返す" },
  "引数": { "a": "1点目", "b": "2点目" },
  "戻り値": { "dist": "水平距離（m）" }
}
*/
/// 2点の水平距離を返す。
fn hdist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
    libm::sqrtf(dx * dx + dz * dz)
}

/*
{
  "責務": { "aim_dir": "向きと上下角から単位ベクトルを作る" },
  "引数": { "yaw": "向き（ラジアン）", "pitch": "上下角（ラジアン、上が正）" },
  "戻り値": { "dir": "単位ベクトル（x, y, z）" }
}
*/
/// 向きと上下角から単位ベクトルを作る。
fn aim_dir(yaw: f32, pitch: f32) -> [f32; 3] {
    let (cp, sp) = (libm::cosf(pitch), libm::sinf(pitch));
    [cp * libm::sinf(yaw), sp, cp * libm::cosf(yaw)]
}

/*
{
  "責務": { "finite": "有限の値はそのまま、NaN や無限大は 0 にする" },
  "引数": { "v": "値" },
  "戻り値": { "v": "有限の値" }
}
*/
/// 有限の値はそのまま、NaN や無限大は 0 にする。
fn finite(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/*
{
  "責務": { "secs_to_ticks": "秒を tick 数に直す（切り上げ、最低 1）" },
  "引数": { "secs": "秒" },
  "戻り値": { "ticks": "tick 数" }
}
*/
/// 秒を tick 数に直す（切り上げ、最低 1）。
fn secs_to_ticks(secs: f32) -> u32 {
    let t = libm::ceilf(secs * TICK_HZ as f32) as u32;
    t.max(1)
}

/*
{
  "責務": { "weapon_index": "武器を WEAPON_ORDER の添字に直す" },
  "引数": { "w": "武器" },
  "戻り値": { "index": "添字（0〜3）" }
}
*/
/// 武器を WEAPON_ORDER の添字に直す。
fn weapon_index(w: WeaponKind) -> usize {
    index_of(&WEAPON_ORDER, w)
}

/*
{
  "責務": { "to_weapon": "拾得物の武器を戦闘用の武器に直す" },
  "引数": { "w": "拾得物の武器" },
  "戻り値": { "weapon": "戦闘用の武器" }
}
*/
/// 拾得物の武器を戦闘用の武器に直す。
fn to_weapon(w: LootWeapon) -> WeaponKind {
    match w {
        LootWeapon::Pistol => WeaponKind::Pistol,
        LootWeapon::AssaultRifle => WeaponKind::AssaultRifle,
        LootWeapon::Shotgun => WeaponKind::Shotgun,
        LootWeapon::Sniper => WeaponKind::Sniper,
    }
}

/*
{
  "責務": { "to_loot_tier": "マップの建物の階級を拾得用の階級に直す" },
  "引数": { "tier": "マップの階級" },
  "戻り値": { "tier": "拾得用の階級" }
}
*/
/// マップの建物の階級を拾得用の階級に直す。
fn to_loot_tier(tier: MapTier) -> LootTier {
    match tier {
        MapTier::Small => LootTier::Small,
        MapTier::Medium => LootTier::Medium,
        MapTier::Large => LootTier::Large,
    }
}

/*
{
  "責務": { "loot_kind": "拾得物の中身を、ボットに見せる大分類に直す" },
  "引数": { "kind": "拾得物の中身" },
  "戻り値": { "kind": "大分類" }
}
*/
/// 拾得物の中身をボットに見せる大分類に直す。
fn loot_kind(kind: ItemKind) -> LootKind {
    match kind {
        ItemKind::Weapon(_) => LootKind::Weapon,
        ItemKind::Ammo { .. } => LootKind::Ammo,
        ItemKind::Heal(_) => LootKind::Heal,
        ItemKind::Armor(_) => LootKind::Armor,
    }
}

/*
{
  "責務": { "index_of": "全体の並びの中で値の位置を返す" },
  "引数": { "all": "並び", "v": "探す値" },
  "戻り値": { "index": "位置（無ければ 0）" }
}
*/
/// 並びの中で値の位置を返す（無ければ 0）。
fn index_of<T: Copy + PartialEq>(all: &[T], v: T) -> usize {
    all.iter().position(|&x| x == v).unwrap_or(0)
}

/*
{
  "責務": { "fold": "64bit の値を FNV-1a で状態のハッシュに畳み込む" },
  "引数": { "h": "ハッシュの途中値", "v": "畳み込む値" }
}
*/
/// 64bit の値を FNV-1a で状態のハッシュに畳み込む。
fn fold(h: &mut u64, v: u64) {
    for b in v.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

/*
{
  "責務": { "fold_f": "浮動小数をビット列にして畳み込む" },
  "引数": { "h": "ハッシュの途中値", "f": "畳み込む値" }
}
*/
/// 浮動小数をビット列にして畳み込む。
fn fold_f(h: &mut u64, f: f32) {
    fold(h, u64::from(f.to_bits()));
}

/*
{
  "責務": { "phase_code": "試合の段階を数値にする（ハッシュ用）" },
  "引数": { "phase": "段階" },
  "戻り値": { "code": "数値" }
}
*/
/// 試合の段階を数値にする（ハッシュ用）。
fn phase_code(phase: MatchPhase) -> u64 {
    match phase {
        MatchPhase::Waiting => 0,
        MatchPhase::Descent => 1,
        MatchPhase::Exploring => 2,
        MatchPhase::Result => 3,
    }
}

/*
{
  "責務": { "mode_code": "移動の状態を数値にする（ハッシュ用）" },
  "引数": { "mode": "移動の状態" },
  "戻り値": { "code": "数値" }
}
*/
/// 移動の状態を数値にする（ハッシュ用）。
fn mode_code(mode: MoveMode) -> u64 {
    match mode {
        MoveMode::Grounded => 0,
        MoveMode::Airborne => 1,
        MoveMode::FreeFall => 2,
        MoveMode::Parachute => 3,
    }
}

#[cfg(test)]
mod readout_tests {
    use super::*;

    /*
    {
      "責務": { "storm_next_shrink_s の検査": "待機中は待機の終わりまで、縮小中は次の段階の待機の終わりまでの秒数になる" },
      "処理": ["開始直後は 1 段階目の待機の長さになる", "1 段階目の縮小の途中では 2 段階目の待機の長さになる"]
    }
    */
    /// 次の縮小までの秒数が段階に応じて変わる。
    #[test]
    fn next_shrink_counts_down_through_stages() {
        let s0 = &STORM_STAGES[0];
        assert!((storm_next_shrink_s(0.0) - s0.wait_s).abs() < 1e-4);
        let t = s0.wait_s + s0.shrink_s * 0.5;
        let s1 = &STORM_STAGES[1];
        assert!((storm_next_shrink_s(t) - (s0.shrink_s * 0.5 + s1.wait_s)).abs() < 1e-3);
        let end: f32 = STORM_STAGES.iter().map(|s| s.wait_s + s.shrink_s).sum();
        assert_eq!(storm_next_shrink_s(end + 1.0), 0.0);
    }

    /*
    {
      "責務": { "new_with_kind_ring": "環状道路の試合は車を円柱の障害物に、武器を屋外の拾得物にする" },
      "処理": [
        "車の円柱の中心が ring_map::layout の車と同じ順で並び、建物・木・岩の無い試合になる",
        "初期拾得物が、同じ seed と種類のマップから initial_loot_for で作ったものと一致する"
      ],
      "引数": { "なし": "固定の seed 7 と 3 人の参加者を使う" },
      "副作用": { "なし": "試合を作って検査するだけ" }
    }
    */
    /// 環状道路の試合の障害物と拾得物が、マップの配置と一致する。
    #[test]
    fn new_with_kind_ring_uses_cars_and_outdoor_weapons() {
        let seed = 7;
        let ring = World::new_with_kind(seed, MapKind::Ring, &[0, 1, 2]).expect("参加者は有効");
        let map = map::generate_kind(seed, MapKind::Ring);
        let layout = map.ring.as_ref().expect("環状道路の配置がある");
        let centers: Vec<(f32, f32)> = ring
            .trunks
            .iter()
            .map(|c| (c.center_x, c.center_z))
            .collect();
        assert_eq!(centers, layout.cars);
        assert!(ring.walls.is_empty(), "環状道路に建物の壁は無い");
        assert_eq!(ring.loot, initial_loot_for(seed, &map));
    }

    /*
    {
      "責務": { "new_matches_island": "new は new_with_kind の島と同じ試合を作る" },
      "処理": ["同じ seed と参加者で、new と new_with_kind(Island) の state_hash と拾得物を比べる"],
      "副作用": { "なし": "試合を作って比べるだけ" }
    }
    */
    /// new は島の new_with_kind と同じ試合になる。
    #[test]
    fn new_matches_new_with_island() {
        let a = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        let b = World::new_with_kind(7, MapKind::Island, &[0, 1, 2]).expect("参加者は有効");
        assert_eq!(a.state_hash(), b.state_hash());
        assert_eq!(a.loot, b.loot);
    }

    /*
    {
      "責務": { "読み出し口の検査": "自分の状態・拾得物の品目・イベントが試合から取り出せる" },
      "処理": [
        "自分の状態が返り、生存していて、拾得物の品目が全て空でない",
        "射撃を続けた後にイベントを取り出すと、取り出し後は空になる"
      ]
    }
    */
    /// 読み出し口が試合の値を返し、イベントは取り出すと空になる。
    #[test]
    fn readout_returns_state_and_events_drain() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        let me = w.self_view(0).expect("自分の状態がある");
        assert!(me.alive);
        assert!(w.loot_view().iter().all(|l| !l.item_id.is_empty()));
        for _ in 0..600 {
            w.step(&[PlayerInput {
                id: 0,
                fire: true,
                aim_pitch: 0.0,
                ..Default::default()
            }]);
        }
        let _ = w.take_events();
        assert!(w.take_events().is_empty());
    }

    /// テスト用に障害物を消し、高さ 400m の射線を作る（地形・建物・木に遮られない）。
    fn clear_obstacles(w: &mut World) {
        w.walls.clear();
        w.trunks.clear();
    }

    /*
    {
      "責務": { "hit_event_has_zone_and_weapon": "被弾の部位（頭・胴）と武器が Hit に入ることを確かめる" },
      "処理": ["射線の高さで頭（目の高さ）と胴（腰の高さ）を分けて、apply_pellet の Hit を見る"]
    }
    */
    #[test]
    fn hit_event_has_zone_and_weapon() {
        let mut w = World::new(7, &[0, 1]).expect("参加者は有効");
        clear_obstacles(&mut w);
        let target_y = 400.0;
        w.players[1].mv.pos = Vec3 {
            x: 5.0,
            y: target_y,
            z: 0.0,
        };
        // 目の高さ（頭）と腰の高さ（胴）の 2 通り
        for (origin_y, zone) in [
            (target_y + 1.5, HitZone::Head),
            (target_y + 0.5, HitZone::Body),
        ] {
            w.players[1].hp = w.max_hp;
            w.events.clear();
            w.apply_pellet(
                0,
                WeaponKind::Pistol,
                [0.0, origin_y, 0.0],
                [1.0, 0.0, 0.0],
                100.0,
            );
            let hit = w
                .take_events()
                .into_iter()
                .find_map(|e| match e {
                    WorldEvent::Hit {
                        shooter,
                        target,
                        damage,
                        zone,
                        weapon,
                        ..
                    } => Some((shooter, target, damage, zone, weapon)),
                    _ => None,
                })
                .expect("Hit が出る");
            assert_eq!((hit.0, hit.1), (0, 1));
            assert!(hit.2 > 0.0, "HP 損失が入る");
            assert_eq!(hit.3, zone);
            assert_eq!(hit.4, WeaponKind::Pistol);
        }
    }

    /*
    {
      "責務": { "hit_dir_is_yaw_from_shooter_to_victim": "被弾の向きが、射手から被弾者へ向かう水平の yaw（正面 +z・右 +x・後ろ -z・左 -x）になることを確かめる" },
      "処理": ["射手と被弾者を同じ高さに置き、4 方向に 1 発ずつ当てて Hit の dir を見る"]
    }
    */
    #[test]
    fn hit_dir_is_yaw_from_shooter_to_victim() {
        use core::f32::consts::{FRAC_PI_2, PI};
        // ([dx, dz] は射手から被弾者への水平の差、期待する yaw（ラジアン）)
        let cases = [
            ([0.0_f32, 5.0], 0.0_f32),
            ([5.0, 0.0], FRAC_PI_2),
            ([0.0, -5.0], PI),
            ([-5.0, 0.0], -FRAC_PI_2),
        ];
        for ([dx, dz], expected) in cases {
            let mut w = World::new(7, &[0, 1]).expect("参加者は有効");
            clear_obstacles(&mut w);
            let base_y = 400.0;
            w.players[0].mv.pos = Vec3 {
                x: 0.0,
                y: base_y,
                z: 0.0,
            };
            w.players[1].mv.pos = Vec3 {
                x: dx,
                y: base_y,
                z: dz,
            };
            w.players[1].hp = w.max_hp;
            w.events.clear();
            let len = libm::sqrtf(dx * dx + dz * dz);
            w.apply_pellet(
                0,
                WeaponKind::Pistol,
                [0.0, base_y + 1.0, 0.0],
                [dx / len, 0.0, dz / len],
                100.0,
            );
            let dir = w
                .take_events()
                .into_iter()
                .find_map(|e| match e {
                    WorldEvent::Hit { dir, .. } => Some(dir),
                    _ => None,
                })
                .expect("Hit が出る");
            assert!(
                (dir - expected).abs() < 1e-5,
                "([{dx}, {dz}]) の向きは {expected}、実際は {dir}"
            );
        }
    }

    /*
    {
      "責務": { "weapon_kill_has_killer_and_weapon": "弾で HP が尽きた脱落は、撃破者と武器つきの原因になることを確かめる" },
      "処理": ["HP を 0.1 にして 1 発当て、eliminate_dead で Eliminated を見る"]
    }
    */
    #[test]
    fn weapon_kill_has_killer_and_weapon() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        clear_obstacles(&mut w);
        w.matching
            .transition(MatchPhase::Exploring)
            .expect("降下から探索へ");
        w.players[1].mv.pos = Vec3 {
            x: 5.0,
            y: 400.0,
            z: 0.0,
        };
        w.players[1].hp = 0.1;
        w.apply_pellet(
            0,
            WeaponKind::Shotgun,
            [0.0, 401.5, 0.0],
            [1.0, 0.0, 0.0],
            100.0,
        );
        w.eliminate_dead();
        let elim = w
            .take_events()
            .into_iter()
            .find(|e| matches!(e, WorldEvent::Eliminated { .. }))
            .expect("Eliminated が出る");
        assert_eq!(
            elim,
            WorldEvent::Eliminated {
                victim: 1,
                killer: Some(0),
                cause: EliminationCause::Weapon(WeaponKind::Shotgun),
            }
        );
    }

    /*
    {
      "責務": { "storm_kill_has_no_killer": "ストームの外で HP が尽きた脱落は、撃破者なしの原因=ストームになることを確かめる" },
      "処理": ["1 発当てた後（撃破者がいる状態）に、円の外で HP を 0 にしてストームを当て、Eliminated を見る"]
    }
    */
    #[test]
    fn storm_kill_has_no_killer() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        clear_obstacles(&mut w);
        w.matching
            .transition(MatchPhase::Exploring)
            .expect("降下から探索へ");
        // 先に別の者に当てられていても、致命傷はストームになる
        w.players[1].mv.pos = Vec3 {
            x: 5.0,
            y: 400.0,
            z: 0.0,
        };
        w.apply_pellet(
            2,
            WeaponKind::Pistol,
            [0.0, 401.5, 0.0],
            [1.0, 0.0, 0.0],
            100.0,
        );
        let st = w.storm_now();
        w.players[1].mv.pos = Vec3 {
            x: st.circle.x + st.circle.radius + 1000.0,
            y: 0.0,
            z: st.circle.z,
        };
        w.players[1].hp = 0.0;
        w.apply_storm();
        w.eliminate_dead();
        let elim = w
            .take_events()
            .into_iter()
            .find(|e| matches!(e, WorldEvent::Eliminated { victim: 1, .. }))
            .expect("Eliminated が出る");
        assert_eq!(
            elim,
            WorldEvent::Eliminated {
                victim: 1,
                killer: None,
                cause: EliminationCause::Storm
            }
        );
    }

    /*
    {
      "責務": { "remove_player_eliminates_and_ignores_input": "切断した人は探索中に脱落（原因=切断）になり、以後その人の入力とボット判断が効かないことを確かめる" },
      "処理": [
        "探索中に remove_player を呼び、Eliminated（原因=切断・撃破者なし）が出て生存数が減ることを見る",
        "2 回目は false になる",
        "その後に入力を与えて tick を進めても、位置・HP・直前のボット判断が変わらない"
      ]
    }
    */
    #[test]
    fn remove_player_eliminates_and_ignores_input() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        w.matching
            .transition(MatchPhase::Exploring)
            .expect("降下から探索へ");
        assert!(w.remove_player(1), "生存中の人は切断で脱落する");
        let events = w.take_events();
        assert!(events.contains(&WorldEvent::Eliminated {
            victim: 1,
            killer: None,
            cause: EliminationCause::Disconnect,
        }));
        assert_eq!(w.alive_count(), 2);
        assert!(!w.remove_player(1), "2 回目は生存中ではないので false");

        let pos_before = w.players[1].mv.pos;
        let hp_before = w.players[1].hp;
        let bot_before = w.players[1].last_bot;
        for _ in 0..120 {
            w.step(&[PlayerInput {
                id: 1,
                fire: true,
                move_dir: [1.0, 0.0],
                ..Default::default()
            }]);
        }
        assert_eq!(
            w.players[1].mv.pos, pos_before,
            "入力もボット判断も無いので動かない"
        );
        assert_eq!(w.players[1].hp, hp_before);
        assert_eq!(
            w.players[1].last_bot, bot_before,
            "切断後はボット判断をしない"
        );
        assert!(!w.players[1].alive);
    }

    /*
    {
      "責務": { "rank_of_follows_elimination_order": "脱落の順と確定順位（rank_of）の対応を確かめる" },
      "処理": [
        "探索中に 1 人、続けて 1 人を切断で脱落させる",
        "先に脱落した者は 3 位、後に脱落した者は 2 位、残った者（優勝）は 1 位になることを見る",
        "参加していない ID は未確定（None）になることを見る"
      ]
    }
    */
    #[test]
    fn rank_of_follows_elimination_order() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        w.matching
            .transition(MatchPhase::Exploring)
            .expect("降下から探索へ");
        assert_eq!(w.rank_of(1), None, "脱落前は未確定");
        assert!(w.remove_player(1));
        assert_eq!(w.rank_of(1), Some(3), "最初の脱落は 3 位（3 人中）");
        assert_eq!(w.rank_of(0), None, "生存者は未確定");
        assert!(w.remove_player(2));
        assert_eq!(w.rank_of(2), Some(2), "次の脱落は 2 位");
        assert_eq!(w.rank_of(0), Some(1), "最後に残った者は優勝の 1 位");
        assert_eq!(w.rank_of(9), None, "参加していない ID は未確定");
    }

    /*
    {
      "責務": { "remove_player_in_descent_settles_on_explore": "降下中に切断された人は、探索に入った時に脱落として確定することを確かめる" },
      "処理": ["降下中は脱落を積まず生存者数も変えない", "探索に入るまで step し、切断の Eliminated が 1 回出ることを見る"]
    }
    */
    #[test]
    fn remove_player_in_descent_settles_on_explore() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        assert!(w.remove_player(1));
        assert!(w.take_events().is_empty(), "降下中は脱落を積まない");
        let mut disconnects = 0;
        for _ in 0..7200 {
            w.step(&[]);
            disconnects += w
                .take_events()
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        WorldEvent::Eliminated {
                            victim: 1,
                            cause: EliminationCause::Disconnect,
                            ..
                        }
                    )
                })
                .count();
            if w.phase() != MatchPhase::Descent {
                break;
            }
        }
        assert_eq!(disconnects, 1, "切断の脱落は 1 回だけ出る");
        assert_eq!(w.alive_count(), 2);
    }

    /*
    {
      "責務": { "remove_player_after_result_is_noop": "結果段階では remove_player が何もしないことを確かめる" },
      "処理": ["生存者を切断で 1 人にして結果段階にし、その後の remove_player が false で、イベントも出ないことを見る"]
    }
    */
    #[test]
    fn remove_player_after_result_is_noop() {
        let mut w = World::new(7, &[0, 1, 2]).expect("参加者は有効");
        w.matching
            .transition(MatchPhase::Exploring)
            .expect("降下から探索へ");
        assert!(w.remove_player(1));
        assert!(w.remove_player(2));
        assert_eq!(w.phase(), MatchPhase::Result);
        assert_eq!(w.winner(), Some(0));
        let _ = w.take_events();
        assert!(!w.remove_player(0), "結果段階では何もしない");
        assert!(w.take_events().is_empty());
        assert_eq!(w.winner(), Some(0));
    }

    /*
    {
      "責務": { "pickup_event_has_id_and_contents": "拾得の Picked に拾得物の番号と中身が入ることを確かめる" },
      "処理": ["拾得物の位置に自分を置き、try_pickup で拾い、Picked の値を見る"]
    }
    */
    #[test]
    fn pickup_event_has_id_and_contents() {
        let mut w = World::new(7, &[0, 1]).expect("参加者は有効");
        let item = *w.loot.first().expect("拾得物が 1 つ以上ある");
        w.players[0].mv.pos = Vec3 {
            x: item.position[0],
            y: item.position[1],
            z: item.position[2],
        };
        w.try_pickup(0, item.id);
        let picked = w
            .take_events()
            .into_iter()
            .find(|e| matches!(e, WorldEvent::Picked { .. }))
            .expect("Picked が出る");
        assert_eq!(
            picked,
            WorldEvent::Picked {
                player: 0,
                item_id: item.kind.id(),
                pickup_id: item.id,
                contents: item.kind,
            }
        );
    }
}
