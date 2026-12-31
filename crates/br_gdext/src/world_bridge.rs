//! world_bridge: Godot から 1 試合（オフライン）を動かす BrWorld の橋渡し（W3-3）。
//!
//! 役割: GDScript の入力辞書を br_core の `PlayerInput` に変換し、`World` を 1 tick 進める。
//! 状態の取り出し（自分・他者・イベント・拾得物）は World の読み出し口から実値を辞書や配列にまとめて返す。
//! 補足: 変換は Godot に依存しない純粋な関数として分け、`cargo test` で検査できるようにする。

use godot::prelude::*;

use br_core::loot::PICKUP_RANGE_M;
use br_core::map::ISLAND_HALF;
use br_core::protocol::quantize_yaw8;
use br_core::weapons;
use br_core::world::{PlayerInput, SelfView, StormInfo, World, WorldEvent};

use crate::map_bridge::map_kind_from_code;

/// 自分（人間）のプレイヤー ID。入力辞書はこの ID に適用する。
const SELF_ID: u32 = 0;
/// 試合の参加者数（自分 1 人とボット 19 体）。
const PLAYER_COUNT: u32 = 20;

/*
{
  "責務": { "flip_yaw_rad": "画面の向き（Godot の rotation.y）と br_core の向きを相互に変換する" },
  "処理": ["180 度回して -PI 以上 PI 未満に折り返す。2回かけると元に戻るので両方向に使う"],
  "引数": { "yaw": "どちらかの系の向き（ラジアン）" },
  "戻り値": { "yaw": "もう一方の系の向き（ラジアン）" },
  "補足": ["画面の前方は (x,z)=(-sin, -cos)、br_core の移動・射撃の前方は (sin, cos) で、同じ値を渡すと逆向きになるため"]
}
*/
pub fn flip_yaw_rad(yaw: f32) -> f32 {
    yaw.rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/*
{
  "責務": { "flip_yaw_deg": "flip_yaw_rad の度の版（オンラインの入力と状態に使う）" },
  "引数": { "yaw": "どちらかの系の向き（度）" },
  "戻り値": { "yaw": "もう一方の系の向き（度、-180 以上 180 未満）" }
}
*/
pub fn flip_yaw_deg(yaw: f32) -> f32 {
    yaw.rem_euclid(360.0) - 180.0
}

/*
{
  "責務": { "RawInput": "GDScript の入力辞書の値を Godot に依らない形で持つ" },
  "フィールド": {
    "move": "移動方向（x, y）。y は前後の軸として world の z に渡す",
    "yaw_deg": "向き（度）", "pitch_deg": "上下（度）",
    "dash": "ダッシュ", "jump": "ジャンプ", "crouch": "しゃがみ", "fire": "射撃", "heal": "回復",
    "interact": "拾得（E）。近くの拾得物を拾う要求として step で扱う",
    "ads": "ADS（右クリック）。PlayerInput に欄が無いため変換では無視する",
    "reload": "リロード（R）。PlayerInput に欄が無いため変換では無視する",
    "weapon_slot": "武器の番号（1〜9、無ければ 0）。PlayerInput に欄が無いため変換では無視する",
    "wheel": "ホイール（上 +1、下 -1、無ければ 0）。PlayerInput に欄が無いため変換では無視する"
  },
  "補足": ["入力辞書に無いキーは false・0 として扱う（player_input.gd の make_input と同じ既定）"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RawInput {
    /// 移動方向（x, y）。
    pub move_dir: [f32; 2],
    /// 向き（度）。
    pub yaw_deg: f32,
    /// 上下（度）。
    pub pitch_deg: f32,
    /// ダッシュ。
    pub dash: bool,
    /// ジャンプ。
    pub jump: bool,
    /// しゃがみ。
    pub crouch: bool,
    /// 射撃。
    pub fire: bool,
    /// 回復。
    pub heal: bool,
    /// 拾得（E）。
    pub interact: bool,
    /// ADS（右クリック）。PlayerInput に欄が無いため変換では使わない。
    pub ads: bool,
    /// リロード（R）。PlayerInput に欄が無いため変換では使わない。
    pub reload: bool,
    /// 武器の番号（1〜9、無ければ 0）。PlayerInput に欄が無いため変換では使わない。
    pub weapon_slot: i64,
    /// ホイール（上 +1、下 -1、無ければ 0）。PlayerInput に欄が無いため変換では使わない。
    pub wheel: i64,
}

/*
{
  "責務": { "raw_to_player_input": "入力の生の値を br_core の PlayerInput に変換する" },
  "処理": [
    "画面基準の移動（x=右、y=前）を、画面の向き yaw でワールドの x・z に回して move_dir に入れる（前=(-sin, -cos)、右=(cos, -sin)）",
    "向きは flip_yaw_rad で br_core の向きに直し、上下は度からラジアンに直す",
    "dash を sprint、heal を use_heal に対応させる",
    "PlayerInput に無い入力（ads・reload・weapon_slot・wheel）は無視する。World にも入力の欄が無いため、後続で br_core に欄を足して接続する",
    "拾得（interact）は World の拾得物を見る段階が必要なため、ここでは pickup を None のままにする"
  ],
  "引数": { "id": "プレイヤーID", "raw": "入力の生の値" },
  "戻り値": { "input": "World::step に渡す入力（pickup は None）" },
  "補足": ["拾得の対象は nearest_loot_in_range で決め、step で pickup に入れる。ads・reload・weapon_slot・wheel は未接続。PlayerInput に欄が無いため後続で接続する（World にも欄が無い）"]
}
*/
pub fn raw_to_player_input(id: u32, raw: RawInput) -> PlayerInput {
    let screen_yaw = raw.yaw_deg.to_radians();
    let (sin_y, cos_y) = screen_yaw.sin_cos();
    let [side, fwd] = raw.move_dir;
    PlayerInput {
        id,
        move_dir: [side * cos_y - fwd * sin_y, -side * sin_y - fwd * cos_y],
        sprint: raw.dash,
        jump: raw.jump,
        crouch: raw.crouch,
        open_chute: false,
        aim_yaw: flip_yaw_rad(screen_yaw),
        aim_pitch: raw.pitch_deg.to_radians(),
        fire: raw.fire,
        use_heal: raw.heal,
        pickup: None,
    }
}

/*
{
  "責務": { "nearest_loot_in_range": "指定したプレイヤーの足元から拾得範囲内で最も近い拾得物の ID を返す" },
  "処理": [
    "自分の位置を self_view で求め、無ければ None",
    "残っている拾得物のうち PICKUP_RANGE_M 以内で最も近いものを選ぶ",
    "拾えるかの最終判定は World::step の中で行う"
  ],
  "引数": { "world": "試合の状態", "viewer": "拾うプレイヤーの ID" },
  "戻り値": { "id": "拾得物の ID。範囲内に無ければ None" },
  "副作用": { "なし": "状態は変えない" }
}
*/
fn nearest_loot_in_range(world: &World, viewer: u32) -> Option<u32> {
    let me = world.self_view(viewer)?;
    let mut best: Option<(u32, f32)> = None;
    for item in world.loot_view() {
        let dx = item.position[0] - me.pos[0];
        let dy = item.position[1] - me.pos[1];
        let dz = item.position[2] - me.pos[2];
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d <= PICKUP_RANGE_M && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((item.id, d));
        }
    }
    best.map(|(id, _)| id)
}

