//! 拾得物の配置と抽選。
//!
//! 建物の階級ごとのスポーン数と重みで拾得物を抽選し、呼び出し側が渡したスポット位置へ配置する。
//! 同じシードと同じ入力からは同じ配置が得られる。所持上限と武器スロットの処理もここで行う。
//! マップ生成には依存せず、スポット位置は引数で受け取る。

use crate::rng::DetRng;

/// 屋外（散在）の拾得物の個数（game-design.md 6 節: 島全体で約40個）。
pub const OUTDOOR_SPAWN_COUNT: usize = 40;

/// 拾得できる距離（m）。game-design.md に数値がないため暫定値として 1.5m を置く。
pub const PICKUP_RANGE_M: f32 = 1.5;

/// 拾得抽選の乱数を派生させる label。マップ用・ボット用と分けるための固定名。
const LOOT_LABEL: &str = "loot";

/*
{
  "責務": { "BuildingTier": "建物の階級（小・中・大）を表し、1棟あたりのスポーン数と重みを決める" },
  "処理": ["spawn_count で1棟あたりのスポーン数を返す", "階級ごとの武器・回復・防具の重みを返す"],
  "補足": ["数値は game-design.md 6 節の表に従う", "大建物は中央を含む"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingTier {
    /// 小建物（1棟あたり3個）
    Small,
    /// 中建物（1棟あたり5個）
    Medium,
    /// 大建物（中央を含む。1棟あたり8個）
    Large,
}

impl BuildingTier {
    /*
    {
      "責務": { "spawn_count": "この階級の建物1棟に置く拾得物の数を返す" },
      "処理": ["階級ごとの固定数を返す"],
      "戻り値": { "count": "1棟あたりのスポーン数" }
    }
    */
    /// 1棟あたりのスポーン数を返す。
    pub fn spawn_count(self) -> usize {
        // game-design.md 6 節: 小3・中5・大8
        match self {
            BuildingTier::Small => 3,
            BuildingTier::Medium => 5,
            BuildingTier::Large => 8,
        }
    }
}

/*
{
  "責務": { "SpotTier": "スポットの種類（建物の階級または屋外）を表し、抽選の重みを決める" },
  "処理": ["category_weights でカテゴリ（武器・弾薬・回復・防具）の重みを返す", "武器・回復・防具の内訳の重みを返す"],
  "補足": ["屋外の武器内訳は表に値がないため中建物と同じ重みを使う", "回復と防具の屋外の重みは表の基準値を使う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotTier {
    /// 建物の中の拾得スポット
    Building(BuildingTier),
    /// 屋外の散在スポット
    Outdoor,
}

impl SpotTier {
    /*
    {
      "責務": { "category_weights": "武器・弾薬・回復・防具の順のカテゴリ重みを返す" },
      "処理": ["階級ごとの表の値を返す"],
      "戻り値": { "weights": "[武器, 弾薬, 回復, 防具] の重み" }
    }
    */
    /// カテゴリの重みを返す（武器・弾薬・回復・防具の順）。
    fn category_weights(self) -> [u32; 4] {
        // game-design.md 6 節の表。小・中・大・屋外の順
        match self {
            SpotTier::Building(BuildingTier::Small) => [25, 30, 35, 10],
            SpotTier::Building(BuildingTier::Medium) => [30, 25, 30, 15],
            SpotTier::Building(BuildingTier::Large) => [35, 20, 25, 20],
            SpotTier::Outdoor => [15, 40, 40, 5],
        }
    }

    /*
    {
      "責務": { "weapon_weights": "ピストル・アサルトライフル・ショットガン・スナイパーの順の武器の重みを返す" },
      "処理": ["階級の列を表の列（小・中・大）から選ぶ", "武器ごとの重みを順に並べて返す"],
      "戻り値": { "weights": "武器4種の重み" },
      "補足": ["屋外は中建物と同じ列を使う"]
    }
    */
    /// 武器の内訳の重みを返す（ピストル・アサルトライフル・ショットガン・スナイパーの順）。
    fn weapon_weights(self) -> [u32; 4] {
        // 表の列: 行は武器、列は [小, 中, 大]
        const TABLE: [[u32; 3]; 4] = [[50, 25, 10], [25, 40, 40], [20, 25, 25], [5, 10, 25]];
        let col = match self {
            SpotTier::Building(BuildingTier::Small) => 0,
            SpotTier::Building(BuildingTier::Large) => 2,
            SpotTier::Building(BuildingTier::Medium) | SpotTier::Outdoor => 1,
        };
        [TABLE[0][col], TABLE[1][col], TABLE[2][col], TABLE[3][col]]
    }

    /*
    {
      "責務": { "heal_weights": "包帯・救急キット・シールドドリンク・注射器の順の回復の重みを返す" },
      "処理": ["大建物は救急キットと注射器を増やした値を返す", "それ以外は基準値を返す"],
      "戻り値": { "weights": "回復4種の重み（合計は100でなくてよい）" }
    }
    */
    /// 回復の内訳の重みを返す（包帯・救急キット・シールドドリンク・注射器の順）。
    fn heal_weights(self) -> [u32; 4] {
        match self {
            SpotTier::Building(BuildingTier::Large) => [50, 30, 25, 10],
            _ => [50, 20, 25, 5],
        }
    }

    /*
    {
      "責務": { "armor_weights": "軽量・重装の順の防具の重みを返す" },
      "処理": ["大建物は重装を多くした値を返す", "それ以外は基準値を返す"],
      "戻り値": { "weights": "[軽量, 重装] の重み" }
    }
    */
    /// 防具の内訳の重みを返す（軽量・重装の順）。
    fn armor_weights(self) -> [u32; 2] {
        match self {
            SpotTier::Building(BuildingTier::Large) => [30, 70],
            _ => [70, 30],
        }
    }
}

