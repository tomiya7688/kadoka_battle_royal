//! 移動の物理（W2-4）。歩き・ダッシュ・しゃがみ・ジャンプ・重力・自由落下・パラシュート・着地ダメージ。
//! 地形・衝突は `MoveWorld` トレイトで受け、map/collision への直接依存を避ける（統合ウェーブで接続する）。

/*
{
  "責務": { "WALK_SPEED 他": "game-design.md 第3節の移動定数" },
  "補足": ["単位は m・s", "AIR_SPEED・FALL_DAMAGE_PER_M は game-design.md に値が無いため本書で仮置きした値"]
}
*/
pub const WALK_SPEED: f32 = 5.0;
pub const DASH_SPEED: f32 = 8.0;
pub const CROUCH_SPEED: f32 = 2.5;
pub const JUMP_HEIGHT: f32 = 1.2;
pub const GRAVITY: f32 = 20.0;
pub const PARACHUTE_SPEED: f32 = 12.0;
pub const FREEFALL_SPEED: f32 = 40.0;
pub const PLAYER_RADIUS: f32 = 0.4;
pub const PLAYER_HEIGHT: f32 = 1.8;
/// 着地ダメージが発生する落下高さ（m）の閾値。これを超えた分だけダメージ。
pub const SAFE_FALL_HEIGHT: f32 = 4.0;
/// 閾値超過 1m あたりのダメージ（仮置き）。
pub const FALL_DAMAGE_PER_M: f32 = 10.0;
/// 降下中（自由落下・パラシュート）の水平速度（仮置き）。
pub const AIR_SPEED: f32 = 8.0;
/// 自動開傘する地上からの高さ（m）。
pub const AUTO_CHUTE_HEIGHT: f32 = 30.0;

/*
{
  "責務": { "Vec3": "x・y（高さ）・z を持つ位置/速度ベクトル" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/*
{
  "責務": { "MoveMode": "移動の状態（接地・空中・自由落下・パラシュート）" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveMode {
    Grounded,
    Airborne,
    FreeFall,
    Parachute,
}

/*
{
  "責務": { "MoveState": "プレイヤー1人の移動状態" },
  "フィールド": {
    "pos": "足元の位置", "vel_y": "鉛直速度（上が正）", "mode": "移動モード",
    "crouching": "しゃがみ中か", "peak_y": "接地を離れてからの最高到達高さ（着地ダメージ用）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveState {
    pub pos: Vec3,
    pub vel_y: f32,
    pub mode: MoveMode,
    pub crouching: bool,
    pub peak_y: f32,
}

impl MoveState {
    /*
    {
      "責務": { "new_grounded": "地面の上に立つ状態を作る" },
      "引数": { "pos": "足元の位置" },
      "戻り値": { "state": "接地状態の MoveState" }
    }
    */
    /// 接地状態を作る。
    pub fn new_grounded(pos: Vec3) -> Self {
        Self { pos, vel_y: 0.0, mode: MoveMode::Grounded, crouching: false, peak_y: pos.y }
    }

    /*
    {
      "責務": { "new_freefall": "上空から自由落下を始める状態を作る" },
      "引数": { "pos": "開始位置" },
      "戻り値": { "state": "自由落下状態の MoveState" }
    }
    */
    /// 自由落下状態を作る。
    pub fn new_freefall(pos: Vec3) -> Self {
        Self { pos, vel_y: 0.0, mode: MoveMode::FreeFall, crouching: false, peak_y: pos.y }
    }
}

/*
{
  "責務": { "MoveInput": "1 tick 分の移動入力" },
  "フィールド": {
    "move_x": "左右（右が +、-1〜1）", "move_z": "前後（前が +、-1〜1）", "yaw": "向き（rad）",
    "dash": "ダッシュ", "jump": "ジャンプ", "crouch": "しゃがみ", "open_chute": "パラシュート手動開傘"
  },
  "補足": ["前方向は (sin yaw, cos yaw)、右方向は (cos yaw, -sin yaw)（x,z 平面）", "NaN・範囲外は step 内で 0/クランプに丸める"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveInput {
    pub move_x: f32,
    pub move_z: f32,
    pub yaw: f32,
    pub dash: bool,
    pub jump: bool,
    pub crouch: bool,
    pub open_chute: bool,
}

/*
{
  "責務": { "MoveWorld": "移動が必要とする地形・衝突の問い合わせ（map/collision が後で実装する）" },
  "処理": ["ground_height: 水平位置の地面の高さ", "blocked: 円柱（足元 y・半径・高さ）が壁・障害物に重なるか"]
}
*/
pub trait MoveWorld {
    /// 水平位置 (x, z) の地面の高さ（m）。
    fn ground_height(&self, x: f32, z: f32) -> f32;
    /// 足元 (x, y, z)、半径 r、高さ h の円柱が障害物と重なるなら true。
    fn blocked(&self, x: f32, y: f32, z: f32, r: f32, h: f32) -> bool;
}