/*
{
  "責務": { "BrWorld": "プロセス内の 1 試合（オフライン）を Godot へ公開する" },
  "フィールド": { "world": "試合の状態。開始前は None" },
  "補足": ["RefCounted。GDScript からは ClassDB.instantiate(\"BrWorld\") で作る"]
}
*/
#[derive(GodotClass)]
#[class(base=RefCounted, init)]
pub struct BrWorld {
    /// 試合の状態。start_offline の前は None。
    world: Option<World>,
}

#[godot_api]
impl BrWorld {
    /*
    {
      "責務": { "start_offline": "シードと地形の種類から自分 1 人とボット 19 体の試合を作り、降下から始める" },
      "処理": ["種類の番号を map_kind_from_code で MapKind に直す", "World::new_with_kind で試合を作る"],
      "引数": {
        "seed": "試合のシード",
        "kind": "地形の種類の番号（0 は島、1 は環状道路）"
      },
      "戻り値": [],
      "副作用": { "状態": "既存の試合を捨てて新しい試合にする。未知の番号なら試合を作らない" },
      "エラー": "未知の番号と参加者の不正は Godot のエラーとして記録し、試合を作らない（参加者の不正は World が返す Err）"
    }
    */
    /// オフラインの試合を始める。
    #[func]
    fn start_offline(&mut self, seed: i64, kind: i64) {
        let Some(map_kind) = map_kind_from_code(kind) else {
            self.world = None;
            godot_error!("未知の地形の種類です: {kind}");
            return;
        };
        let ids: Vec<u32> = (SELF_ID..SELF_ID + PLAYER_COUNT).collect();
        match World::new_with_kind(seed as u64, map_kind, &ids) {
            Ok(world) => self.world = Some(world),
            Err(err) => {
                self.world = None;
                godot_error!("試合の開始に失敗しました: {err:?}");
            }
        }
    }

