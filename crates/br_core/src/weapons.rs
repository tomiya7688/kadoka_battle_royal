//! 武器定義・拡散・減衰。数値の正本は docs/spec/battle-royale/game-design.md の「4. 武器」。

use crate::rng::DetRng;

/*
{
  "責務": { "WeaponKind": "武器の種類（4種）を表し、アイテムIDと弾薬IDの対応を持つ" },
  "処理": ["item_id で武器のアイテムIDを返す", "spec で武器の数値定義を返す"],
  "補足": ["アイテムIDは tasks.md の共通ルールどおり固定の文字列を使う", "ピストルは所持の3本目として全員が持つ"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponKind {
    /// ピストル（サブ武器）
    Pistol,
    /// アサルトライフル
    AssaultRifle,
    /// ショットガン（散弾）
    Shotgun,
    /// スナイパーライフル（ボルトアクション）
    Sniper,
}

/*
{
  "責務": { "Aim": "武器を構えている姿勢（腰撃ち・ADS）を表し、拡散の大きさを切り替える" },
  "補足": ["Hip は腰だめ、Ads は照準（ADS）を覗いている状態"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// 腰撃ち（腰だめ）
    Hip,
    /// 照準を覗いた状態（ADS）
    Ads,
}

/*
{
  "責務": { "WeaponSpec": "1種類の武器の数値（ダメージ・連射・弾数・射程・拡散・装填）を保持する" },
  "フィールド": {
    "item_id": "武器のアイテムID（固定文字列）",
    "ammo_id": "使う弾薬のアイテムID（固定文字列）",
    "damage_per_hit": "1発（ショットガンは1粒）の胴に当たった時の基礎ダメージ",
    "pellets": "1回の射撃で出る粒の数（ショットガンのみ8、他は1）",
    "fire_interval_s": "連射間隔（秒）",
    "magazine": "弾倉の弾数",
    "reserve_guide": "初期に拾う予備弾の目安（予備弾の1弾倉分〜2弾倉分の基準）",
    "range_m": "射程（メートル）。これを超えると当たらない",
    "spread_hip_deg": "腰撃ちの拡散の半頂角（度）。ショットガンは粒ごとの値",
    "spread_ads_deg": "構え・ADSの拡散の半頂角（度）。ショットガンは粒ごとの値",
    "reload_s": "リロード時間（秒）。ショットガンは1発ずつ装填する時間",
    "headshot_multiplier": "ヘッドショットの倍率",
    "automatic": "押しっぱなしで連射するかどうか"
  },
  "補足": ["数値の出典は game-design.md の「4. 武器」の表と距離減衰の表"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponSpec {
    pub item_id: &'static str,
    pub ammo_id: &'static str,
    pub damage_per_hit: f32,
    pub pellets: u32,
    pub fire_interval_s: f32,
    pub magazine: u32,
    pub reserve_guide: u32,
    pub range_m: f32,
    pub spread_hip_deg: f32,
    pub spread_ads_deg: f32,
    pub reload_s: f32,
    pub headshot_multiplier: f32,
    pub automatic: bool,
}

// ピストルの数値（game-design.md 4. 武器）
const PISTOL: WeaponSpec = WeaponSpec {
    item_id: "pistol",
    ammo_id: "ammo_pistol",
    damage_per_hit: 22.0,
    pellets: 1,
    fire_interval_s: 0.30,
    magazine: 12,
    reserve_guide: 36,
    range_m: 60.0,
    spread_hip_deg: 1.5,
    spread_ads_deg: 0.6,
    reload_s: 1.4,
    headshot_multiplier: 2.0,
    automatic: false,
};

// アサルトライフルの数値（game-design.md 4. 武器）
const ASSAULT_RIFLE: WeaponSpec = WeaponSpec {
    item_id: "assault_rifle",
    ammo_id: "ammo_rifle",
    damage_per_hit: 18.0,
    pellets: 1,
    fire_interval_s: 0.10,
    magazine: 30,
    reserve_guide: 90,
    range_m: 120.0,
    spread_hip_deg: 2.5,
    spread_ads_deg: 1.0,
    reload_s: 2.2,
    headshot_multiplier: 2.0,
    automatic: true,
};

// ショットガンの数値（game-design.md 4. 武器）。1粒10の8粒で合計80
const SHOTGUN: WeaponSpec = WeaponSpec {
    item_id: "shotgun",
    ammo_id: "ammo_shotgun",
    damage_per_hit: 10.0,
    pellets: 8,
    fire_interval_s: 0.90,
    magazine: 6,
    reserve_guide: 18,
    range_m: 25.0,
    spread_hip_deg: 6.0,
    spread_ads_deg: 4.0,
    reload_s: 0.6,
    headshot_multiplier: 1.5,
    automatic: false,
};

// スナイパーの数値（game-design.md 4. 武器）。弾道はヒットスキャン
const SNIPER: WeaponSpec = WeaponSpec {
    item_id: "sniper",
    ammo_id: "ammo_sniper",
    damage_per_hit: 85.0,
    pellets: 1,
    fire_interval_s: 1.50,
    magazine: 5,
    reserve_guide: 15,
    range_m: 300.0,
    spread_hip_deg: 0.3,
    spread_ads_deg: 0.0,
    reload_s: 2.8,
    headshot_multiplier: 2.5,
    automatic: false,
};

/*
{
  "責務": { "spec": "武器の種類から数値定義を返す" },
  "処理": ["武器の種類に対応する定数の参照を返す"],
  "引数": { "kind": "武器の種類" },
  "戻り値": { "spec": "その武器の数値定義（プログラム全体で共有される定数）" }
}
*/
/// 武器の種類から数値定義を返す。
pub fn spec(kind: WeaponKind) -> &'static WeaponSpec {
    match kind {
        WeaponKind::Pistol => &PISTOL,
        WeaponKind::AssaultRifle => &ASSAULT_RIFLE,
        WeaponKind::Shotgun => &SHOTGUN,
        WeaponKind::Sniper => &SNIPER,
    }
}