/*
{
  "責務": { "WeaponKind": "拾える武器の種類。ピストルは専用のピストル枠に入る" },
  "補足": ["アイテムIDは固定文字列（id で返す）"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponKind {
    /// ピストル（ピストル枠）
    Pistol,
    /// アサルトライフル（武器枠）
    AssaultRifle,
    /// ショットガン（武器枠）
    Shotgun,
    /// スナイパー（武器枠）
    Sniper,
}

impl WeaponKind {
    /// 武器の種類を抽選の並び順で並べた全件（weapon_weights と同じ順）。
    pub const ALL: [WeaponKind; 4] = [
        WeaponKind::Pistol,
        WeaponKind::AssaultRifle,
        WeaponKind::Shotgun,
        WeaponKind::Sniper,
    ];

    /*
    {
      "責務": { "id": "武器の固定アイテムIDを返す" },
      "戻り値": { "id": "pistol・assault_rifle・shotgun・sniper のいずれか" }
    }
    */
    /// 固定のアイテムIDを返す。
    pub fn id(self) -> &'static str {
        match self {
            WeaponKind::Pistol => "pistol",
            WeaponKind::AssaultRifle => "assault_rifle",
            WeaponKind::Shotgun => "shotgun",
            WeaponKind::Sniper => "sniper",
        }
    }
}

/*
{
  "責務": { "AmmoKind": "弾薬の種類（拳銃弾・ライフル弾・散弾・スナイパー弾）" },
  "補足": ["弾倉の大きさは game-design.md 4 節の弾倉数に従う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmmoKind {
    /// 拳銃弾
    Pistol,
    /// ライフル弾
    Rifle,
    /// 散弾
    Shotgun,
    /// スナイパー弾
    Sniper,
}

impl AmmoKind {
    /// 弾薬の種類の全件（所持数の配列の並び順と同じ）。
    pub const ALL: [AmmoKind; 4] = [
        AmmoKind::Pistol,
        AmmoKind::Rifle,
        AmmoKind::Shotgun,
        AmmoKind::Sniper,
    ];

    /*
    {
      "責務": { "magazine": "この弾薬の1弾倉分の発数を返す" },
      "処理": ["拳銃12・ライフル30・散弾6・スナイパー5を返す"],
      "戻り値": { "count": "1弾倉の発数" }
    }
    */
    /// 1弾倉分の発数を返す。
    pub fn magazine(self) -> u32 {
        match self {
            AmmoKind::Pistol => 12,
            AmmoKind::Rifle => 30,
            AmmoKind::Shotgun => 6,
            AmmoKind::Sniper => 5,
        }
    }

    /*
    {
      "責務": { "id": "弾薬の固定アイテムIDを返す" },
      "戻り値": { "id": "ammo_pistol・ammo_rifle・ammo_shotgun・ammo_sniper のいずれか" }
    }
    */
    /// 固定のアイテムIDを返す。
    pub fn id(self) -> &'static str {
        match self {
            AmmoKind::Pistol => "ammo_pistol",
            AmmoKind::Rifle => "ammo_rifle",
            AmmoKind::Shotgun => "ammo_shotgun",
            AmmoKind::Sniper => "ammo_sniper",
        }
    }

    /*
    {
      "責務": { "index": "所持数の配列で使う添字を返す" },
      "戻り値": { "index": "0〜3 の添字（ALL の順）" }
    }
    */
    /// 所持数の配列の添字を返す。
    fn index(self) -> usize {
        match self {
            AmmoKind::Pistol => 0,
            AmmoKind::Rifle => 1,
            AmmoKind::Shotgun => 2,
            AmmoKind::Sniper => 3,
        }
    }
}

/*
{
  "責務": { "HealKind": "回復アイテムの種類。種類ごとに所持上限がある" },
  "補足": ["所持上限は game-design.md 5 節の表に従う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealKind {
    /// 包帯（所持上限5）
    Bandage,
    /// 救急キット（所持上限2）
    Medkit,
    /// シールドドリンク（所持上限3）
    ShieldDrink,
    /// 注射器（ブースト。所持上限2）
    Booster,
}

impl HealKind {
    /// 回復の種類の全件（重みの並び順と同じ）。
    pub const ALL: [HealKind; 4] = [
        HealKind::Bandage,
        HealKind::Medkit,
        HealKind::ShieldDrink,
        HealKind::Booster,
    ];

    /*
    {
      "責務": { "limit": "この回復の所持上限を返す" },
      "戻り値": { "limit": "所持できる個数の上限" }
    }
    */
    /// 所持上限を返す。
    pub fn limit(self) -> u32 {
        match self {
            HealKind::Bandage => 5,
            HealKind::Medkit => 2,
            HealKind::ShieldDrink => 3,
            HealKind::Booster => 2,
        }
    }

    /*
    {
      "責務": { "id": "回復の固定アイテムIDを返す" },
      "戻り値": { "id": "bandage・medkit・shield_drink・booster のいずれか" }
    }
    */
    /// 固定のアイテムIDを返す。
    pub fn id(self) -> &'static str {
        match self {
            HealKind::Bandage => "bandage",
            HealKind::Medkit => "medkit",
            HealKind::ShieldDrink => "shield_drink",
            HealKind::Booster => "booster",
        }
    }

    /*
    {
      "責務": { "index": "所持数の配列で使う添字を返す" },
      "戻り値": { "index": "0〜3 の添字（ALL の順）" }
    }
    */
    /// 所持数の配列の添字を返す。
    fn index(self) -> usize {
        match self {
            HealKind::Bandage => 0,
            HealKind::Medkit => 1,
            HealKind::ShieldDrink => 2,
            HealKind::Booster => 3,
        }
    }
}

