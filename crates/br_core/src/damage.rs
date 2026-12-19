//! ダメージ計算。部位倍率・距離減衰・防具の吸収を扱う。数値の正本は game-design.md の「3」〜「5」節。

use crate::weapons::{falloff_multiplier, spec, WeaponKind};

/// 防具が吸収する割合（game-design.md 5. 回復と防具: 吸収率 80%）
pub const ARMOR_ABSORB_RATE: f32 = 0.8;

/// 手足に当たった時の倍率（game-design.md 3: 手足は 0.8 倍）
pub const LIMB_MULTIPLIER: f32 = 0.8;

/// 胴に当たった時の倍率（game-design.md 3: 胴は 1.0 倍）
pub const BODY_MULTIPLIER: f32 = 1.0;

/*
{
  "責務": { "HitZone": "弾が当たった部位（頭・胴・手足）を表す" },
  "補足": ["頭の倍率は武器ごとに違うため、WeaponSpec の headshot_multiplier を使う"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    /// 頭（ヘッドショット）
    Head,
    /// 胴
    Body,
    /// 手足
    Limb,
}

/*
{
  "責務": { "DamageOutcome": "1回のダメージを適用した後の HP・防具と、防具が吸収した量を保持する" },
  "フィールド": {
    "hp": "適用後の HP（0 未満にはならない）",
    "armor": "適用後の防具残量（0 未満にはならない）",
    "armor_absorbed": "今回の被ダメージで防具が吸収した量（防具の耐久を消費した量）",
    "hp_loss": "今回の被ダメージで HP が減った量"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageOutcome {
    pub hp: f32,
    pub armor: f32,
    pub armor_absorbed: f32,
    pub hp_loss: f32,
}

/*
{
  "責務": { "zone_multiplier": "部位と武器のヘッドショット倍率から、部位の倍率を返す" },
  "処理": ["頭なら武器のヘッドショット倍率を返す", "手足なら 0.8 を返す", "胴なら 1.0 を返す"],
  "引数": { "zone": "当たった部位", "headshot_multiplier": "その武器のヘッドショット倍率" },
  "戻り値": { "multiplier": "部位の倍率" }
}
*/
/// 部位の倍率を返す。
pub fn zone_multiplier(zone: HitZone, headshot_multiplier: f32) -> f32 {
    match zone {
        HitZone::Head => headshot_multiplier,
        HitZone::Limb => LIMB_MULTIPLIER,
        HitZone::Body => BODY_MULTIPLIER,
    }
}

/*
{
  "責務": { "hit_damage": "1粒（または1発）が当たった時の最終的な基礎ダメージを返す" },
  "処理": ["武器の1粒あたりのダメージを取る", "射手との距離から距離減衰の倍率を求める", "部位の倍率を求める", "3つを掛ける"],
  "引数": {
    "kind": "武器の種類",
    "distance_m": "射手と当たった点の距離（メートル）",
    "zone": "当たった部位"
  },
  "戻り値": { "damage": "HP と防具に適用する前の、この1粒（1発）のダメージ" },
  "補足": ["ショットガンは粒ごとに呼ぶ。合計は粒の数だけ足す", "射程超過は倍率 0 でダメージ 0 になる"]
}
*/
/// 1粒（または1発）のダメージを距離と部位から求める。
pub fn hit_damage(kind: WeaponKind, distance_m: f32, zone: HitZone) -> f32 {
    let weapon = spec(kind);
    let falloff = falloff_multiplier(distance_m, weapon.range_m);
    let zone_mult = zone_multiplier(zone, weapon.headshot_multiplier);
    weapon.damage_per_hit * falloff * zone_mult
}