/*
{
  "責務": { "spread_deg": "武器と構えから、粒1つ（または弾1発）に使う拡散の半頂角（度）を返す" },
  "処理": ["武器の定義を取る", "構えが腰撃ちなら腰撃ちの値、ADS なら ADS の値を選ぶ"],
  "引数": { "kind": "武器の種類", "aim": "腰撃ちか ADS か" },
  "戻り値": { "deg": "拡散の半頂角（度）。0 なら弾は真っ直ぐ飛ぶ" }
}
*/
/// 武器と構えから拡散の半頂角（度）を返す。
pub fn spread_deg(kind: WeaponKind, aim: Aim) -> f32 {
    let s = spec(kind);
    match aim {
        Aim::Hip => s.spread_hip_deg,
        Aim::Ads => s.spread_ads_deg,
    }
}

/*
{
  "責務": { "falloff_multiplier": "射程に対する距離の割合から、距離減衰の倍率（3段階）を返す" },
  "処理": ["距離を射程で割って割合を出す", "40%以下は 1.00、70%以下は 0.85、100%以下は 0.65 を返す", "射程を超えたら 0（当たらない）を返す"],
  "引数": { "distance_m": "射手と当たった点の距離（メートル）", "range_m": "武器の射程（メートル）" },
  "戻り値": { "multiplier": "距離減衰の倍率（0.0・0.65・0.85・1.0 のいずれか）" },
  "補足": ["境界の値（40%・70%・100%ちょうど）は手前の段階に含める", "game-design.md 4. 武器 の距離減衰の表に従う"]
}
*/
/// 距離から距離減衰の倍率（3段階）を返す。
pub fn falloff_multiplier(distance_m: f32, range_m: f32) -> f32 {
    // 射程が 0 以下の武器はないが、割り算の不正を避けるため射程超過扱いにする
    if range_m <= 0.0 {
        return 0.0;
    }
    let ratio = distance_m / range_m;
    if ratio <= 0.4 {
        1.00
    } else if ratio <= 0.7 {
        0.85
    } else if ratio <= 1.0 {
        0.65
    } else {
        // 射程超過は当たらない
        0.0
    }
}

/*
{
  "責務": { "perturb_direction": "基準の向きに拡散の円錐内でランダムなずれを加えた向きを返す" },
  "処理": ["基準の向きに直交する2方向の基底を作る", "円盤内の一様な点を乱数で選ぶ（半径は sqrt で一様化）", "円盤の点を半頂角の正接で基準の向きにずらす", "ずらした向きを単位ベクトルにする"],
  "引数": {
    "dir": "基準の向き（単位ベクトル）",
    "spread_deg": "拡散の半頂角（度）。0 ならずれない",
    "rng": "決定的な乱数生成器（呼ぶたびに内部状態が進む）"
  },
  "戻り値": { "dir": "拡散を加えた向き（単位ベクトル）" },
  "副作用": { "rng": "乱数を2回取り出すので内部状態が進む" },
  "補足": ["三角関数は libm を使い、OS 間で同じ結果になるようにする", "基準の向きがほぼ真上・真下の時は基底の補助ベクトルを X 軸に変える"]
}
*/
/// 拡散を加えた向きを返す。
pub fn perturb_direction(dir: [f32; 3], spread_deg: f32, rng: &mut DetRng) -> [f32; 3] {
    // 拡散 0 なら乱数を使わず基準の向きをそのまま返す（乱数列を進めない）
    if spread_deg <= 0.0 {
        return dir;
    }
    // 基準の向きに直交する基底（right, up2）を作る。真上・真下に近い時は補助ベクトルを変える
    let aux = if dir[1].abs() > 0.999 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = normalize(cross(dir, aux));
    let up2 = cross(right, dir);

    // 円盤内の一様な点を選ぶ（半径は sqrt で面積に比例させる）
    let u = rng.range_f32(0.0, 1.0);
    let theta = rng.range_f32(0.0, 1.0) * core::f32::consts::TAU;
    let radius = libm::sqrtf(u) * libm::tanf(spread_deg.to_radians());
    let ox = radius * libm::cosf(theta);
    let oy = radius * libm::sinf(theta);

    // 基準の向きに円盤の点を加えて正規化する
    normalize([
        dir[0] + right[0] * ox + up2[0] * oy,
        dir[1] + right[1] * ox + up2[1] * oy,
        dir[2] + right[2] * ox + up2[2] * oy,
    ])
}