/*
{
  "責務": { "ArmorKind": "防具の種類。重装の方が上位で、上位のものだけに置き換えられる" },
  "補足": ["アイテムIDは固定文字列（id で返す）"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmorKind {
    /// 軽量アーマー
    Light,
    /// 重装アーマー
    Heavy,
}

impl ArmorKind {
    /// 防具の種類の全件（重みの並び順と同じ）。
    pub const ALL: [ArmorKind; 2] = [ArmorKind::Light, ArmorKind::Heavy];

    /*
    {
      "責務": { "id": "防具の固定アイテムIDを返す" },
      "戻り値": { "id": "armor_light・armor_heavy のいずれか" }
    }
    */
    /// 固定のアイテムIDを返す。
    pub fn id(self) -> &'static str {
        match self {
            ArmorKind::Light => "armor_light",
            ArmorKind::Heavy => "armor_heavy",
        }
    }

    /*
    {
      "責務": { "rank": "防具の上下を比べるための順位を返す" },
      "戻り値": { "rank": "軽量は1、重装は2" }
    }
    */
    /// 防具の順位を返す（大きいほど上位）。
    fn rank(self) -> u8 {
        match self {
            ArmorKind::Light => 1,
            ArmorKind::Heavy => 2,
        }
    }
}

/*
{
  "責務": { "ItemKind": "拾得物の中身。武器・弾薬・回復・防具のいずれか" },
  "フィールド": {
    "Weapon": "武器の種類",
    "Ammo": "弾薬の種類と拾える発数（1弾倉分〜2弾倉分）",
    "Heal": "回復の種類",
    "Armor": "防具の種類"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// 武器
    Weapon(WeaponKind),
    /// 弾薬（発数つき）
    Ammo { kind: AmmoKind, amount: u32 },
    /// 回復
    Heal(HealKind),
    /// 防具
    Armor(ArmorKind),
}

impl ItemKind {
    /*
    {
      "責務": { "id": "中身の固定アイテムIDを返す" },
      "戻り値": { "id": "種類ごとの固定ID" }
    }
    */
    /// 固定のアイテムIDを返す。
    pub fn id(self) -> &'static str {
        match self {
            ItemKind::Weapon(w) => w.id(),
            ItemKind::Ammo { kind, .. } => kind.id(),
            ItemKind::Heal(h) => h.id(),
            ItemKind::Armor(a) => a.id(),
        }
    }
}

/*
{
  "責務": { "LootItem": "配置された1個の拾得物" },
  "フィールド": {
    "id": "同じ試合の中で一意な番号（配置の順に 0 から振る）",
    "kind": "中身",
    "position": "配置位置（x, y, z）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LootItem {
    /// 同じ試合の中で一意な番号
    pub id: u32,
    /// 中身
    pub kind: ItemKind,
    /// 配置位置（x, y, z）
    pub position: [f32; 3],
}

/*
{
  "責務": { "BuildingSpots": "1棟の建物の階級と、その中の拾得スポット位置の一覧" },
  "フィールド": {
    "tier": "建物の階級",
    "spots": "建物の中の拾得スポット位置（呼び出し側が与える）"
  },
  "補足": ["スポット数がスポーン数より少ない場合は、ある分だけ置く"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct BuildingSpots {
    /// 建物の階級
    pub tier: BuildingTier,
    /// 建物の中の拾得スポット位置
    pub spots: Vec<[f32; 3]>,
}

/*
{
  "責務": { "generate_loot": "建物と屋外のスポットに、同じシードなら同じ配置になるように拾得物を置く" },
  "処理": [
    "シードから拾得用の乱数を派生させる",
    "建物を与えられた順に、階級のスポーン数だけ重複のないスポットを選ぶ",
    "選んだスポットごとに中身を抽選して配置する",
    "屋外のスポットから OUTDOOR_SPAWN_COUNT 個を選び、屋外の重みで抽選する"
  ],
  "引数": {
    "seed": "拾得配置のシード（マップのシードとは別の値を呼び出し側が決める）",
    "buildings": "建物の階級とスポット位置の一覧",
    "outdoor": "屋外の散在スポットの位置一覧"
  },
  "戻り値": { "items": "配置された拾得物の一覧（id の順）" },
  "補足": ["時刻・OS の乱数・HashMap は使わない", "スポット位置は呼び出し側から受け取り、マップ生成には依存しない"]
}
*/
pub fn generate_loot(seed: u64, buildings: &[BuildingSpots], outdoor: &[[f32; 3]]) -> Vec<LootItem> {
    // 拾得用の乱数を派生させる（親の状態は変わらない）
    let mut rng = DetRng::from_seed(seed).split(LOOT_LABEL);
    let mut items: Vec<LootItem> = Vec::new();

    // 建物: 与えられた順に、階級ごとの数だけ重複のないスポットへ置く
    for building in buildings {
        let picks = pick_distinct(&mut rng, building.spots.len(), building.tier.spawn_count());
        for idx in picks {
            let kind = roll_item(&mut rng, SpotTier::Building(building.tier));
            push_item(&mut items, kind, building.spots[idx]);
        }
    }

    // 屋外: 約40個を重複のないスポットへ置く
    let picks = pick_distinct(&mut rng, outdoor.len(), OUTDOOR_SPAWN_COUNT);
    for idx in picks {
        let kind = roll_item(&mut rng, SpotTier::Outdoor);
        push_item(&mut items, kind, outdoor[idx]);
    }

    items
}