/*
{
  "責務": { "apply_damage": "被ダメージを防具と HP に配分し、適用後の値を返す" },
  "処理": [
    "ダメージが 0 以下なら何もしない",
    "防具が吸収する量を、ダメージの 80% と防具残量の小さい方にする",
    "防具の残量から吸収量を引く",
    "残りのダメージを HP の減少にする",
    "HP と防具を 0 未満にしない"
  ],
  "引数": {
    "hp": "被弾前の HP",
    "armor": "被弾前の防具残量",
    "amount": "防具で配分する前のダメージ量"
  },
  "戻り値": { "outcome": "適用後の HP・防具と、吸収量・HP の減少量" },
  "補足": [
    "防具が先に耐久を消費する。防具の残量が足りない時は、足りない分が HP に入る",
    "防具が 0 になると、以降の被ダメージは全量が HP に入る"
  ]
}
*/
/// 被ダメージを防具と HP に配分し、適用後の値を返す。
pub fn apply_damage(hp: f32, armor: f32, amount: f32) -> DamageOutcome {
    // ダメージが 0 以下（回復の誤入力など）の時は変えない
    if amount <= 0.0 {
        return DamageOutcome {
            hp,
            armor,
            armor_absorbed: 0.0,
            hp_loss: 0.0,
        };
    }

    // 防具の残量は負にしない
    let armor_now = armor.max(0.0);
    // 防具が吸収したい量（80%）と、防具の残量のうち小さい方を吸収量にする
    let absorbed = (amount * ARMOR_ABSORB_RATE).min(armor_now);
    // 吸収しきれなかった分は HP に入る
    let hp_loss = amount - absorbed;

    DamageOutcome {
        hp: (hp - hp_loss).max(0.0),
        armor: armor_now - absorbed,
        armor_absorbed: absorbed,
        hp_loss,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 判定の誤差を許す比較
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    // ヘッドショット・胴・手足の倍率がピストルで正しく掛かることを確認する
    #[test]
    fn damage_headshot_and_zones() {
        // ピストル 22 × 射程40%以内（1.0）× 頭 2.0 = 44
        assert!(near(
            hit_damage(WeaponKind::Pistol, 10.0, HitZone::Head),
            44.0
        ));
        assert!(near(
            hit_damage(WeaponKind::Pistol, 10.0, HitZone::Body),
            22.0
        ));
        assert!(near(
            hit_damage(WeaponKind::Pistol, 10.0, HitZone::Limb),
            17.6
        ));
    }

    // ショットガンの頭は 1.5 倍になることを確認する（1粒 10 × 1.5）
    #[test]
    fn damage_shotgun_headshot_is_1_5() {
        assert!(near(
            hit_damage(WeaponKind::Shotgun, 5.0, HitZone::Head),
            15.0
        ));
    }

    // 距離減衰が被ダメージに掛かり、射程超過は 0 になることを確認する
    #[test]
    fn damage_falloff_applies() {
        // アサルト 18 × 射程100m（83%: 0.65）× 胴 1.0 = 11.7
        assert!(near(
            hit_damage(WeaponKind::AssaultRifle, 100.0, HitZone::Body),
            11.7
        ));
        // ショットガン射程25mの外は 0
        assert!(near(
            hit_damage(WeaponKind::Shotgun, 26.0, HitZone::Body),
            0.0
        ));
    }

    // 防具が残っていれば 80% を吸収し、残り 20% が HP に入ることを確認する
    #[test]
    fn damage_armor_absorbs_80_percent() {
        let out = apply_damage(100.0, 50.0, 10.0);
        assert!(near(out.armor_absorbed, 8.0));
        assert!(near(out.hp_loss, 2.0));
        assert!(near(out.armor, 42.0));
        assert!(near(out.hp, 98.0));
    }

    // 防具の残量が吸収量より少ない時は、残量だけ吸収し、足りない分が HP に入ることを確認する
    #[test]
    fn damage_armor_depleted_passes_rest_to_hp() {
        let out = apply_damage(100.0, 5.0, 10.0);
        assert!(near(out.armor_absorbed, 5.0));
        assert!(near(out.armor, 0.0));
        assert!(near(out.hp_loss, 5.0));
        assert!(near(out.hp, 95.0));
    }

    // 防具がないと全量が HP に入ることを確認する
    #[test]
    fn damage_without_armor_is_full_hp_loss() {
        let out = apply_damage(100.0, 0.0, 10.0);
        assert!(near(out.hp, 90.0));
        assert_eq!(out.armor_absorbed, 0.0);
    }

    // HP は 0 未満にならないことを確認する
    #[test]
    fn damage_hp_floors_at_zero() {
        let out = apply_damage(5.0, 0.0, 10.0);
        assert_eq!(out.hp, 0.0);
    }

    // ダメージ 0 以下では何も変わらないことを確認する
    #[test]
    fn damage_non_positive_is_noop() {
        let out = apply_damage(40.0, 20.0, 0.0);
        assert_eq!(out.hp, 40.0);
        assert_eq!(out.armor, 20.0);
        assert_eq!(out.hp_loss, 0.0);
    }
}
