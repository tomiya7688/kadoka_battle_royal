//! ゲーム設定の数値を持つ構造体。
//!
//! 数値の正本は docs/spec/battle-royale/game-design.md。各値の近くに出典の節番号を書く。
//! serde は使わず、必要な型だけ手書きで定義する。`GameConfig::default()` が設計書の値と一致する。

use std::fmt;

/// 武器のアイテムID（固定。順序は `GameConfig::weapons` の並びと一致させる）。
pub const WEAPON_IDS: [&str; 4] = ["pistol", "assault_rifle", "shotgun", "sniper"];
/// 弾薬のアイテムID（固定。`WEAPON_IDS` と同じ順）。
pub const AMMO_IDS: [&str; 4] = ["ammo_pistol", "ammo_rifle", "ammo_shotgun", "ammo_sniper"];
/// 回復アイテムのID（固定。順序は `GameConfig::heal_items` の並びと一致させる）。
pub const HEAL_IDS: [&str; 4] = ["bandage", "medkit", "shield_drink", "booster"];
/// 防具のID（固定。順序は `GameConfig::armors` の並びと一致させる）。
pub const ARMOR_IDS: [&str; 2] = ["armor_light", "armor_heavy"];

/*
{
  "責務": { "ConfigError": "設定値の範囲外や矛盾を表すエラー" },
  "フィールド": {
    "field": "問題のある設定項目の名前（例: player.max_hp）",
    "reason": "問題の内容（人が読める説明）"
  },
  "補足": ["validate の戻り値として使う", "Display で「項目: 理由」の形に整形する"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigError {
    /// 問題のある設定項目の名前
    pub field: &'static str,
    /// 問題の内容
    pub reason: String,
}

impl fmt::Display for ConfigError {
    /*
    {
      "責務": { "fmt": "エラーを「項目: 理由」の文字列にする" },
      "引数": { "f": "書き出し先の整形器" },
      "戻り値": { "result": "整形の成否" }
    }
    */
    /// エラーを人が読める文字列にする。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.reason)
    }
}

impl std::error::Error for ConfigError {}

/*
{
  "責務": { "check_f32": "f32 の値が [min, max] に入るか検査する" },
  "処理": ["値が min 以上かつ max 以下なら Ok", "NaN は比較が偽になるため範囲外として Err"],
  "引数": {
    "field": "項目名",
    "value": "検査する値",
    "min": "下限（含む）",
    "max": "上限（含む）"
  },
  "戻り値": { "result": "範囲内なら Ok、範囲外なら ConfigError" },
  "エラー": { "ConfigError": "値が範囲外、または NaN のとき" }
}
*/
/// f32 の値が範囲内か調べる。
fn check_f32(field: &'static str, value: f32, min: f32, max: f32) -> Result<(), ConfigError> {
    // 範囲内を肯定の形で判定し、NaN を自然に弾く
    if value >= min && value <= max {
        Ok(())
    } else {
        Err(ConfigError {
            field,
            reason: format!("{value} は {min} 以上 {max} 以下である必要があります"),
        })
    }
}

/*
{
  "責務": { "check_u32": "u32 の値が [min, max] に入るか検査する" },
  "引数": {
    "field": "項目名",
    "value": "検査する値",
    "min": "下限（含む）",
    "max": "上限（含む）"
  },
  "戻り値": { "result": "範囲内なら Ok、範囲外なら ConfigError" },
  "エラー": { "ConfigError": "値が範囲外のとき" }
}
*/
/// u32 の値が範囲内か調べる。
fn check_u32(field: &'static str, value: u32, min: u32, max: u32) -> Result<(), ConfigError> {
    if value >= min && value <= max {
        Ok(())
    } else {
        Err(ConfigError {
            field,
            reason: format!("{value} は {min} 以上 {max} 以下である必要があります"),
        })
    }
}

/*
{
  "責務": { "check_cond": "任意の条件が成り立つか検査する" },
  "引数": {
    "field": "項目名",
    "ok": "条件が成り立つかどうか",
    "reason": "条件が成り立たないときの説明"
  },
  "戻り値": { "result": "条件が成り立てば Ok、成り立たなければ ConfigError" },
  "エラー": { "ConfigError": "ok が false のとき" }
}
*/
/// 任意の条件を検査する。
fn check_cond(field: &'static str, ok: bool, reason: &str) -> Result<(), ConfigError> {
    if ok {
        Ok(())
    } else {
        Err(ConfigError {
            field,
            reason: reason.to_string(),
        })
    }
}

/*
{
  "責務": { "PlayerConfig": "プレイヤーの体力・移動・落下の数値を持つ" },
  "フィールド": {
    "max_hp": "最大HP（出典: 3節）",
    "max_armor": "防具の最大耐久（出典: 3節）",
    "walk_speed_mps": "歩き速度 m/s（出典: 3節）",
    "dash_speed_mps": "ダッシュ速度 m/s（出典: 3節）",
    "crouch_speed_mps": "しゃがみ速度 m/s（出典: 3節）",
    "jump_height_m": "ジャンプ高さ m（出典: 3節）",
    "gravity_mps2": "重力 m/s²（出典: 3節）",
    "eye_height_m": "目の高さ m（出典: 3節）",
    "body_radius_m": "当たり判定の半径 m（出典: 3節）",
    "body_height_m": "当たり判定の高さ m（出典: 3節）",
    "parachute_fall_mps": "パラシュート降下速度 m/s（出典: 3節）",
    "free_fall_mps": "自由落下の速度上限 m/s（出典: 3節）",
    "fall_damage_height_m": "この高さを超える落下でダメージ（出典: 3節）",
    "descent_height_m": "降下開始の高さ m（出典: 1節）",
    "auto_open_height_m": "パラシュートを自動で開く高さ m（出典: 1節）"
  },
  "補足": ["試合中の全プレイヤーで同じ値を使う"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerConfig {
    /// 最大HP（出典: 3節）
    pub max_hp: f32,
    /// 防具の最大耐久（出典: 3節）
    pub max_armor: f32,
    /// 歩き速度 m/s（出典: 3節）
    pub walk_speed_mps: f32,
    /// ダッシュ速度 m/s（出典: 3節）
    pub dash_speed_mps: f32,
    /// しゃがみ速度 m/s（出典: 3節）
    pub crouch_speed_mps: f32,
    /// ジャンプ高さ m（出典: 3節）
    pub jump_height_m: f32,
    /// 重力 m/s²（出典: 3節）
    pub gravity_mps2: f32,
    /// 目の高さ m（出典: 3節）
    pub eye_height_m: f32,
    /// 当たり判定の半径 m（出典: 3節）
    pub body_radius_m: f32,
    /// 当たり判定の高さ m（出典: 3節）
    pub body_height_m: f32,
    /// パラシュート降下速度 m/s（出典: 3節）
    pub parachute_fall_mps: f32,
    /// 自由落下の速度上限 m/s（出典: 3節）
    pub free_fall_mps: f32,
    /// この高さを超える落下でダメージを受ける m（出典: 3節）
    pub fall_damage_height_m: f32,
    /// 降下開始の高さ m（出典: 1節）
    pub descent_height_m: f32,
    /// パラシュートを自動で開く高さ m（出典: 1節）
    pub auto_open_height_m: f32,
}

impl Default for PlayerConfig {
    /*
    {
      "責務": { "default": "設計書3節と1節のプレイヤー値を返す" },
      "戻り値": { "config": "既定のプレイヤー設定" }
    }
    */
    /// 設計書の既定値を返す。
    fn default() -> Self {
        Self {
            max_hp: 100.0,
            max_armor: 100.0,
            walk_speed_mps: 5.0,
            dash_speed_mps: 8.0,
            crouch_speed_mps: 2.5,
            jump_height_m: 1.2,
            gravity_mps2: 20.0,
            eye_height_m: 1.7,
            body_radius_m: 0.4,
            body_height_m: 1.8,
            parachute_fall_mps: 12.0,
            free_fall_mps: 40.0,
            fall_damage_height_m: 4.0,
            descent_height_m: 150.0,
            auto_open_height_m: 30.0,
        }
    }
}