/*
{
  "責務": { "push_item": "次の番号を振った拾得物を一覧へ追加する" },
  "引数": {
    "items": "追加先の一覧",
    "kind": "中身",
    "position": "配置位置"
  },
  "副作用": { "items": "1件追加される" }
}
*/
fn push_item(items: &mut Vec<LootItem>, kind: ItemKind, position: [f32; 3]) {
    // 一覧の長さを番号にする（配置の順に 0 から振られる）
    let id = items.len() as u32;
    items.push(LootItem { id, kind, position });
}

/*
{
  "責務": { "roll_item": "スポットの種類に応じて、カテゴリ・内訳の順に重みで中身を抽選する" },
  "処理": [
    "カテゴリを重みで選ぶ",
    "武器・回復・防具は内訳を重みで選ぶ",
    "弾薬は4種を等確率で選び、1弾倉分〜2弾倉分の発数を決める"
  ],
  "引数": {
    "rng": "拾得用の乱数",
    "spot": "スポットの種類"
  },
  "戻り値": { "kind": "抽選された中身" },
  "副作用": { "rng": "乱数の内部状態が進む" }
}
*/
fn roll_item(rng: &mut DetRng, spot: SpotTier) -> ItemKind {
    // 0: 武器, 1: 弾薬, 2: 回復, 3: 防具
    match pick_index(rng, &spot.category_weights()) {
        0 => {
            let i = pick_index(rng, &spot.weapon_weights());
            ItemKind::Weapon(WeaponKind::ALL[i])
        }
        1 => {
            // 弾薬の種類は4種を等確率にする
            let kind = AmmoKind::ALL[pick_index(rng, &[1, 1, 1, 1])];
            // 1弾倉分〜2弾倉分（両端を含む）
            let amount = kind.magazine() + (rng.next_u32() % (kind.magazine() + 1));
            ItemKind::Ammo { kind, amount }
        }
        2 => {
            let i = pick_index(rng, &spot.heal_weights());
            ItemKind::Heal(HealKind::ALL[i])
        }
        _ => {
            let i = pick_index(rng, &spot.armor_weights());
            ItemKind::Armor(ArmorKind::ALL[i])
        }
    }
}

/*
{
  "責務": { "pick_index": "重みに比例して添字を1つ選ぶ" },
  "処理": ["重みの合計で乱数を割る", "累積の重みが余りを超える最初の添字を返す"],
  "引数": {
    "rng": "拾得用の乱数",
    "weights": "各候補の重み"
  },
  "戻り値": { "index": "選ばれた添字" },
  "副作用": { "rng": "乱数の内部状態が1つ進む" },
  "補足": ["合計が0の場合は先頭を返す（呼び出し側の表は合計が正になる）"]
}
*/
fn pick_index(rng: &mut DetRng, weights: &[u32]) -> usize {
    let total: u32 = weights.iter().sum();
    if total == 0 {
        return 0;
    }
    // 余りを重みの区間に当てはめる
    let mut r = rng.next_u32() % total;
    for (i, w) in weights.iter().enumerate() {
        if r < *w {
            return i;
        }
        r -= *w;
    }
    weights.len() - 1
}

/*
{
  "責務": { "pick_distinct": "0 から n-1 の添字から重複なく k 個を選ぶ" },
  "処理": ["添字の並びを作る", "前から k 個の位置に、残りの中から乱数で選んだ添字を入れる（部分的な Fisher-Yates）", "先頭 k 個を返す"],
  "引数": {
    "rng": "拾得用の乱数",
    "n": "候補の個数",
    "k": "選ぶ個数（n を超える分は n に丸める）"
  },
  "戻り値": { "indices": "選ばれた添字の一覧（選ばれた順）" },
  "副作用": { "rng": "乱数の内部状態が進む" }
}
*/
fn pick_distinct(rng: &mut DetRng, n: usize, k: usize) -> Vec<usize> {
    let k = k.min(n);
    let mut idx: Vec<usize> = (0..n).collect();
    for i in 0..k {
        // i から末尾までの残りの中から1つ選んで i の位置へ入れる
        let j = i + (rng.next_u32() as usize) % (n - i);
        idx.swap(i, j);
    }
    idx.truncate(k);
    idx
}