    /*
    {
      "責務": { "step": "入力辞書を 1 tick 分の入力に直し、試合を 1 tick 進める" },
      "処理": [
        "入力辞書を RawInput にし、PlayerInput に変換する",
        "拾得（interact）が押されていれば、範囲内で最も近い拾得物を pickup にする",
        "World::step で 1 tick 進める"
      ],
      "引数": { "input": "入力辞書（player_input.gd の make_input の形）" },
      "戻り値": [],
      "副作用": { "状態": "試合が 1 tick 進む。試合が無ければ何もしない" },
      "補足": ["自分以外はボットが動く。weapon_slot・wheel・ads・reload は World に入力が無いため使わない（後続で接続）"]
    }
    */
    /// 入力辞書で試合を 1 tick 進める。
    #[func]
    fn step(&mut self, input: VarDictionary) {
        let Some(world) = self.world.as_mut() else {
            return;
        };
        let raw = read_raw_input(&input);
        let mut cmd = raw_to_player_input(SELF_ID, raw);
        if raw.interact {
            cmd.pickup = nearest_loot_in_range(world, SELF_ID);
        }
        world.step(&[cmd]);
    }

    /*
    {
      "責務": { "get_self_state": "自分の状態を HUD・ミニマップの形の辞書で返す" },
      "戻り値": { "state": "キーは hp・max_hp・armor・max_armor・ammo_mag・ammo_reserve・weapon_name・alive・alive_count・storm_stage・storm_next_sec・pos_x・pos_z・pos_y・yaw・pitch・storm_center_x・storm_center_z・storm_radius・next_center_x・next_center_z・next_radius・island_radius" },
      "補足": ["試合が無い時は既定値（0・空文字）を返す。島の半径は定数"]
    }
    */
    /// 自分の状態を辞書で返す。
    #[func]
    fn get_self_state(&self) -> VarDictionary {
        let me = self.world.as_ref().and_then(|w| w.self_view(SELF_ID));
        let storm = self.world.as_ref().map(|w| w.storm_view());
        let alive = self.world.as_ref().map_or(0, |w| w.alive_count());
        self_dict(me, storm, alive)
    }

    /*
    {
      "責務": { "get_self_rank": "自分の確定した順位を返す（Rust の placement と同じ値）" },
      "戻り値": { "rank": "自分の順位（1 が優勝）。未確定、または試合が無い時は -1" },
      "補足": ["脱落時に確定した順位と、優勝者の 1 位を返す。GDScript では推定しない"]
    }
    */
    /// 自分の確定した順位を返す（未確定なら -1）。
    #[func]
    fn get_self_rank(&self) -> i64 {
        self.world
            .as_ref()
            .and_then(|w| w.rank_of(SELF_ID))
            .map_or(-1, i64::from)
    }