impl PlayerConfig {
    /*
    {
      "責務": { "validate": "プレイヤー設定の値が範囲内か、速度の大小関係が正しいか検査する" },
      "処理": ["各値を範囲で検査する", "ダッシュはしゃがみと歩きより速いことを確かめる", "自由落下はパラシュートより速いことを確かめる"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "範囲外または大小関係が崩れているとき" }
    }
    */
    /// プレイヤー設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_f32("player.max_hp", self.max_hp, 1.0, 1000.0)?;
        check_f32("player.max_armor", self.max_armor, 0.0, 1000.0)?;
        check_f32("player.walk_speed_mps", self.walk_speed_mps, 0.5, 20.0)?;
        check_f32("player.dash_speed_mps", self.dash_speed_mps, 0.5, 30.0)?;
        check_f32("player.crouch_speed_mps", self.crouch_speed_mps, 0.5, 20.0)?;
        check_cond(
            "player.dash_speed_mps",
            self.dash_speed_mps >= self.walk_speed_mps,
            "ダッシュ速度は歩き速度以上である必要があります",
        )?;
        check_cond(
            "player.crouch_speed_mps",
            self.crouch_speed_mps <= self.walk_speed_mps,
            "しゃがみ速度は歩き速度以下である必要があります",
        )?;
        check_f32("player.jump_height_m", self.jump_height_m, 0.1, 10.0)?;
        check_f32("player.gravity_mps2", self.gravity_mps2, 1.0, 100.0)?;
        check_f32("player.eye_height_m", self.eye_height_m, 0.5, 3.0)?;
        check_f32("player.body_radius_m", self.body_radius_m, 0.1, 2.0)?;
        check_f32("player.body_height_m", self.body_height_m, 0.5, 4.0)?;
        check_cond(
            "player.eye_height_m",
            self.eye_height_m <= self.body_height_m,
            "目の高さは当たり判定の高さ以下である必要があります",
        )?;
        check_f32("player.parachute_fall_mps", self.parachute_fall_mps, 1.0, 60.0)?;
        check_f32("player.free_fall_mps", self.free_fall_mps, 1.0, 200.0)?;
        check_cond(
            "player.free_fall_mps",
            self.free_fall_mps >= self.parachute_fall_mps,
            "自由落下の速度はパラシュート降下速度以上である必要があります",
        )?;
        check_f32("player.fall_damage_height_m", self.fall_damage_height_m, 0.0, 100.0)?;
        check_f32("player.descent_height_m", self.descent_height_m, 30.0, 1000.0)?;
        check_f32(
            "player.auto_open_height_m",
            self.auto_open_height_m,
            1.0,
            self.descent_height_m,
        )?;
        Ok(())
    }
}

/*
{
  "責務": { "FireMode": "武器の発射方式を表す" },
  "フィールド": {
    "Single": "1回の操作で1発（単発・散弾・ボルト）",
    "Auto": "押している間は連射する"
  },
  "補足": ["出典: 4節の発射方式"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireMode {
    /// 1回の操作で1発（単発・散弾・ボルト）
    Single,
    /// 押している間は連射する
    Auto,
}

/*
{
  "責務": { "WeaponConfig": "1つの武器の数値を持つ" },
  "フィールド": {
    "id": "武器のアイテムID（固定文字列）",
    "ammo_id": "使う弾薬のアイテムID（固定文字列）",
    "damage_per_pellet": "胴に当たった1発（1粒）のダメージ",
    "pellets": "1発で出る弾の数（散弾のみ8、他は1）",
    "fire_interval_s": "連射間隔 s",
    "fire_mode": "発射方式",
    "magazine": "弾倉数",
    "reserve_ammo_hint": "初期に拾う予備弾の目安",
    "range_m": "射程 m",
    "spread_hip_deg": "腰撃ちの拡散 度（散弾は粒ごと）",
    "spread_ads_deg": "構え（ADS）の拡散 度（散弾は粒ごと）",
    "reload_s": "リロード時間 s（散弾は1発あたり）",
    "reload_per_shell": "1発ずつ装填するか（散弾のみ true）",
    "headshot_mult": "ヘッドショット倍率"
  },
  "補足": ["数値の出典は設計書4節"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponConfig {
    /// 武器のアイテムID
    pub id: &'static str,
    /// 使う弾薬のアイテムID
    pub ammo_id: &'static str,
    /// 胴に当たった1粒のダメージ（出典: 4節）
    pub damage_per_pellet: f32,
    /// 1発の粒数（出典: 4節）
    pub pellets: u32,
    /// 連射間隔 s（出典: 4節）
    pub fire_interval_s: f32,
    /// 発射方式（出典: 4節）
    pub fire_mode: FireMode,
    /// 弾倉数（出典: 4節）
    pub magazine: u32,
    /// 初期に拾う予備弾の目安（出典: 4節）
    pub reserve_ammo_hint: u32,
    /// 射程 m（出典: 4節）
    pub range_m: f32,
    /// 腰撃ちの拡散 度（出典: 4節）
    pub spread_hip_deg: f32,
    /// 構えの拡散 度（出典: 4節）
    pub spread_ads_deg: f32,
    /// リロード時間 s（出典: 4節）
    pub reload_s: f32,
    /// 1発ずつ装填するか（出典: 4節）
    pub reload_per_shell: bool,
    /// ヘッドショット倍率（出典: 4節）
    pub headshot_mult: f32,
}

impl WeaponConfig {
    /*
    {
      "責務": { "validate": "武器1種の値が範囲内か検査する" },
      "処理": ["ID が固定文字列と一致するか見る", "各数値を範囲で検査する", "構えの拡散は腰撃ち以下にする"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "ID や数値が範囲外のとき" }
    }
    */
    /// 武器の設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_cond("weapons.id", !self.id.is_empty(), "武器IDは空にできません")?;
        check_cond("weapons.ammo_id", !self.ammo_id.is_empty(), "弾薬IDは空にできません")?;
        check_f32("weapons.damage_per_pellet", self.damage_per_pellet, 1.0, 500.0)?;
        check_u32("weapons.pellets", self.pellets, 1, 20)?;
        check_f32("weapons.fire_interval_s", self.fire_interval_s, 0.05, 5.0)?;
        check_u32("weapons.magazine", self.magazine, 1, 200)?;
        check_u32("weapons.reserve_ammo_hint", self.reserve_ammo_hint, 0, 500)?;
        check_f32("weapons.range_m", self.range_m, 1.0, 1000.0)?;
        check_f32("weapons.spread_hip_deg", self.spread_hip_deg, 0.0, 45.0)?;
        check_f32("weapons.spread_ads_deg", self.spread_ads_deg, 0.0, 45.0)?;
        check_cond(
            "weapons.spread_ads_deg",
            self.spread_ads_deg <= self.spread_hip_deg,
            "構えの拡散は腰撃ち以下である必要があります",
        )?;
        check_f32("weapons.reload_s", self.reload_s, 0.1, 10.0)?;
        check_f32("weapons.headshot_mult", self.headshot_mult, 1.0, 5.0)?;
        Ok(())
    }
}