/*
{
  "責務": { "pickup_dist_sq": "プレイヤーの位置と拾得物の位置の三次元距離の二乗を求める（拾得判定の唯一の距離計算）" },
  "処理": ["x, y, z の差の二乗和を返す"],
  "引数": {
    "player": "プレイヤーの位置（x, y, z）",
    "position": "拾得物の位置（x, y, z）"
  },
  "戻り値": { "d2": "距離の二乗（単位は m の二乗）" },
  "補足": ["平方根を使わず二乗で比べるための値", "ボットの拾得判断も同じ関数を使う"]
}
*/
pub fn pickup_dist_sq(player: [f32; 3], position: [f32; 3]) -> f32 {
    let dx = player[0] - position[0];
    let dy = player[1] - position[1];
    let dz = player[2] - position[2];
    dx * dx + dy * dy + dz * dz
}

/*
{
  "責務": { "can_pick_up": "プレイヤーの位置から拾得物が拾える距離にあるかを判定する" },
  "処理": ["within_pickup_range で範囲を判定する"],
  "引数": {
    "player": "プレイヤーの位置（x, y, z）",
    "item": "判定する拾得物"
  },
  "戻り値": { "ok": "拾える距離なら true" },
  "補足": ["平方根を使わず二乗で比べる", "境界の値は拾える側に含める"]
}
*/
pub fn can_pick_up(player: [f32; 3], item: &LootItem) -> bool {
    within_pickup_range(player, item.position)
}

/*
{
  "責務": { "within_pickup_range": "プレイヤーと拾得位置の距離が拾得範囲の内か判定する" },
  "処理": ["pickup_dist_sq で二乗距離を求める", "PICKUP_RANGE_M の二乗以下なら true"],
  "引数": {
    "player": "プレイヤーの位置（x, y, z）",
    "position": "拾得物の位置（x, y, z）"
  },
  "戻り値": { "ok": "拾得範囲の内なら true" },
  "補足": ["can_pick_up と ボットの拾得指示が共有する唯一の範囲判定", "境界の値は範囲内に含める"]
}
*/
pub fn within_pickup_range(player: [f32; 3], position: [f32; 3]) -> bool {
    pickup_dist_sq(player, position) <= PICKUP_RANGE_M * PICKUP_RANGE_M
}

/*
{
  "責務": { "PickError": "拾得が失敗した理由を表す" },
  "処理": ["SlotFull: 武器枠（ピストル枠を含む）が空いていない", "CapReached: 回復の所持上限に達している", "ArmorNotBetter: 今の防具以上ではない", "OutOfRange: 拾得距離の外にいる"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickError {
    /// 武器枠が空いていない
    SlotFull,
    /// 回復の所持上限に達している
    CapReached,
    /// 今の防具より上位ではない
    ArmorNotBetter,
    /// 拾得距離の外にいる
    OutOfRange,
}

/*
{
  "責務": { "Inventory": "プレイヤーの所持品（武器枠・弾薬・回復・防具）を管理する" },
  "フィールド": {
    "weapons": "武器枠。0 と 1 が武器枠、2 がピストル枠",
    "ammo": "弾薬の所持発数（AmmoKind の順）",
    "heals": "回復の所持数（HealKind の順）",
    "armor": "装着中の防具（無ければ None）"
  },
  "補足": ["ピストルは必ずピストル枠に入り、武器枠には入らない", "武器枠が埋まっていれば拾えない（入れ替えは呼び出し側が決める）"]
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    /// 武器枠（0・1 が武器枠、2 がピストル枠）
    weapons: [Option<WeaponKind>; 3],
    /// 弾薬の所持発数（AmmoKind の順）
    ammo: [u32; 4],
    /// 回復の所持数（HealKind の順）
    heals: [u32; 4],
    /// 装着中の防具
    armor: Option<ArmorKind>,
}

impl Default for Inventory {
    /*
    {
      "責務": { "default": "何も持たない空の所持品を作る" },
      "戻り値": { "inventory": "武器枠・弾薬・回復・防具がすべて空の所持品" }
    }
    */
    /// 空の所持品を作る。
    fn default() -> Self {
        Self {
            weapons: [None; 3],
            ammo: [0; 4],
            heals: [0; 4],
            armor: None,
        }
    }
}

impl Inventory {
    /*
    {
      "責務": { "weapon_at": "指定の武器枠の中身を返す" },
      "引数": { "slot": "武器枠の添字（0・1・2）" },
      "戻り値": { "weapon": "その枠の武器（空なら None）" }
    }
    */
    /// 指定の武器枠の中身を返す。
    pub fn weapon_at(&self, slot: usize) -> Option<WeaponKind> {
        self.weapons.get(slot).copied().flatten()
    }

    /*
    {
      "責務": { "ammo_of": "指定の弾薬の所持発数を返す" },
      "引数": { "kind": "弾薬の種類" },
      "戻り値": { "amount": "所持発数" }
    }
    */
    /// 弾薬の所持発数を返す。
    pub fn ammo_of(&self, kind: AmmoKind) -> u32 {
        self.ammo[kind.index()]
    }

    /*
    {
      "責務": { "heal_count": "指定の回復の所持数を返す" },
      "引数": { "kind": "回復の種類" },
      "戻り値": { "count": "所持数" }
    }
    */
    /// 回復の所持数を返す。
    pub fn heal_count(&self, kind: HealKind) -> u32 {
        self.heals[kind.index()]
    }