// 3次元ベクトルの外積
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// ベクトルを単位ベクトルにする。長さ 0 の場合は割らずにそのまま返す
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = libm::sqrtf(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    if len <= 0.0 {
        return v;
    }
    [v[0] / len, v[1] / len, v[2] / len]
}

#[cfg(test)]
mod tests {
    use super::*;

    // 武器の数値が game-design.md の表どおりであることを確認する
    #[test]
    fn weapons_table_values() {
        assert_eq!(spec(WeaponKind::Pistol).damage_per_hit, 22.0);
        assert_eq!(spec(WeaponKind::AssaultRifle).magazine, 30);
        assert_eq!(spec(WeaponKind::Sniper).range_m, 300.0);
        assert_eq!(spec(WeaponKind::Sniper).headshot_multiplier, 2.5);
        assert_eq!(spec(WeaponKind::AssaultRifle).item_id, "assault_rifle");
        assert_eq!(spec(WeaponKind::Shotgun).ammo_id, "ammo_shotgun");
    }

    // ショットガンは 8 粒で合計 80 になることを確認する
    #[test]
    fn weapons_shotgun_pellets_total() {
        let s = spec(WeaponKind::Shotgun);
        assert_eq!(s.pellets, 8);
        assert_eq!(s.damage_per_hit * s.pellets as f32, 80.0);
        assert_eq!(spec(WeaponKind::Pistol).pellets, 1);
    }

    // 拡散が腰撃ちと ADS で切り替わり、スナイパーの ADS は 0 であることを確認する
    #[test]
    fn weapons_spread_by_aim() {
        assert_eq!(spread_deg(WeaponKind::Shotgun, Aim::Hip), 6.0);
        assert_eq!(spread_deg(WeaponKind::Shotgun, Aim::Ads), 4.0);
        assert_eq!(spread_deg(WeaponKind::Sniper, Aim::Ads), 0.0);
        assert!(
            spread_deg(WeaponKind::AssaultRifle, Aim::Ads)
                < spread_deg(WeaponKind::AssaultRifle, Aim::Hip)
        );
    }

    // 距離減衰の3段階と射程超過（0）を確認する。ピストル（射程60m）で境界を見る
    #[test]
    fn weapons_falloff_three_tiers() {
        // 射程の40%以内は 1.00
        assert_eq!(falloff_multiplier(20.0, 60.0), 1.0);
        // 40%〜70% は 0.85
        assert_eq!(falloff_multiplier(30.0, 60.0), 0.85);
        // 70%〜100% は 0.65
        assert_eq!(falloff_multiplier(50.0, 60.0), 0.65);
        // 射程超過は 0
        assert_eq!(falloff_multiplier(61.0, 60.0), 0.0);
    }

    // 射程 0 以下でも 0 を返し、割り算の不正を起こさないことを確認する
    #[test]
    fn weapons_falloff_zero_range() {
        assert_eq!(falloff_multiplier(1.0, 0.0), 0.0);
    }

    // 拡散 0 のときは向きが変わらず、乱数も進まないことを確認する
    #[test]
    fn weapons_perturb_zero_spread_is_identity() {
        let mut rng = DetRng::from_seed(3);
        let before = rng.clone();
        let dir = [0.0, 0.0, 1.0];
        assert_eq!(perturb_direction(dir, 0.0, &mut rng), dir);
        let mut b = before;
        assert_eq!(rng.next_u32(), b.next_u32());
    }

    // 拡散を加えても半頂角の範囲に収まり、同じシードなら同じ向きになることを確認する
    #[test]
    fn weapons_perturb_within_cone_and_deterministic() {
        let dir = [0.0, 0.0, 1.0];
        let limit = 6.0f32.to_radians();
        let mut a = DetRng::from_seed(11);
        let mut b = DetRng::from_seed(11);
        for _ in 0..500 {
            let p = perturb_direction(dir, 6.0, &mut a);
            let q = perturb_direction(dir, 6.0, &mut b);
            assert_eq!(p, q);
            let len = libm::sqrtf(p[0] * p[0] + p[1] * p[1] + p[2] * p[2]);
            assert!((len - 1.0).abs() < 1e-4);
            // 基準との角度（cos）が半頂角の cos 以上であること（誤差を少し許す）
            let cos_angle = p[2];
            assert!(cos_angle >= libm::cosf(limit) - 1e-4);
        }
    }
}