/*
{
  "責務": { "DistanceFalloff": "射程に対する距離ごとのダメージ倍率を持つ" },
  "フィールド": {
    "near_ratio": "近距離の終わり（射程に対する割合）",
    "near_mult": "近距離の倍率",
    "mid_ratio": "中距離の終わり（射程に対する割合）",
    "mid_mult": "中距離の倍率",
    "far_mult": "遠距離（mid_ratio から射程まで）の倍率"
  },
  "補足": ["射程を超えたら倍率 0（当たらない）", "出典: 4節の距離減衰表"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct DistanceFalloff {
    /// 近距離の終わり（射程比、出典: 4節）
    pub near_ratio: f32,
    /// 近距離の倍率（出典: 4節）
    pub near_mult: f32,
    /// 中距離の終わり（射程比、出典: 4節）
    pub mid_ratio: f32,
    /// 中距離の倍率（出典: 4節）
    pub mid_mult: f32,
    /// 遠距離の倍率（出典: 4節）
    pub far_mult: f32,
}

impl Default for DistanceFalloff {
    /*
    {
      "責務": { "default": "設計書4節の距離減衰表を返す" },
      "戻り値": { "falloff": "既定の距離減衰" }
    }
    */
    /// 設計書の距離減衰を返す。
    fn default() -> Self {
        Self {
            near_ratio: 0.4,
            near_mult: 1.0,
            mid_ratio: 0.7,
            mid_mult: 0.85,
            far_mult: 0.65,
        }
    }
}

impl DistanceFalloff {
    /*
    {
      "責務": { "validate": "距離減衰の区切りと倍率が正しい順か検査する" },
      "処理": ["区切りは 0 より大きく 1 以下で、近距離より中距離が遠いことを確かめる", "倍率は 0 から 1 の範囲で、遠いほど小さいことを確かめる"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "区切りや倍率の順序が崩れているとき" }
    }
    */
    /// 距離減衰の設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_f32("falloff.near_ratio", self.near_ratio, 0.0, 1.0)?;
        check_f32("falloff.mid_ratio", self.mid_ratio, 0.0, 1.0)?;
        check_cond(
            "falloff.mid_ratio",
            self.mid_ratio > self.near_ratio,
            "中距離の区切りは近距離の区切りより遠い必要があります",
        )?;
        check_f32("falloff.near_mult", self.near_mult, 0.0, 1.0)?;
        check_f32("falloff.mid_mult", self.mid_mult, 0.0, 1.0)?;
        check_f32("falloff.far_mult", self.far_mult, 0.0, 1.0)?;
        check_cond(
            "falloff.mid_mult",
            self.mid_mult <= self.near_mult && self.far_mult <= self.mid_mult,
            "倍率は近距離・中距離・遠距離の順に小さくなる必要があります",
        )?;
        Ok(())
    }
}

/*
{
  "責務": { "HealItemConfig": "回復アイテム1種の数値を持つ" },
  "フィールド": {
    "id": "アイテムID（固定文字列）",
    "hp_restore": "回復するHP",
    "armor_restore": "回復する防具耐久",
    "use_time_s": "使用にかかる時間 s",
    "carry_limit": "所持上限",
    "usable_below_hp": "この HP 以下のときだけ使えるか（None は制限なし）",
    "move_bonus_ratio": "使用後の移動速度の上昇率（0.10 で +10%）",
    "move_bonus_s": "移動速度の上昇が続く時間 s"
  },
  "補足": ["出典は設計書5節"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct HealItemConfig {
    /// アイテムID
    pub id: &'static str,
    /// 回復するHP（出典: 5節）
    pub hp_restore: f32,
    /// 回復する防具耐久（出典: 5節）
    pub armor_restore: f32,
    /// 使用にかかる時間 s（出典: 5節）
    pub use_time_s: f32,
    /// 所持上限（出典: 5節）
    pub carry_limit: u32,
    /// この HP 以下のときだけ使える（None は制限なし、出典: 5節）
    pub usable_below_hp: Option<f32>,
    /// 使用後の移動速度の上昇率（出典: 5節）
    pub move_bonus_ratio: f32,
    /// 移動速度の上昇が続く時間 s（出典: 5節）
    pub move_bonus_s: f32,
}

impl HealItemConfig {
    /*
    {
      "責務": { "validate": "回復アイテム1種の値が範囲内か検査する" },
      "処理": ["ID が空でないか見る", "回復量・時間・上限を範囲で検査する", "何か1つは効果があるか見る"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "値が範囲外、または効果がないとき" }
    }
    */
    /// 回復アイテムの設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_cond("heal.id", !self.id.is_empty(), "アイテムIDは空にできません")?;
        check_f32("heal.hp_restore", self.hp_restore, 0.0, 200.0)?;
        check_f32("heal.armor_restore", self.armor_restore, 0.0, 200.0)?;
        check_f32("heal.use_time_s", self.use_time_s, 0.1, 30.0)?;
        check_u32("heal.carry_limit", self.carry_limit, 1, 20)?;
        if let Some(limit) = self.usable_below_hp {
            check_f32("heal.usable_below_hp", limit, 0.0, 1000.0)?;
        }
        check_f32("heal.move_bonus_ratio", self.move_bonus_ratio, 0.0, 1.0)?;
        check_f32("heal.move_bonus_s", self.move_bonus_s, 0.0, 300.0)?;
        check_cond(
            "heal.hp_restore",
            self.hp_restore > 0.0 || self.armor_restore > 0.0 || self.move_bonus_ratio > 0.0,
            "回復アイテムは HP・防具・移動速度のいずれかに効果が必要です",
        )?;
        Ok(())
    }
}