    /*
    {
      "責務": { "armor": "装着中の防具を返す" },
      "戻り値": { "armor": "防具（無ければ None）" }
    }
    */
    /// 装着中の防具を返す。
    pub fn armor(&self) -> Option<ArmorKind> {
        self.armor
    }

    /*
    {
      "責務": { "try_add": "中身を所持品へ入れる。枠や上限で入らなければ理由を返す" },
      "処理": [
        "武器はピストル枠か武器枠の空きに入れる",
        "弾薬は発数を加える",
        "回復は所持上限未満なら1個増やす",
        "防具は今より上位のものだけ装着する"
      ],
      "引数": { "kind": "拾う中身" },
      "戻り値": { "result": "成功なら Ok、失敗なら PickError" },
      "副作用": { "inventory": "成功時のみ所持品が変わる" },
      "エラー": { "SlotFull": "武器枠が空いていない", "CapReached": "回復の上限に達している", "ArmorNotBetter": "防具が今以上ではない" }
    }
    */
    /// 中身を所持品へ入れる。
    pub fn try_add(&mut self, kind: ItemKind) -> Result<(), PickError> {
        match kind {
            ItemKind::Weapon(WeaponKind::Pistol) => {
                // ピストルはピストル枠（添字2）だけに入る
                if self.weapons[2].is_some() {
                    return Err(PickError::SlotFull);
                }
                self.weapons[2] = Some(WeaponKind::Pistol);
            }
            ItemKind::Weapon(w) => {
                // 武器枠（0・1）の最初の空きに入れる
                match (0..2).find(|&i| self.weapons[i].is_none()) {
                    Some(i) => self.weapons[i] = Some(w),
                    None => return Err(PickError::SlotFull),
                }
            }
            ItemKind::Ammo { kind, amount } => {
                let slot = &mut self.ammo[kind.index()];
                *slot = slot.saturating_add(amount);
            }
            ItemKind::Heal(h) => {
                let slot = &mut self.heals[h.index()];
                if *slot >= h.limit() {
                    return Err(PickError::CapReached);
                }
                *slot += 1;
            }
            ItemKind::Armor(a) => {
                // 今より上位の防具だけ置き換える
                let better = match self.armor {
                    Some(cur) => a.rank() > cur.rank(),
                    None => true,
                };
                if !better {
                    return Err(PickError::ArmorNotBetter);
                }
                self.armor = Some(a);
            }
        }
        Ok(())
    }
}