    /*
    {
      "責務": { "get_others": "見えている他の参加者の状態を辞書の配列で返す" },
      "戻り値": { "others": "他者の辞書の配列。キーは id・position（Vector3）・hp。見えていない者は含まない" },
      "補足": ["視線は World の判定（壁・木・岩で遮られない距離内）に従う"]
    }
    */
    /// 見えている他の参加者の状態を返す。
    #[func]
    fn get_others(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        if let Some(w) = self.world.as_ref() {
            for o in w.others_view(SELF_ID) {
                let mut dict = VarDictionary::new();
                dict.set("id", i64::from(o.id));
                dict.set("position", Vector3::new(o.pos[0], o.pos[1], o.pos[2]));
                dict.set("hp", f64::from(o.hp));
                out.push(&dict);
            }
        }
        out
    }

    /*
    {
      "責務": { "take_events": "前回の呼び出し以降に起きたイベントを辞書の配列で取り出す" },
      "戻り値": { "events": "イベントの辞書の配列。type は hit・eliminated・picked のどれか" },
      "副作用": { "状態": "取り出したイベントは World から消える" },
      "補足": ["hit は shooter・target・damage、eliminated は victim・killer（無ければ -1）、picked は player・item_id・pickup_id を持つ"]
    }
    */
    /// 前回以降のイベントを取り出す。
    #[func]
    fn take_events(&mut self) -> Array<VarDictionary> {
        let mut out = Array::new();
        if let Some(w) = self.world.as_mut() {
            for e in w.take_events() {
                out.push(&event_dict(e));
            }
        }
        out
    }

    /*
    {
      "責務": { "tick": "試合の現在の tick 数を返す" },
      "戻り値": { "tick": "開始からの tick 数（試合が無ければ 0）" }
    }
    */
    /// 試合の現在の tick 数を返す。
    #[func]
    fn tick(&self) -> i64 {
        self.world.as_ref().map_or(0, |w| w.tick() as i64)
    }

    /*
    {
      "責務": { "loot_spots": "残っている拾得物を id・item_id・position の辞書の配列で返す" },
      "戻り値": { "loot_spots": "拾得物の辞書の配列（試合が無ければ空）" },
      "補足": ["拾われた物は含まない。試合開始時の一覧は BrMap.loot_spots"]
    }
    */
    /// 残っている拾得物の一覧を返す。
    #[func]
    fn loot_spots(&self) -> Array<VarDictionary> {
        let mut out = Array::new();
        if let Some(w) = self.world.as_ref() {
            for item in w.loot_view() {
                let mut dict = VarDictionary::new();
                dict.set("id", i64::from(item.id));
                dict.set("item_id", item.item_id);
                dict.set(
                    "position",
                    Vector3::new(item.position[0], item.position[1], item.position[2]),
                );
                out.push(&dict);
            }
        }
        out
    }
}