/*
{
  "責務": { "ArmorConfig": "防具1種の耐久を持つ" },
  "フィールド": {
    "id": "防具のアイテムID（固定文字列）",
    "durability": "耐久（0 になると防具は効果を失う）"
  },
  "補足": ["吸収率は DamageConfig::armor_absorb_ratio で共通に持つ（出典: 5節・3節）"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct ArmorConfig {
    /// 防具のアイテムID
    pub id: &'static str,
    /// 耐久（出典: 5節）
    pub durability: f32,
}

impl ArmorConfig {
    /*
    {
      "責務": { "validate": "防具1種の値が範囲内か検査する" },
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "ID が空、または耐久が範囲外のとき" }
    }
    */
    /// 防具の設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_cond("armors.id", !self.id.is_empty(), "防具IDは空にできません")?;
        check_f32("armors.durability", self.durability, 1.0, 1000.0)
    }
}

/*
{
  "責務": { "DamageConfig": "ダメージの共通係数（防具の吸収率・部位倍率）を持つ" },
  "フィールド": {
    "armor_absorb_ratio": "防具が先に受ける割合（出典: 3節・5節の80%）",
    "limb_mult": "手足への倍率（出典: 3節の0.8倍）",
    "torso_mult": "胴への倍率（出典: 3節の1.0倍）"
  },
  "補足": ["ヘッドショット倍率は武器ごとに WeaponConfig::headshot_mult で持つ"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct DamageConfig {
    /// 防具が先に受ける割合（出典: 3節・5節）
    pub armor_absorb_ratio: f32,
    /// 手足への倍率（出典: 3節）
    pub limb_mult: f32,
    /// 胴への倍率（出典: 3節）
    pub torso_mult: f32,
}

impl Default for DamageConfig {
    /*
    {
      "責務": { "default": "設計書3節と5節のダメージ係数を返す" },
      "戻り値": { "config": "既定のダメージ係数" }
    }
    */
    /// 設計書のダメージ係数を返す。
    fn default() -> Self {
        Self {
            armor_absorb_ratio: 0.8,
            limb_mult: 0.8,
            torso_mult: 1.0,
        }
    }
}

impl DamageConfig {
    /*
    {
      "責務": { "validate": "ダメージ係数が 0 から 1 以内、または妥当な範囲にあるか検査する" },
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "係数が範囲外のとき" }
    }
    */
    /// ダメージ係数を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_f32("damage.armor_absorb_ratio", self.armor_absorb_ratio, 0.0, 1.0)?;
        check_f32("damage.limb_mult", self.limb_mult, 0.0, 5.0)?;
        check_f32("damage.torso_mult", self.torso_mult, 0.0, 5.0)
    }
}

/*
{
  "責務": { "LootCategoryWeights": "建物の階級ごとの種類（武器・弾薬・回復・防具）の重みを持つ" },
  "フィールド": {
    "weapon": "武器の重み",
    "ammo": "弾薬の重み",
    "heal": "回復の重み",
    "armor": "防具の重み"
  },
  "補足": ["重みは相対値で、合計が100である必要はない", "出典は設計書6節"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LootCategoryWeights {
    /// 武器の重み（出典: 6節）
    pub weapon: u32,
    /// 弾薬の重み（出典: 6節）
    pub ammo: u32,
    /// 回復の重み（出典: 6節）
    pub heal: u32,
    /// 防具の重み（出典: 6節）
    pub armor: u32,
}

/*
{
  "責務": { "RouteClassConfig": "建物の階級1つ分のルート重みを持つ" },
  "フィールド": {
    "category": "種類（武器・弾薬・回復・防具）の重み",
    "weapon": "武器4種の重み（WEAPON_IDS の順）",
    "heal": "回復4種の重み（HEAL_IDS の順）",
    "armor": "防具2種の重み（ARMOR_IDS の順）"
  },
  "補足": ["屋外（散在）は設計書6節に武器内重みの記載がないため、仮に小建物と同じ値を置く"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct RouteClassConfig {
    /// 種類の重み（出典: 6節）
    pub category: LootCategoryWeights,
    /// 武器4種の重み（出典: 6節）
    pub weapon: [u32; 4],
    /// 回復4種の重み（出典: 6節）
    pub heal: [u32; 4],
    /// 防具2種の重み（出典: 6節）
    pub armor: [u32; 2],
}

/*
{
  "責務": { "RouteConfig": "拾得物（ルート）の数と重みを持つ" },
  "フィールド": {
    "small_spawn_per_building": "小建物1棟のスポーン数（出典: 6節）",
    "medium_spawn_per_building": "中建物1棟のスポーン数（出典: 6節）",
    "large_spawn_per_building": "大建物1棟のスポーン数（出典: 6節）",
    "outdoor_total": "屋外（散在）の総数（出典: 6節、約40個）",
    "small": "小建物の重み",
    "medium": "中建物の重み",
    "large": "大建物（中央を含む）の重み",
    "outdoor": "屋外の重み",
    "ammo_min_magazines": "弾薬を出す下限（弾倉数）（出典: 6節）",
    "ammo_max_magazines": "弾薬を出す上限（弾倉数）（出典: 6節）"
  },
  "補足": ["大建物の回復は救急キット30・注射器10に増やす（HEAL_IDS の順 [50,30,25,10]）"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct RouteConfig {
    /// 小建物1棟のスポーン数（出典: 6節）
    pub small_spawn_per_building: u32,
    /// 中建物1棟のスポーン数（出典: 6節）
    pub medium_spawn_per_building: u32,
    /// 大建物1棟のスポーン数（出典: 6節）
    pub large_spawn_per_building: u32,
    /// 屋外（散在）の総数（出典: 6節）
    pub outdoor_total: u32,
    /// 小建物の重み（出典: 6節）
    pub small: RouteClassConfig,
    /// 中建物の重み（出典: 6節）
    pub medium: RouteClassConfig,
    /// 大建物（中央を含む）の重み（出典: 6節）
    pub large: RouteClassConfig,
    /// 屋外の重み（出典: 6節）
    pub outdoor: RouteClassConfig,
    /// 弾薬を出す下限（弾倉数、出典: 6節）
    pub ammo_min_magazines: u32,
    /// 弾薬を出す上限（弾倉数、出典: 6節）
    pub ammo_max_magazines: u32,
}

impl Default for RouteConfig {
    /*
    {
      "責務": { "default": "設計書6節のルート表を返す" },
      "戻り値": { "config": "既定のルート設定" }
    }
    */
    /// 設計書のルート表を返す。
    fn default() -> Self {
        // 屋外の武器・回復・防具の内訳は設計書に無いため、小建物と同じ値を仮に置く
        let small = RouteClassConfig {
            category: LootCategoryWeights {
                weapon: 25,
                ammo: 30,
                heal: 35,
                armor: 10,
            },
            weapon: [50, 25, 20, 5],
            heal: [50, 20, 25, 5],
            armor: [70, 30],
        };
        let medium = RouteClassConfig {
            category: LootCategoryWeights {
                weapon: 30,
                ammo: 25,
                heal: 30,
                armor: 15,
            },
            weapon: [25, 40, 25, 10],
            heal: [50, 20, 25, 5],
            armor: [70, 30],
        };
        let large = RouteClassConfig {
            category: LootCategoryWeights {
                weapon: 35,
                ammo: 20,
                heal: 25,
                armor: 20,
            },
            weapon: [10, 40, 25, 25],
            heal: [50, 30, 25, 10],
            armor: [30, 70],
        };
        let outdoor = RouteClassConfig {
            category: LootCategoryWeights {
                weapon: 15,
                ammo: 40,
                heal: 40,
                armor: 5,
            },
            weapon: [50, 25, 20, 5],
            heal: [50, 20, 25, 5],
            armor: [70, 30],
        };
        Self {
            small_spawn_per_building: 3,
            medium_spawn_per_building: 5,
            large_spawn_per_building: 8,
            outdoor_total: 40,
            small,
            medium,
            large,
            outdoor,
            ammo_min_magazines: 1,
            ammo_max_magazines: 2,
        }
    }
}