/*
{
  "責務": { "pick_up": "拾得距離を確かめてから所持品へ入れる" },
  "処理": ["can_pick_up で距離を判定する", "距離の外なら何もせず OutOfRange を返す", "距離内なら try_add に任せる"],
  "引数": {
    "inventory": "所持品",
    "item": "拾う拾得物",
    "player": "プレイヤーの位置"
  },
  "戻り値": { "result": "成功なら Ok、失敗なら PickError" },
  "副作用": { "inventory": "成功時のみ所持品が変わる" },
  "エラー": { "OutOfRange": "拾得距離の外にいる" }
}
*/
pub fn pick_up(inventory: &mut Inventory, item: &LootItem, player: [f32; 3]) -> Result<(), PickError> {
    if !can_pick_up(player, item) {
        return Err(PickError::OutOfRange);
    }
    inventory.try_add(item.kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用に n 個のスポット位置を作る（x を 1m ずつずらす）。
    fn spots(n: usize, y: f32) -> Vec<[f32; 3]> {
        (0..n).map(|i| [i as f32, y, 0.0]).collect()
    }

    // 同じシードと同じ入力から同じ配置になることを確認する
    #[test]
    fn loot_same_seed_same_placement() {
        let buildings = vec![
            BuildingSpots { tier: BuildingTier::Small, spots: spots(10, 0.0) },
            BuildingSpots { tier: BuildingTier::Large, spots: spots(12, 5.0) },
        ];
        let outdoor = spots(60, 9.0);
        let a = generate_loot(42, &buildings, &outdoor);
        let b = generate_loot(42, &buildings, &outdoor);
        assert_eq!(a, b);
    }

    // 違うシードでは配置が変わることを確認する
    #[test]
    fn loot_different_seed_different_placement() {
        let outdoor = spots(60, 9.0);
        let a = generate_loot(1, &[], &outdoor);
        let b = generate_loot(2, &[], &outdoor);
        assert_ne!(a, b);
    }

    // 屋外の個数が OUTDOOR_SPAWN_COUNT になり、スポットが少なければ全件になることを確認する
    #[test]
    fn loot_outdoor_count() {
        let many = generate_loot(7, &[], &spots(100, 0.0));
        assert_eq!(many.len(), OUTDOOR_SPAWN_COUNT);
        assert_eq!(OUTDOOR_SPAWN_COUNT, 40);
        let few = generate_loot(7, &[], &spots(10, 0.0));
        assert_eq!(few.len(), 10);
    }

    // 建物の階級ごとのスポーン数（小3・中5・大8）を確認する
    #[test]
    fn loot_building_spawn_counts() {
        assert_eq!(BuildingTier::Small.spawn_count(), 3);
        assert_eq!(BuildingTier::Medium.spawn_count(), 5);
        assert_eq!(BuildingTier::Large.spawn_count(), 8);
        for tier in [BuildingTier::Small, BuildingTier::Medium, BuildingTier::Large] {
            let b = vec![BuildingSpots { tier, spots: spots(20, 0.0) }];
            let items = generate_loot(3, &b, &[]);
            assert_eq!(items.len(), tier.spawn_count());
        }
    }

    // 建物内のスポットは重複せず、スポット数がスポーン数より少なければその数までになることを確認する
    #[test]
    fn loot_building_spots_distinct_and_capped() {
        let b = vec![BuildingSpots { tier: BuildingTier::Large, spots: spots(20, 0.0) }];
        let items = generate_loot(11, &b, &[]);
        assert_eq!(items.len(), 8);
        for (i, a) in items.iter().enumerate() {
            for other in items.iter().skip(i + 1) {
                assert_ne!(a.position, other.position);
            }
        }
        let small_spots = vec![BuildingSpots { tier: BuildingTier::Large, spots: spots(2, 0.0) }];
        assert_eq!(generate_loot(11, &small_spots, &[]).len(), 2);
    }

    // 配置の番号が 0 から順に振られることを確認する
    #[test]
    fn loot_ids_are_sequential() {
        let items = generate_loot(5, &[], &spots(15, 0.0));
        for (i, item) in items.iter().enumerate() {
            assert_eq!(item.id, i as u32);
        }
    }

    // カテゴリと武器・回復・防具の内訳の重みが表どおりであることを確認する
    #[test]
    fn loot_weights_match_table() {
        let cat = [
            (SpotTier::Building(BuildingTier::Small), [25, 30, 35, 10]),
            (SpotTier::Building(BuildingTier::Medium), [30, 25, 30, 15]),
            (SpotTier::Building(BuildingTier::Large), [35, 20, 25, 20]),
            (SpotTier::Outdoor, [15, 40, 40, 5]),
        ];
        for (tier, w) in cat {
            assert_eq!(tier.category_weights(), w);
            assert_eq!(w.iter().sum::<u32>(), 100);
        }
        // 武器の内訳は階級ごとに合計 100 になる
        for tier in [BuildingTier::Small, BuildingTier::Medium, BuildingTier::Large] {
            let sum: u32 = SpotTier::Building(tier).weapon_weights().iter().sum();
            assert_eq!(sum, 100);
        }
        assert_eq!(SpotTier::Building(BuildingTier::Large).weapon_weights(), [10, 40, 25, 25]);
        assert_eq!(SpotTier::Building(BuildingTier::Small).weapon_weights(), [50, 25, 20, 5]);
        // 大建物は救急キットと注射器、重装が増える
        assert_eq!(SpotTier::Building(BuildingTier::Large).heal_weights(), [50, 30, 25, 10]);
        assert_eq!(SpotTier::Building(BuildingTier::Large).armor_weights(), [30, 70]);
        assert_eq!(SpotTier::Building(BuildingTier::Small).armor_weights(), [70, 30]);
    }

    // 大建物はスナイパーが出やすく、小建物はピストルが出やすいことを確認する
    #[test]
    fn loot_tier_weights_shift_distribution() {
        let count = |tier: SpotTier, target: WeaponKind| {
            let mut rng = DetRng::from_seed(99);
            let mut n = 0;
            for _ in 0..4000 {
                if let ItemKind::Weapon(w) = roll_item(&mut rng, tier) {
                    if w == target {
                        n += 1;
                    }
                }
            }
            n
        };
        let small = SpotTier::Building(BuildingTier::Small);
        let large = SpotTier::Building(BuildingTier::Large);
        assert!(count(large, WeaponKind::Sniper) > count(small, WeaponKind::Sniper));
        assert!(count(small, WeaponKind::Pistol) > count(large, WeaponKind::Pistol));
    }

    // 弾薬の発数が 1弾倉分〜2弾倉分に収まることを確認する
    #[test]
    fn loot_ammo_amount_in_range() {
        let mut rng = DetRng::from_seed(8);
        for _ in 0..2000 {
            if let ItemKind::Ammo { kind, amount } = roll_item(&mut rng, SpotTier::Outdoor) {
                assert!(amount >= kind.magazine());
                assert!(amount <= kind.magazine() * 2);
            }
        }
    }

    // 拾得距離の内側は拾え、外側は拾えないことを確認する
    #[test]
    fn loot_pickup_range() {
        let item = LootItem {
            id: 0,
            kind: ItemKind::Heal(HealKind::Bandage),
            position: [10.0, 0.0, 0.0],
        };
        assert!(can_pick_up([10.0, 0.0, 0.0], &item));
        assert!(can_pick_up([10.0 + PICKUP_RANGE_M, 0.0, 0.0], &item));
        assert!(!can_pick_up([10.0 + PICKUP_RANGE_M + 0.5, 0.0, 0.0], &item));
    }

    // 距離の外では拾えず、所持品が変わらないことを確認する
    #[test]
    fn loot_pick_up_out_of_range_keeps_inventory() {
        let item = LootItem {
            id: 0,
            kind: ItemKind::Weapon(WeaponKind::Sniper),
            position: [0.0, 0.0, 0.0],
        };
        let mut inv = Inventory::default();
        let before = inv.clone();
        assert_eq!(pick_up(&mut inv, &item, [50.0, 0.0, 0.0]), Err(PickError::OutOfRange));
        assert_eq!(inv, before);
        assert_eq!(pick_up(&mut inv, &item, [0.5, 0.0, 0.0]), Ok(()));
        assert_eq!(inv.weapon_at(0), Some(WeaponKind::Sniper));
    }

    // 武器枠は2枠、ピストルは専用枠に入り、それ以上は入らないことを確認する
    #[test]
    fn loot_weapon_slots() {
        let mut inv = Inventory::default();
        assert_eq!(inv.try_add(ItemKind::Weapon(WeaponKind::AssaultRifle)), Ok(()));
        assert_eq!(inv.try_add(ItemKind::Weapon(WeaponKind::Shotgun)), Ok(()));
        // 武器枠が埋まっていれば、スナイパーは入らない
        assert_eq!(inv.try_add(ItemKind::Weapon(WeaponKind::Sniper)), Err(PickError::SlotFull));
        // ピストルはピストル枠に入る
        assert_eq!(inv.try_add(ItemKind::Weapon(WeaponKind::Pistol)), Ok(()));
        assert_eq!(inv.weapon_at(2), Some(WeaponKind::Pistol));
        // ピストル枠が埋まったら、もう一丁は入らない
        assert_eq!(inv.try_add(ItemKind::Weapon(WeaponKind::Pistol)), Err(PickError::SlotFull));
        assert_eq!(inv.weapon_at(0), Some(WeaponKind::AssaultRifle));
        assert_eq!(inv.weapon_at(1), Some(WeaponKind::Shotgun));
    }

    // ピストルは武器枠に入らず、ピストル枠だけに入ることを確認する
    #[test]
    fn loot_pistol_never_uses_main_slot() {
        let mut inv = Inventory::default();
        assert_eq!(inv.try_add(ItemKind::Weapon(WeaponKind::Pistol)), Ok(()));
        assert_eq!(inv.weapon_at(0), None);
        assert_eq!(inv.weapon_at(1), None);
        assert_eq!(inv.weapon_at(2), Some(WeaponKind::Pistol));
    }

    // 回復は所持上限まで入り、上限を超えると入らないことを確認する
    #[test]
    fn loot_heal_cap() {
        let mut inv = Inventory::default();
        for _ in 0..5 {
            assert_eq!(inv.try_add(ItemKind::Heal(HealKind::Bandage)), Ok(()));
        }
        assert_eq!(inv.heal_count(HealKind::Bandage), 5);
        assert_eq!(inv.try_add(ItemKind::Heal(HealKind::Bandage)), Err(PickError::CapReached));
        assert_eq!(inv.heal_count(HealKind::Bandage), 5);
        assert_eq!(HealKind::Medkit.limit(), 2);
        assert_eq!(HealKind::ShieldDrink.limit(), 3);
        assert_eq!(HealKind::Booster.limit(), 2);
    }

    // 弾薬は種類ごとに加算されることを確認する
    #[test]
    fn loot_ammo_accumulates() {
        let mut inv = Inventory::default();
        let a = ItemKind::Ammo { kind: AmmoKind::Rifle, amount: 30 };
        let b = ItemKind::Ammo { kind: AmmoKind::Rifle, amount: 45 };
        assert_eq!(inv.try_add(a), Ok(()));
        assert_eq!(inv.try_add(b), Ok(()));
        assert_eq!(inv.ammo_of(AmmoKind::Rifle), 75);
        assert_eq!(inv.ammo_of(AmmoKind::Pistol), 0);
    }

    // 防具は今より上位のものだけ装着されることを確認する
    #[test]
    fn loot_armor_only_upgrades() {
        let mut inv = Inventory::default();
        assert_eq!(inv.try_add(ItemKind::Armor(ArmorKind::Light)), Ok(()));
        assert_eq!(inv.try_add(ItemKind::Armor(ArmorKind::Heavy)), Ok(()));
        assert_eq!(inv.armor(), Some(ArmorKind::Heavy));
        assert_eq!(inv.try_add(ItemKind::Armor(ArmorKind::Light)), Err(PickError::ArmorNotBetter));
        assert_eq!(inv.armor(), Some(ArmorKind::Heavy));
    }

    // 固定のアイテムIDが仕様どおりであることを確認する
    #[test]
    fn loot_item_ids_fixed() {
        assert_eq!(WeaponKind::Pistol.id(), "pistol");
        assert_eq!(WeaponKind::AssaultRifle.id(), "assault_rifle");
        assert_eq!(WeaponKind::Shotgun.id(), "shotgun");
        assert_eq!(WeaponKind::Sniper.id(), "sniper");
        assert_eq!(AmmoKind::Pistol.id(), "ammo_pistol");
        assert_eq!(AmmoKind::Rifle.id(), "ammo_rifle");
        assert_eq!(AmmoKind::Shotgun.id(), "ammo_shotgun");
        assert_eq!(AmmoKind::Sniper.id(), "ammo_sniper");
        assert_eq!(HealKind::Bandage.id(), "bandage");
        assert_eq!(HealKind::Medkit.id(), "medkit");
        assert_eq!(HealKind::ShieldDrink.id(), "shield_drink");
        assert_eq!(HealKind::Booster.id(), "booster");
        assert_eq!(ArmorKind::Light.id(), "armor_light");
        assert_eq!(ArmorKind::Heavy.id(), "armor_heavy");
    }
}