/*
{
  "責務": { "StepResult": "step の副次結果" },
  "フィールド": { "landing_damage": "この tick で着地して受けたダメージ（無ければ 0）", "landed": "この tick で着地したか" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StepResult {
    pub landing_damage: f32,
    pub landed: bool,
}

// 最大歩行段差（これ以下の上り段差は登る）
const STEP_UP: f32 = 0.6;

// 値を有限かつ範囲内に丸める
fn sane(v: f32, lim: f32) -> f32 {
    if v.is_finite() { v.clamp(-lim, lim) } else { 0.0 }
}

/*
{
  "責務": { "step": "状態を dt 秒進める決定的な移動関数" },
  "処理": [
    "入力を丸め、yaw から水平の希望速度を作る（接地は歩き/ダッシュ/しゃがみ、降下中は AIR_SPEED）",
    "ジャンプ・自動/手動開傘・重力・終端速度を適用する",
    "水平は X→Z の軸別に blocked を確かめ、塞がれた軸だけ止める（スライド）。上り段差 STEP_UP 以下は登る",
    "鉛直を進め、地面以下なら着地。パラシュート以外で落下高さが SAFE_FALL_HEIGHT を超えたらダメージ"
  ],
  "引数": { "s": "移動状態（更新される）", "input": "入力", "world": "地形・衝突", "dt": "秒" },
  "戻り値": { "result": "着地ダメージなど" },
  "副作用": { "s": "位置・速度・モードが更新される" },
  "補足": ["乱数・時刻を使わず、同じ入力と状態から必ず同じ結果", "空中ダッシュは丸めて無効"]
}
*/
/// 移動を1ステップ進める。
pub fn step<W: MoveWorld>(s: &mut MoveState, input: &MoveInput, world: &W, dt: f32) -> StepResult {
    let mut res = StepResult::default();
    let mx = sane(input.move_x, 1.0);
    let mz = sane(input.move_z, 1.0);
    let yaw = if input.yaw.is_finite() { input.yaw } else { 0.0 };
    // 斜めが速くならないよう長さを 1 に制限する
    let len = libm::sqrtf(mx * mx + mz * mz);
    let (mx, mz) = if len > 1.0 { (mx / len, mz / len) } else { (mx, mz) };
    let (sy, cy) = (libm::sinf(yaw), libm::cosf(yaw));
    let dir_x = mz * sy + mx * cy;
    let dir_z = mz * cy - mx * sy;

    let ground_y = world.ground_height(s.pos.x, s.pos.z);
    let airborne_down = matches!(s.mode, MoveMode::FreeFall | MoveMode::Parachute);

    // 開傘判定（自由落下のみ）
    if s.mode == MoveMode::FreeFall && (input.open_chute || s.pos.y - ground_y <= AUTO_CHUTE_HEIGHT) {
        s.mode = MoveMode::Parachute;
    }

    // 水平速度
    let speed = match s.mode {
        MoveMode::FreeFall | MoveMode::Parachute => AIR_SPEED,
        MoveMode::Grounded => {
            s.crouching = input.crouch;
            if input.crouch { CROUCH_SPEED } else if input.dash && mz > 0.0 { DASH_SPEED } else { WALK_SPEED }
        }
        MoveMode::Airborne => if s.crouching { CROUCH_SPEED } else { WALK_SPEED },
    };

    // ジャンプ（接地かつしゃがみでない）
    if s.mode == MoveMode::Grounded && input.jump && !input.crouch {
        s.vel_y = libm::sqrtf(2.0 * GRAVITY * JUMP_HEIGHT);
        s.mode = MoveMode::Airborne;
        s.peak_y = s.pos.y;
    }

    // 鉛直速度
    match s.mode {
        MoveMode::Parachute => s.vel_y = -PARACHUTE_SPEED,
        MoveMode::FreeFall => s.vel_y = (s.vel_y - GRAVITY * dt).max(-FREEFALL_SPEED),
        MoveMode::Airborne => s.vel_y -= GRAVITY * dt,
        MoveMode::Grounded => {}
    }
    let _ = airborne_down;

    // 水平移動：軸別に試してスライドする
    let step_x = dir_x * speed * dt;
    let step_z = dir_z * speed * dt;
    let (r, h) = (PLAYER_RADIUS, PLAYER_HEIGHT);
    let try_axis = |s: &MoveState, nx: f32, nz: f32| -> Option<f32> {
        let g = world.ground_height(nx, nz);
        if s.mode == MoveMode::Grounded {
            // 接地中は段差以下の上りのみ許可し、足元を地面へ合わせる
            if g - s.pos.y > STEP_UP || world.blocked(nx, g, nz, r, h) { None } else { Some(g) }
        } else if world.blocked(nx, s.pos.y, nz, r, h) || g - s.pos.y > STEP_UP {
            None
        } else {
            Some(s.pos.y)
        }
    };
    if step_x != 0.0 {
        if let Some(y) = try_axis(s, s.pos.x + step_x, s.pos.z) {
            s.pos.x += step_x;
            if s.mode == MoveMode::Grounded { s.pos.y = y; }
        }
    }
    if step_z != 0.0 {
        if let Some(y) = try_axis(s, s.pos.x, s.pos.z + step_z) {
            s.pos.z += step_z;
            if s.mode == MoveMode::Grounded { s.pos.y = y; }
        }
    }

    // 鉛直移動と着地
    let gy = world.ground_height(s.pos.x, s.pos.z);
    if s.mode == MoveMode::Grounded {
        if s.pos.y > gy + 1e-4 {
            // 足元が地面より高い（崖を歩き出た）：落下に移る
            s.mode = MoveMode::Airborne;
            s.vel_y = 0.0;
            s.peak_y = s.pos.y;
        } else {
            s.pos.y = gy;
        }
    }
    if s.mode != MoveMode::Grounded {
        s.pos.y += s.vel_y * dt;
        if s.pos.y > s.peak_y { s.peak_y = s.pos.y; }
        if s.pos.y <= gy {
            let drop = s.peak_y - gy;
            if s.mode != MoveMode::Parachute && drop > SAFE_FALL_HEIGHT {
                res.landing_damage = (drop - SAFE_FALL_HEIGHT) * FALL_DAMAGE_PER_M;
            }
            res.landed = true;
            s.pos.y = gy;
            s.vel_y = 0.0;
            s.mode = MoveMode::Grounded;
            s.peak_y = gy;
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    // 平地と、x>=10 に壁があるスタブ世界
    struct Flat { wall_x: Option<f32> }
    impl MoveWorld for Flat {
        fn ground_height(&self, _x: f32, _z: f32) -> f32 { 0.0 }
        fn blocked(&self, x: f32, _y: f32, _z: f32, r: f32, _h: f32) -> bool {
            self.wall_x.is_some_and(|w| x + r > w)
        }
    }
    const DT: f32 = 1.0 / 60.0;
    fn fwd() -> MoveInput { MoveInput { move_z: 1.0, ..Default::default() } }
    fn run(s: &mut MoveState, i: &MoveInput, w: &Flat, secs: f32) -> StepResult {
        let mut r = StepResult::default();
        for _ in 0..(secs / DT).round() as u32 { r = step(s, i, w, DT); }
        r
    }

    #[test]
    fn movement_walk_speed() {
        let w = Flat { wall_x: None };
        let mut s = MoveState::new_grounded(Vec3::default());
        run(&mut s, &fwd(), &w, 1.0);
        assert!((s.pos.z - 5.0).abs() < 0.05, "z={}", s.pos.z);
    }

    #[test]
    fn movement_dash_and_crouch_speed() {
        let w = Flat { wall_x: None };
        let mut s = MoveState::new_grounded(Vec3::default());
        run(&mut s, &MoveInput { dash: true, ..fwd() }, &w, 1.0);
        assert!((s.pos.z - 8.0).abs() < 0.05);
        let mut c = MoveState::new_grounded(Vec3::default());
        run(&mut c, &MoveInput { crouch: true, ..fwd() }, &w, 1.0);
        assert!((c.pos.z - 2.5).abs() < 0.05);
    }

    #[test]
    fn movement_jump_apex() {
        let w = Flat { wall_x: None };
        let mut s = MoveState::new_grounded(Vec3::default());
        step(&mut s, &MoveInput { jump: true, ..Default::default() }, &w, DT);
        let mut apex = s.pos.y;
        for _ in 0..120 { step(&mut s, &MoveInput::default(), &w, DT); apex = apex.max(s.pos.y); }
        assert!((apex - 1.2).abs() < 0.08, "apex={apex}");
        assert_eq!(s.mode, MoveMode::Grounded);
    }

    #[test]
    fn movement_freefall_terminal_and_parachute() {
        let w = Flat { wall_x: None };
        let mut s = MoveState::new_freefall(Vec3 { x: 0.0, y: 150.0, z: 0.0 });
        for _ in 0..180 { step(&mut s, &MoveInput::default(), &w, DT); }
        assert_eq!(s.vel_y, -FREEFALL_SPEED);
        // 地上30m以下で自動開傘
        while s.mode == MoveMode::FreeFall { step(&mut s, &MoveInput::default(), &w, DT); }
        assert_eq!(s.mode, MoveMode::Parachute);
        let r = run(&mut s, &MoveInput::default(), &w, 5.0);
        assert!(r.landed || s.mode == MoveMode::Grounded);
        assert_eq!(s.mode, MoveMode::Grounded);
    }

    #[test]
    fn movement_landing_damage_threshold() {
        let w = Flat { wall_x: None };
        // 4m ちょうど相当（浮動小数の誤差を避け 3.9m）はダメージなし
        let mut a = MoveState { pos: Vec3 { x: 0.0, y: 3.9, z: 0.0 }, vel_y: 0.0, mode: MoveMode::Airborne, crouching: false, peak_y: 3.9 };
        let r = run(&mut a, &MoveInput::default(), &w, 2.0);
        assert!(r.landed || a.mode == MoveMode::Grounded);
        let mut dmg = 0.0;
        let mut b = MoveState { pos: Vec3 { x: 0.0, y: 6.0, z: 0.0 }, vel_y: 0.0, mode: MoveMode::Airborne, crouching: false, peak_y: 6.0 };
        for _ in 0..120 { dmg += step(&mut b, &MoveInput::default(), &w, DT).landing_damage; }
        assert!((dmg - 20.0).abs() < 0.01, "dmg={dmg}");
        let mut a2 = MoveState { pos: Vec3 { x: 0.0, y: 3.9, z: 0.0 }, vel_y: 0.0, mode: MoveMode::Airborne, crouching: false, peak_y: 3.9 };
        let mut d2 = 0.0;
        for _ in 0..120 { d2 += step(&mut a2, &MoveInput::default(), &w, DT).landing_damage; }
        assert_eq!(d2, 0.0);
    }

    #[test]
    fn movement_wall_slide() {
        let w = Flat { wall_x: Some(1.0) };
        let mut s = MoveState::new_grounded(Vec3::default());
        // 右前へ斜め移動：x は壁で止まり、z は進み続ける
        let i = MoveInput { move_x: 1.0, move_z: 1.0, ..Default::default() };
        run(&mut s, &i, &w, 1.0);
        assert!(s.pos.x + PLAYER_RADIUS <= 1.0 + 1e-3);
        assert!(s.pos.z > 2.0, "z={}", s.pos.z);
    }

    #[test]
    fn movement_deterministic() {
        let w = Flat { wall_x: Some(3.0) };
        let inputs = [MoveInput { move_x: 0.6, move_z: 0.8, yaw: 0.7, dash: true, ..Default::default() },
                      MoveInput { jump: true, move_z: 1.0, ..Default::default() }];
        let go = || {
            let mut s = MoveState::new_grounded(Vec3::default());
            for k in 0..300 { step(&mut s, &inputs[k % 2], &w, DT); }
            s
        };
        assert_eq!(go(), go());
    }
}