impl RouteConfig {
    /*
    {
      "責務": { "validate": "ルートの数・重み・弾薬の範囲が正しいか検査する" },
      "処理": ["スポーン数を範囲で見る", "種類・武器・回復・防具の重みは各集合の合計が 0 でないか見る", "弾薬の下限は1以上で上限以下か見る"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "数値が範囲外、または重みの合計が 0 のとき" }
    }
    */
    /// ルート設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_u32("route.small_spawn_per_building", self.small_spawn_per_building, 0, 50)?;
        check_u32("route.medium_spawn_per_building", self.medium_spawn_per_building, 0, 50)?;
        check_u32("route.large_spawn_per_building", self.large_spawn_per_building, 0, 50)?;
        check_u32("route.outdoor_total", self.outdoor_total, 0, 1000)?;
        for (name, class) in [
            ("route.small", &self.small),
            ("route.medium", &self.medium),
            ("route.large", &self.large),
            ("route.outdoor", &self.outdoor),
        ] {
            let c = class.category;
            check_cond(
                name,
                c.weapon + c.ammo + c.heal + c.armor > 0,
                "種類の重みの合計は 0 より大きい必要があります",
            )?;
            check_cond(
                name,
                class.weapon.iter().sum::<u32>() > 0,
                "武器の重みの合計は 0 より大きい必要があります",
            )?;
            check_cond(
                name,
                class.heal.iter().sum::<u32>() > 0,
                "回復の重みの合計は 0 より大きい必要があります",
            )?;
            check_cond(
                name,
                class.armor.iter().sum::<u32>() > 0,
                "防具の重みの合計は 0 より大きい必要があります",
            )?;
        }
        check_u32("route.ammo_min_magazines", self.ammo_min_magazines, 1, 10)?;
        check_u32("route.ammo_max_magazines", self.ammo_max_magazines, 1, 10)?;
        check_cond(
            "route.ammo_max_magazines",
            self.ammo_max_magazines >= self.ammo_min_magazines,
            "弾薬の上限は下限以上である必要があります",
        )?;
        Ok(())
    }
}

/*
{
  "責務": { "StormPhase": "ストームの1段階分の数値を持つ" },
  "フィールド": {
    "wait_s": "待機時間 s（次の円を表示して待つ）",
    "shrink_s": "縮小時間 s",
    "radius_after_m": "縮小後の半径 m",
    "dps": "円の外で受けるダメージ（HP/s）",
    "center_shift_max_m": "直前の円の中心からの移動量の上限 m"
  },
  "補足": ["出典は設計書7節"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct StormPhase {
    /// 待機時間 s（出典: 7節）
    pub wait_s: f32,
    /// 縮小時間 s（出典: 7節）
    pub shrink_s: f32,
    /// 縮小後の半径 m（出典: 7節）
    pub radius_after_m: f32,
    /// 円の外で受けるダメージ HP/s（出典: 7節）
    pub dps: f32,
    /// 直前の円の中心からの移動量の上限 m（出典: 7節）
    pub center_shift_max_m: f32,
}

/*
{
  "責務": { "StormConfig": "ストームの開始半径と6段階、海のダメージを持つ" },
  "フィールド": {
    "start_radius_m": "開始時の半径 m（出典: 7節）",
    "phases": "6段階の数値（出典: 7節）",
    "sea_min_dps": "海（島の外）で受ける最低ダメージ HP/s（出典: 7節）"
  },
  "補足": ["中心の開始位置は島の中心（0,0）で、設定値にはしない"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct StormConfig {
    /// 開始時の半径 m（出典: 7節）
    pub start_radius_m: f32,
    /// 6段階の数値（出典: 7節）
    pub phases: [StormPhase; 6],
    /// 海で受ける最低ダメージ HP/s（出典: 7節）
    pub sea_min_dps: f32,
}

impl Default for StormConfig {
    /*
    {
      "責務": { "default": "設計書7節のストーム段階を返す" },
      "戻り値": { "config": "既定のストーム設定" }
    }
    */
    /// 設計書のストーム設定を返す。
    fn default() -> Self {
        let phase = |wait_s, shrink_s, radius_after_m, dps, center_shift_max_m| StormPhase {
            wait_s,
            shrink_s,
            radius_after_m,
            dps,
            center_shift_max_m,
        };
        Self {
            start_radius_m: 400.0,
            phases: [
                phase(90.0, 60.0, 300.0, 1.0, 80.0),
                phase(75.0, 60.0, 200.0, 2.0, 70.0),
                phase(60.0, 50.0, 120.0, 4.0, 50.0),
                phase(45.0, 40.0, 60.0, 6.0, 30.0),
                phase(35.0, 30.0, 25.0, 9.0, 15.0),
                phase(25.0, 25.0, 5.0, 12.0, 5.0),
            ],
            sea_min_dps: 2.0,
        }
    }
}

impl StormConfig {
    /*
    {
      "責務": { "validate": "ストームの段階が縮小する順になっているか検査する" },
      "処理": ["各段階の時間・半径・ダメージを範囲で見る", "半径が前の段階より小さいことを見る", "次の円が前の円の内側に収まることを見る（移動量 + 次の半径 <= 前の半径）", "ダメージが段階ごとに下がらないことを見る"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "段階の順序や範囲が崩れているとき" }
    }
    */
    /// ストーム設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_f32("storm.start_radius_m", self.start_radius_m, 1.0, 1000.0)?;
        check_f32("storm.sea_min_dps", self.sea_min_dps, 0.0, 100.0)?;
        let mut prev_radius = self.start_radius_m;
        let mut prev_dps = 0.0_f32;
        for phase in &self.phases {
            check_f32("storm.wait_s", phase.wait_s, 0.0, 600.0)?;
            check_f32("storm.shrink_s", phase.shrink_s, 1.0, 600.0)?;
            check_f32("storm.radius_after_m", phase.radius_after_m, 0.0, prev_radius)?;
            check_f32("storm.dps", phase.dps, 0.0, 100.0)?;
            check_cond(
                "storm.radius_after_m",
                phase.radius_after_m < prev_radius,
                "縮小後の半径は前の半径より小さい必要があります",
            )?;
            check_f32(
                "storm.center_shift_max_m",
                phase.center_shift_max_m,
                0.0,
                prev_radius - phase.radius_after_m,
            )?;
            check_cond(
                "storm.dps",
                phase.dps >= prev_dps,
                "ダメージは段階が進むと下がらない必要があります",
            )?;
            prev_radius = phase.radius_after_m;
            prev_dps = phase.dps;
        }
        Ok(())
    }
}