/*
{
  "責務": { "self_dict": "自分の状態とストームを HUD・ミニマップの辞書にまとめる" },
  "処理": [
    "自分が無ければ既定値を使い、ストームが無ければ既定値を使う",
    "武器名は固定のアイテムID（weapons の item_id）にする",
    "島の半径は ISLAND_HALF とする"
  ],
  "引数": { "me": "自分の状態（無ければ None）", "storm": "ストームの状態（無ければ None）", "alive": "生存者数" },
  "戻り値": { "state": "HUD・ミニマップが読むキーの辞書" }
}
*/
fn self_dict(me: Option<SelfView>, storm: Option<StormInfo>, alive: usize) -> VarDictionary {
    let me_yaw = me.as_ref().map_or(0.0, |v| flip_yaw_rad(v.yaw));
    let m = me.unwrap_or_default();
    let s = storm.unwrap_or_default();
    let mut dict = VarDictionary::new();
    dict.set("hp", f64::from(m.hp));
    dict.set("max_hp", f64::from(m.max_hp));
    dict.set("armor", f64::from(m.armor));
    dict.set("max_armor", f64::from(m.max_armor));
    dict.set("ammo_mag", i64::from(m.ammo_mag));
    dict.set("ammo_reserve", i64::from(m.ammo_reserve));
    dict.set(
        "weapon_name",
        m.weapon.map_or("", |w| weapons::spec(w).item_id),
    );
    dict.set("alive", m.alive);
    dict.set("alive_count", alive as i64);
    dict.set("storm_stage", i64::from(s.stage));
    dict.set("storm_next_sec", f64::from(s.next_shrink_s));
    dict.set("pos_x", f64::from(m.pos[0]));
    dict.set("pos_y", f64::from(m.pos[1]));
    dict.set("pos_z", f64::from(m.pos[2]));
    // yaw は画面の向き（player_input.gd と同じ系）に戻す。自分が無い時は 0
    dict.set("yaw", f64::from(me_yaw));
    dict.set("pitch", f64::from(m.pitch));
    dict.set("storm_center_x", f64::from(s.center[0]));
    dict.set("storm_center_z", f64::from(s.center[1]));
    dict.set("storm_radius", f64::from(s.radius));
    dict.set("next_center_x", f64::from(s.next_center[0]));
    dict.set("next_center_z", f64::from(s.next_center[1]));
    dict.set("next_radius", f64::from(s.next_radius));
    dict.set("island_radius", f64::from(ISLAND_HALF));
    dict
}

/*
{
  "責務": { "event_dict": "WorldEvent を GDScript のイベント辞書に変える" },
  "処理": ["種類ごとに type を付け、値を Godot の型にする", "被弾の dir はラジアンから online と同じ 8bit の yaw に量子化する", "撃破者が無い（ストームなど）場合の killer は -1"],
  "引数": { "event": "イベント" },
  "戻り値": { "dict": "イベントの辞書" }
}
*/
/// WorldEvent を GDScript のイベント辞書に変える。
fn event_dict(event: WorldEvent) -> VarDictionary {
    let mut dict = VarDictionary::new();
    match event {
        WorldEvent::Hit {
            shooter,
            target,
            damage,
            dir,
            ..
        } => {
            dict.set("type", "hit");
            dict.set("shooter", i64::from(shooter));
            dict.set("target", i64::from(target));
            dict.set("damage", f64::from(damage));
            // 射手から被弾者へ向かう向き（8bit の yaw）。0=+z、64=+x、128=-z、192=-x
            let code = quantize_yaw8(dir.to_degrees());
            dict.set("dir", i64::from(code));
        }
        WorldEvent::Eliminated { victim, killer, .. } => {
            dict.set("type", "eliminated");
            dict.set("victim", i64::from(victim));
            dict.set("killer", killer.map_or(-1, i64::from));
        }
        WorldEvent::Picked {
            player,
            item_id,
            pickup_id,
            ..
        } => {
            dict.set("type", "picked");
            dict.set("player", i64::from(player));
            dict.set("item_id", item_id);
            dict.set("pickup_id", i64::from(pickup_id));
        }
    }
    dict
}