/*
{
  "責務": { "Personality": "ボットの性格3種を表す" },
  "フィールド": {
    "Aggressive": "攻撃的（大型建物や中心へ降りる）",
    "Balanced": "バランス（中建物へ降りる）",
    "Cautious": "慎重（小建物・外縁へ降り、遠距離から撃つ）"
  },
  "補足": ["出典は設計書8節の性格表"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Personality {
    /// 攻撃的（大型建物や中心へ降りる）
    Aggressive,
    /// バランス（中建物へ降りる）
    Balanced,
    /// 慎重（小建物・外縁へ降り、遠距離から撃つ）
    Cautious,
}

/*
{
  "責務": { "PersonalityConfig": "性格1種ぶんのボットの数値を持つ" },
  "フィールド": {
    "kind": "性格の種類",
    "share_percent": "全体に占める比率 %（出典: 8節）",
    "count": "体数（19体のうち）（出典: 8節の人数）",
    "accuracy": "命中精度（基準 0.40 に対する値、出典: 8節）",
    "aim_jitter_deg": "追加の狙いのブレ 度（出典: 8節）",
    "heal_start_hp": "回復を開始する HP（出典: 8節）"
  },
  "補足": ["命中精度は 0 から 1 の割合で持つ"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct PersonalityConfig {
    /// 性格の種類
    pub kind: Personality,
    /// 全体に占める比率 %（出典: 8節）
    pub share_percent: u32,
    /// 体数（出典: 8節）
    pub count: u32,
    /// 命中精度 0 から 1（出典: 8節）
    pub accuracy: f32,
    /// 追加の狙いのブレ 度（出典: 8節）
    pub aim_jitter_deg: f32,
    /// 回復を開始する HP（出典: 8節）
    pub heal_start_hp: f32,
}

/*
{
  "責務": { "Difficulty": "ボットの難易度（易・普通・難）を表す" },
  "フィールド": {
    "Easy": "易（命中×0.7・反応×1.4）",
    "Normal": "普通（係数 1.0）",
    "Hard": "難（命中×1.2・反応×0.8）"
  },
  "補足": ["出典は設計書8節の難易度"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difficulty {
    /// 易（命中×0.7・反応×1.4）
    Easy,
    /// 普通（係数 1.0）
    Normal,
    /// 難（命中×1.2・反応×0.8）
    Hard,
}

impl Difficulty {
    /*
    {
      "責務": { "accuracy_mult": "難易度に応じた命中精度の係数を返す" },
      "戻り値": { "mult": "易 0.7・普通 1.0・難 1.2" }
    }
    */
    /// 命中精度の係数を返す。
    pub fn accuracy_mult(self) -> f32 {
        match self {
            Difficulty::Easy => 0.7,
            Difficulty::Normal => 1.0,
            Difficulty::Hard => 1.2,
        }
    }

    /*
    {
      "責務": { "reaction_mult": "難易度に応じた反応時間の係数を返す" },
      "戻り値": { "mult": "易 1.4・普通 1.0・難 0.8（大きいほど遅い）" }
    }
    */
    /// 反応時間の係数を返す。
    pub fn reaction_mult(self) -> f32 {
        match self {
            Difficulty::Easy => 1.4,
            Difficulty::Normal => 1.0,
            Difficulty::Hard => 0.8,
        }
    }
}

/*
{
  "責務": { "BotConfig": "ボットの人数・難易度・視界・性格別の数値を持つ" },
  "フィールド": {
    "count": "ボットの人数（プレイヤーと合わせて20人、出典: 8節）",
    "difficulty": "難易度（標準は普通、出典: 8節）",
    "reaction_min_s": "反応時間の下限 s（出典: 8節）",
    "reaction_max_s": "反応時間の上限 s（出典: 8節）",
    "sight_m": "索敵距離 m（遮蔽物がない場合、出典: 8節）",
    "sniper_sight_m": "スナイパー所持時の索敵距離 m（出典: 8節）",
    "footstep_hear_m": "足音が聞こえる距離 m（出典: 8節）",
    "gunshot_hear_m": "銃声が聞こえる距離 m（出典: 8節）",
    "fov_deg": "視野角 度（出典: 8節）",
    "personalities": "性格別の数値（攻撃的・バランス・慎重の順）"
  },
  "補足": ["移動速度はプレイヤーと同じ値を使うため持たない"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct BotConfig {
    /// ボットの人数（出典: 8節）
    pub count: u32,
    /// 難易度（出典: 8節）
    pub difficulty: Difficulty,
    /// 反応時間の下限 s（出典: 8節）
    pub reaction_min_s: f32,
    /// 反応時間の上限 s（出典: 8節）
    pub reaction_max_s: f32,
    /// 索敵距離 m（出典: 8節）
    pub sight_m: f32,
    /// スナイパー所持時の索敵距離 m（出典: 8節）
    pub sniper_sight_m: f32,
    /// 足音が聞こえる距離 m（出典: 8節）
    pub footstep_hear_m: f32,
    /// 銃声が聞こえる距離 m（出典: 8節）
    pub gunshot_hear_m: f32,
    /// 視野角 度（出典: 8節）
    pub fov_deg: f32,
    /// 性格別の数値（攻撃的・バランス・慎重の順、出典: 8節）
    pub personalities: [PersonalityConfig; 3],
}

impl Default for BotConfig {
    /*
    {
      "責務": { "default": "設計書8節のボット設定を返す" },
      "戻り値": { "config": "既定のボット設定" }
    }
    */
    /// 設計書のボット設定を返す。
    fn default() -> Self {
        Self {
            count: 19,
            difficulty: Difficulty::Normal,
            reaction_min_s: 0.35,
            reaction_max_s: 0.7,
            sight_m: 70.0,
            sniper_sight_m: 110.0,
            footstep_hear_m: 40.0,
            gunshot_hear_m: 80.0,
            fov_deg: 110.0,
            personalities: [
                PersonalityConfig {
                    kind: Personality::Aggressive,
                    share_percent: 30,
                    count: 6,
                    accuracy: 0.35,
                    aim_jitter_deg: 2.2,
                    heal_start_hp: 35.0,
                },
                PersonalityConfig {
                    kind: Personality::Balanced,
                    share_percent: 40,
                    count: 8,
                    accuracy: 0.40,
                    aim_jitter_deg: 1.5,
                    heal_start_hp: 50.0,
                },
                PersonalityConfig {
                    kind: Personality::Cautious,
                    share_percent: 30,
                    count: 5,
                    accuracy: 0.50,
                    aim_jitter_deg: 1.0,
                    heal_start_hp: 70.0,
                },
            ],
        }
    }
}

impl BotConfig {
    /*
    {
      "責務": { "validate": "ボットの人数・反応時間・視界・性格の配分が正しいか検査する" },
      "処理": ["人数と各距離・角度を範囲で見る", "反応時間の下限が上限以下か見る", "性格の人数の合計が人数と一致するか見る", "性格の比率の合計が 100 か見る", "命中精度とブレを範囲で見る"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "数値が範囲外、または人数・比率が一致しないとき" }
    }
    */
    /// ボット設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_u32("bot.count", self.count, 1, 100)?;
        check_f32("bot.reaction_min_s", self.reaction_min_s, 0.0, 10.0)?;
        check_f32("bot.reaction_max_s", self.reaction_max_s, self.reaction_min_s, 10.0)?;
        check_f32("bot.sight_m", self.sight_m, 1.0, 500.0)?;
        check_f32("bot.sniper_sight_m", self.sniper_sight_m, self.sight_m, 500.0)?;
        check_f32("bot.footstep_hear_m", self.footstep_hear_m, 0.0, 500.0)?;
        check_f32("bot.gunshot_hear_m", self.gunshot_hear_m, 0.0, 500.0)?;
        check_f32("bot.fov_deg", self.fov_deg, 1.0, 360.0)?;

        let count_sum: u32 = self.personalities.iter().map(|p| p.count).sum();
        check_cond(
            "bot.personalities.count",
            count_sum == self.count,
            "性格ごとの人数の合計はボットの人数と一致する必要があります",
        )?;
        let share_sum: u32 = self.personalities.iter().map(|p| p.share_percent).sum();
        check_cond(
            "bot.personalities.share_percent",
            share_sum == 100,
            "性格の比率の合計は 100 である必要があります",
        )?;
        for p in &self.personalities {
            check_f32("bot.personalities.accuracy", p.accuracy, 0.0, 1.0)?;
            check_f32("bot.personalities.aim_jitter_deg", p.aim_jitter_deg, 0.0, 10.0)?;
            check_f32("bot.personalities.heal_start_hp", p.heal_start_hp, 0.0, 1000.0)?;
        }
        Ok(())
    }
}

/*
{
  "責務": { "MapConfig": "島の大きさ・建物・木・岩・地形の上限を持つ" },
  "フィールド": {
    "side_m": "島の一辺の長さ m（出典: 2節）",
    "small_buildings": "小建物の棟数（出典: 2節）",
    "medium_buildings": "中建物の棟数（出典: 2節）",
    "large_buildings": "大建物の棟数（出典: 2節）",
    "trees": "木の本数（出典: 2節）",
    "rocks": "岩の個数（出典: 2節）",
    "max_height_m": "高低差の上限 m（出典: 2節）",
    "max_slope_deg": "歩ける傾斜の上限 度（出典: 2節）",
    "min_doors": "建物の入口の最低数（出典: 2節）",
    "floor_height_m": "建物の1階の高さ m（出典: 2節）"
  },
  "補足": ["生成処理（W2-3）が使う。島の中心の大型建物は large_buildings の1棟に含める"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct MapConfig {
    /// 島の一辺の長さ m（出典: 2節）
    pub side_m: f32,
    /// 小建物の棟数（出典: 2節）
    pub small_buildings: u32,
    /// 中建物の棟数（出典: 2節）
    pub medium_buildings: u32,
    /// 大建物の棟数（出典: 2節）
    pub large_buildings: u32,
    /// 木の本数（出典: 2節）
    pub trees: u32,
    /// 岩の個数（出典: 2節）
    pub rocks: u32,
    /// 高低差の上限 m（出典: 2節）
    pub max_height_m: f32,
    /// 歩ける傾斜の上限 度（出典: 2節）
    pub max_slope_deg: f32,
    /// 建物の入口の最低数（出典: 2節）
    pub min_doors: u32,
    /// 建物の1階の高さ m（出典: 2節）
    pub floor_height_m: f32,
}

impl Default for MapConfig {
    /*
    {
      "責務": { "default": "設計書2節のマップ値を返す" },
      "戻り値": { "config": "既定のマップ設定" }
    }
    */
    /// 設計書のマップ値を返す。
    fn default() -> Self {
        Self {
            side_m: 800.0,
            small_buildings: 12,
            medium_buildings: 8,
            large_buildings: 4,
            trees: 300,
            rocks: 80,
            max_height_m: 30.0,
            max_slope_deg: 35.0,
            min_doors: 1,
            floor_height_m: 3.2,
        }
    }
}

impl MapConfig {
    /*
    {
      "責務": { "validate": "マップの大きさと上限が範囲内か検査する" },
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "数値が範囲外のとき" }
    }
    */
    /// マップ設定を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        check_f32("map.side_m", self.side_m, 100.0, 2000.0)?;
        check_u32("map.small_buildings", self.small_buildings, 0, 100)?;
        check_u32("map.medium_buildings", self.medium_buildings, 0, 100)?;
        check_u32("map.large_buildings", self.large_buildings, 0, 100)?;
        check_u32("map.trees", self.trees, 0, 5000)?;
        check_u32("map.rocks", self.rocks, 0, 5000)?;
        check_f32("map.max_height_m", self.max_height_m, 0.0, 200.0)?;
        check_f32("map.max_slope_deg", self.max_slope_deg, 1.0, 60.0)?;
        check_u32("map.min_doors", self.min_doors, 1, 4)?;
        check_f32("map.floor_height_m", self.floor_height_m, 2.0, 6.0)?;
        Ok(())
    }
}