/*
{
  "責務": { "read_raw_input": "入力辞書から RawInput を作る（欠けたキーは既定値）" },
  "処理": [
    "move を Vector2 として読み、無ければ零ベクトル",
    "yaw・pitch を数値として読み、無ければ 0",
    "weapon_slot・wheel を整数として読み、無ければ 0",
    "bool のキーは無ければ false"
  ],
  "引数": { "input": "入力辞書" },
  "戻り値": { "raw": "Godot に依らない入力の値" }
}
*/
fn read_raw_input(input: &VarDictionary) -> RawInput {
    let move_dir = input
        .get("move")
        .and_then(|v| v.try_to::<Vector2>().ok())
        .map_or([0.0, 0.0], |v| [v.x, v.y]);
    let number = |key: &str| {
        input
            .get(key)
            .and_then(|v| v.try_to::<f64>().ok())
            .unwrap_or(0.0) as f32
    };
    let flag = |key: &str| {
        input
            .get(key)
            .and_then(|v| v.try_to::<bool>().ok())
            .unwrap_or(false)
    };
    let int = |key: &str| {
        input
            .get(key)
            .and_then(|v| v.try_to::<i64>().ok())
            .unwrap_or(0)
    };
    RawInput {
        move_dir,
        yaw_deg: number("yaw"),
        pitch_deg: number("pitch"),
        dash: flag("dash"),
        jump: flag("jump"),
        crouch: flag("crouch"),
        fire: flag("fire"),
        heal: flag("heal"),
        interact: flag("interact"),
        ads: flag("ads"),
        reload: flag("reload"),
        weapon_slot: int("weapon_slot"),
        wheel: int("wheel"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /*
    {
      "責務": { "raw_to_player_input の検査": "入力の値が PlayerInput に正しく写ることを確かめる" },
      "処理": ["移動・向き・上下・ボタンの対応を1件ずつ確かめる"]
    }
    */
    /// 移動・視点・ボタンが PlayerInput に写る。
    #[test]
    fn raw_input_maps_to_player_input() {
        let raw = RawInput {
            move_dir: [0.5, -1.0],
            yaw_deg: 90.0,
            pitch_deg: -45.0,
            dash: true,
            jump: true,
            crouch: false,
            fire: true,
            heal: true,
            interact: true,
            ads: false,
            reload: false,
            weapon_slot: 0,
            wheel: 0,
        };
        let cmd = raw_to_player_input(7, raw);
        assert_eq!(cmd.id, 7);
        // 画面の yaw 90 度は前方が -x、右が -z。右 0.5・後ろ 1.0 は (+1, -0.5)
        assert!((cmd.move_dir[0] - 1.0).abs() < 1e-6 && (cmd.move_dir[1] + 0.5).abs() < 1e-6);
        assert!((cmd.aim_yaw + std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((cmd.aim_pitch + std::f32::consts::FRAC_PI_4).abs() < 1e-6);
        assert!(cmd.sprint && cmd.jump && cmd.fire && cmd.use_heal);
        assert!(!cmd.crouch && !cmd.open_chute);
        assert_eq!(cmd.pickup, None);
    }

    /*
    {
      "責務": { "raw_to_player_input の無視する入力": "PlayerInput に欄が無い ads・reload・weapon_slot・wheel は変換結果を変えない" },
      "処理": ["同じ移動・射撃の入力に、無視する入力だけを足して変換し、結果が同じことを確かめる"]
    }
    */
    /// PlayerInput に欄が無い入力は変換結果に影響しない。
    #[test]
    fn unmapped_inputs_do_not_change_player_input() {
        let base = RawInput {
            fire: true,
            ..RawInput::default()
        };
        let with_unmapped = RawInput {
            ads: true,
            reload: true,
            weapon_slot: 3,
            wheel: -1,
            ..base
        };
        assert_eq!(
            raw_to_player_input(0, base),
            raw_to_player_input(0, with_unmapped)
        );
    }

    /*
    {
      "責務": { "raw_to_player_input の既定値": "何も押していない入力は全て既定値になる" },
      "処理": ["RawInput の既定値を変換して、移動・ボタンが無いことを確かめる"]
    }
    */
    /// 既定の入力は何もしない入力になる。
    #[test]
    fn default_raw_input_is_idle() {
        let cmd = raw_to_player_input(0, RawInput::default());
        assert_eq!(cmd.move_dir, [0.0, 0.0]);
        // 画面の yaw 0（前方 -z）は br_core の yaw -PI
        assert!((cmd.aim_yaw + std::f32::consts::PI).abs() < 1e-6);
        assert!(!cmd.sprint && !cmd.jump && !cmd.crouch && !cmd.fire && !cmd.use_heal);
    }
}