/*
{
  "責務": { "GameConfig": "バトロワ全体の数値（プレイヤー・武器・回復・防具・ルート・ストーム・ボット）をまとめて持つ" },
  "フィールド": {
    "player": "プレイヤーの数値（3節・1節）",
    "damage": "ダメージ係数（3節・5節）",
    "weapons": "武器4種（WEAPON_IDS の順、4節）",
    "falloff": "武器の距離減衰（4節）",
    "heal_items": "回復4種（HEAL_IDS の順、5節）",
    "heal_use_move_ratio": "回復使用中の移動速度の割合（5節の70%）",
    "armors": "防具2種（ARMOR_IDS の順、5節）",
    "route": "ルート（拾得物）の数と重み（6節）",
    "storm": "ストームの段階（7節）",
    "bot": "ボット（8節）",
    "map": "マップ（2節）"
  },
  "補足": ["validate で全体を検査してから使う", "Default は設計書の値と一致する"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct GameConfig {
    /// プレイヤーの数値（出典: 3節・1節）
    pub player: PlayerConfig,
    /// ダメージ係数（出典: 3節・5節）
    pub damage: DamageConfig,
    /// 武器4種（WEAPON_IDS の順、出典: 4節）
    pub weapons: [WeaponConfig; 4],
    /// 武器の距離減衰（出典: 4節）
    pub falloff: DistanceFalloff,
    /// 回復4種（HEAL_IDS の順、出典: 5節）
    pub heal_items: [HealItemConfig; 4],
    /// 回復使用中の移動速度の割合（出典: 5節の70%）
    pub heal_use_move_ratio: f32,
    /// 防具2種（ARMOR_IDS の順、出典: 5節）
    pub armors: [ArmorConfig; 2],
    /// ルート（拾得物）の数と重み（出典: 6節）
    pub route: RouteConfig,
    /// ストームの段階（出典: 7節）
    pub storm: StormConfig,
    /// ボット（出典: 8節）
    pub bot: BotConfig,
    /// マップ（出典: 2節）
    pub map: MapConfig,
}

impl Default for GameConfig {
    /*
    {
      "責務": { "default": "設計書の数値を全て持つ設定を返す" },
      "処理": ["各節の既定値を組み立てる", "武器・回復・防具は固定IDの順に並べる"],
      "戻り値": { "config": "設計書と一致する既定の設定" }
    }
    */
    /// 設計書の数値を全て持つ既定の設定を返す。
    fn default() -> Self {
        let weapon = |i: usize, damage, pellets, interval, mode, magazine, reserve, range, hip, ads, reload, per_shell, hs| WeaponConfig {
            id: WEAPON_IDS[i],
            ammo_id: AMMO_IDS[i],
            damage_per_pellet: damage,
            pellets,
            fire_interval_s: interval,
            fire_mode: mode,
            magazine,
            reserve_ammo_hint: reserve,
            range_m: range,
            spread_hip_deg: hip,
            spread_ads_deg: ads,
            reload_s: reload,
            reload_per_shell: per_shell,
            headshot_mult: hs,
        };
        let heal = |i: usize, hp, armor, use_s, limit, below, bonus, bonus_s| HealItemConfig {
            id: HEAL_IDS[i],
            hp_restore: hp,
            armor_restore: armor,
            use_time_s: use_s,
            carry_limit: limit,
            usable_below_hp: below,
            move_bonus_ratio: bonus,
            move_bonus_s: bonus_s,
        };
        Self {
            player: PlayerConfig::default(),
            damage: DamageConfig::default(),
            weapons: [
                // 4節: ピストル
                weapon(0, 22.0, 1, 0.30, FireMode::Single, 12, 36, 60.0, 1.5, 0.6, 1.4, false, 2.0),
                // 4節: アサルトライフル
                weapon(1, 18.0, 1, 0.10, FireMode::Auto, 30, 90, 120.0, 2.5, 1.0, 2.2, false, 2.0),
                // 4節: ショットガン（10×8粒、粒ごとの拡散）
                weapon(2, 10.0, 8, 0.90, FireMode::Single, 6, 18, 25.0, 6.0, 4.0, 0.6, true, 1.5),
                // 4節: スナイパー
                weapon(3, 85.0, 1, 1.50, FireMode::Single, 5, 15, 300.0, 0.3, 0.0, 2.8, false, 2.5),
            ],
            falloff: DistanceFalloff::default(),
            heal_items: [
                // 5節: 包帯（HPが75以下で使用可）
                heal(0, 15.0, 0.0, 3.0, 5, Some(75.0), 0.0, 0.0),
                // 5節: 救急キット（HPが75以下で使用可）
                heal(1, 60.0, 0.0, 6.0, 2, Some(75.0), 0.0, 0.0),
                // 5節: シールドドリンク（防具上限100まで）
                heal(2, 0.0, 30.0, 4.0, 3, None, 0.0, 0.0),
                // 5節: 注射器（HP+30 と 30s間 移動+10%）
                heal(3, 30.0, 0.0, 2.5, 2, None, 0.10, 30.0),
            ],
            // 5節: 回復使用中は移動速度が70%
            heal_use_move_ratio: 0.7,
            armors: [
                // 5節: 軽量アーマー（耐久50）
                ArmorConfig {
                    id: ARMOR_IDS[0],
                    durability: 50.0,
                },
                // 5節: 重装アーマー（耐久100）
                ArmorConfig {
                    id: ARMOR_IDS[1],
                    durability: 100.0,
                },
            ],
            route: RouteConfig::default(),
            storm: StormConfig::default(),
            bot: BotConfig::default(),
            map: MapConfig::default(),
        }
    }
}

impl GameConfig {
    /*
    {
      "責務": { "validate": "設定全体を検査し、最初に見つかった問題を返す" },
      "処理": ["各節の validate を順に呼ぶ", "武器・回復・防具のIDが固定値と一致するか見る", "距離減衰・回復の移動割合を範囲で見る"],
      "戻り値": { "result": "問題がなければ Ok" },
      "エラー": { "ConfigError": "どれかの項目が範囲外、または矛盾しているとき" }
    }
    */
    /// 設定全体を検査する。
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.player.validate()?;
        self.damage.validate()?;
        self.falloff.validate()?;
        check_f32("heal_use_move_ratio", self.heal_use_move_ratio, 0.0, 1.0)?;
        for (i, w) in self.weapons.iter().enumerate() {
            check_cond("weapons.id", w.id == WEAPON_IDS[i], "武器IDは固定の値と一致する必要があります")?;
            check_cond(
                "weapons.ammo_id",
                w.ammo_id == AMMO_IDS[i],
                "弾薬IDは固定の値と一致する必要があります",
            )?;
            w.validate()?;
        }
        for (i, h) in self.heal_items.iter().enumerate() {
            check_cond("heal.id", h.id == HEAL_IDS[i], "回復IDは固定の値と一致する必要があります")?;
            h.validate()?;
        }
        for (i, a) in self.armors.iter().enumerate() {
            check_cond("armors.id", a.id == ARMOR_IDS[i], "防具IDは固定の値と一致する必要があります")?;
            a.validate()?;
        }
        self.route.validate()?;
        self.storm.validate()?;
        self.bot.validate()?;
        self.map.validate()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /*
    {
      "責務": { "default_config_is_valid": "既定の設定が検査を通ることを確かめる" },
      "処理": ["GameConfig::default() を検査する", "Ok であることを確かめる"]
    }
    */
    #[test]
    fn default_config_is_valid() {
        // 設計書の既定値は全て範囲内であるべき
        assert!(GameConfig::default().validate().is_ok());
    }

    #[test]
    fn config_rejects_zero_max_hp() {
        // HP が 0 では試合が成立しないため Err になるべき
        let mut cfg = GameConfig::default();
        cfg.player.max_hp = 0.0;
        let err = cfg.validate().unwrap_err();
        assert_eq!(err.field, "player.max_hp");
    }

    #[test]
    fn config_rejects_nan_speed() {
        // NaN の速度は範囲外として Err になるべき
        let mut cfg = GameConfig::default();
        cfg.player.walk_speed_mps = f32::NAN;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn config_rejects_zero_magazine() {
        // 弾倉が 0 の武器は範囲外として Err になるべき
        let mut cfg = GameConfig::default();
        cfg.weapons[0].magazine = 0;
        let err = cfg.validate().unwrap_err();
        assert_eq!(err.field, "weapons.magazine");
    }

    #[test]
    fn config_rejects_storm_circle_outside_previous() {
        // 次の円が前の円からはみ出す場合は Err になるべき
        let mut cfg = GameConfig::default();
        cfg.storm.phases[0].radius_after_m = 390.0;
        cfg.storm.phases[0].center_shift_max_m = 80.0;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn config_rejects_bot_count_mismatch() {
        // 性格ごとの人数の合計が人数と違う場合は Err になるべき
        let mut cfg = GameConfig::default();
        cfg.bot.count = 20;
        let err = cfg.validate().unwrap_err();
        assert_eq!(err.field, "bot.personalities.count");
    }
}
