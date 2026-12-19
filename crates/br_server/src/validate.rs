//! 不正入力の検査（design.md 6.8）。
//! 値の範囲・入力頻度・移動量・射撃間隔・拾得距離・違反の累積による切断判定を行う。
//! 時刻は引数で受け取り、renet や OS の時計には依存しない（純粋な検査）。

// 検査器はサーバーの tick ループ（W4-5）から呼ばれるまで未使用になるため、警告を抑える。
#![allow(dead_code)]

use std::collections::VecDeque;

use br_core::loot::PICKUP_RANGE_M;
use br_core::protocol::{
    dequantize_angle16, dequantize_pitch8, Buttons, InputFrame, MAX_INPUT_FRAMES,
};

/*
{
  "責務": { "ValidateLimits": "不正入力の検査で使う閾値をまとめて保持する" },
  "フィールド": {
    "violations_to_kick": "違反の累積で切断する閾値（超えたら切断）",
    "violation_window_s": "違反を数える時間窓（秒）",
    "max_packets_per_s": "1 秒あたりに受理する入力パケットの上限",
    "tick_dt_s": "1 tick の秒数（移動量の上限の計算に使う）",
    "move_margin_m": "1 tick の移動量の上限に足す余裕（m）"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValidateLimits {
    /// 違反の累積で切断する閾値（既定 30）。
    pub violations_to_kick: u32,
    /// 違反を数える時間窓（既定 10 秒）。
    pub violation_window_s: f64,
    /// 1 秒あたりに受理する入力パケットの上限（既定 70 件）。
    pub max_packets_per_s: u32,
    /// 1 tick の秒数（既定 60Hz）。
    pub tick_dt_s: f32,
    /// 1 tick の移動量の上限に足す余裕（既定 0.25m）。
    pub move_margin_m: f32,
}

impl Default for ValidateLimits {
    /// 処理: design.md 6.8 の既定値を入れた閾値を返す。
    /// 引数: なし。戻り値: 既定の閾値。
    fn default() -> Self {
        Self {
            violations_to_kick: 30,
            violation_window_s: 10.0,
            max_packets_per_s: 70,
            tick_dt_s: 1.0 / 60.0,
            move_margin_m: 0.25,
        }
    }
}

/*
{
  "責務": { "FireBlock": "射撃ができない理由（リロード中・武器切替中）を表す" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireBlock {
    /// リロード中。
    Reloading,
    /// 武器切替中。
    Switching,
}

/*
{
  "責務": { "Violation": "不正入力の理由を表す。違反の種類ごとに処理と累積の扱いが決まる" },
  "補足": [
    "NonFinite・MoveOutOfRange・AimOutOfRange・FrameCount・PacketRate・MoveTooFar・Blocked は値の異常や頻度超過",
    "DisallowedButton は許可されない状態のボタンで、丸めて処理する",
    "FireTooSoon・FireBlocked・PickupTooFar は無視する"
  ]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Violation {
    /// 浮動小数が NaN・無限大である（field は項目名）。
    NonFinite { field: &'static str },
    /// 移動入力が -1〜1 の範囲外である（-128 など）。
    MoveOutOfRange { field: &'static str, value: i8 },
    /// 俯角・仰角が ±90 度を超えている。
    AimOutOfRange { pitch_deg: f32 },
    /// フレーム数が 0 件、または上限（3 件）を超えている。
    FrameCount { count: usize },
    /// 1 秒あたりの入力パケット数が上限を超えている。
    PacketRate { limit: u32 },
    /// 1 tick の移動距離が上限を超えている。
    MoveTooFar { dist_m: f32, max_m: f32 },
    /// 移動先が地形外・壁の中である。
    Blocked,
    /// 許可されない状態のボタンが立っていた（bits は除去したビット）。
    DisallowedButton { bits: u8 },
    /// 連射間隔より早く撃った（wait_s は残り秒数）。
    FireTooSoon { wait_s: f32 },
    /// リロード中または武器切替中に撃った。
    FireBlocked { by: FireBlock },
    /// 拾得物が拾得距離より遠い。
    PickupTooFar { dist_m: f32, limit_m: f32 },
}

/*
{
  "責務": { "Action": "違反に対してサーバーが取る処理を表す" },
  "補足": ["Drop は入力を捨てる", "Revert は直前の位置へ戻す", "Clamp は値を丸めて続ける", "Ignore は無視する"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 入力（パケットまたはフレーム）を捨てる。
    Drop,
    /// 移動を直前の位置へ戻す。
    Revert,
    /// 値を丸めて処理を続ける。
    Clamp,
    /// 何もしない。
    Ignore,
}

impl Violation {
    /// 処理: 違反に対して取る処理を返す（design.md 6.8 の「違反時」列どおり）。
    /// 引数: なし。戻り値: 処理の種類。
    pub fn action(&self) -> Action {
        match self {
            Violation::MoveTooFar { .. } | Violation::Blocked => Action::Revert,
            Violation::DisallowedButton { .. } => Action::Clamp,
            Violation::FireTooSoon { .. }
            | Violation::FireBlocked { .. }
            | Violation::PickupTooFar { .. } => Action::Ignore,
            _ => Action::Drop,
        }
    }

    /// 処理: この違反を累積の対象に数えるかを返す（位置の上限と入力頻度だけ数える）。
    /// 引数: なし。戻り値: 数えるなら true。
    pub fn counts_as_violation(&self) -> bool {
        matches!(
            self,
            Violation::PacketRate { .. } | Violation::MoveTooFar { .. } | Violation::Blocked
        )
    }
}

/*
{
  "責務": { "Decision": "違反を記録した結果、接続を続けるか切断するかを表す" }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// 接続を続ける。
    Keep,
    /// 違反の累積が閾値を超えたので切断する。count は時間窓内の違反回数。
    Kick { count: usize },
}

/*
{
  "責務": { "Validator": "入力検査の状態（パケット頻度・違反の時刻・最後の射撃）を保持し、時刻を引数で受けて検査する" },
  "フィールド": {
    "limits": "検査の閾値",
    "packet_times": "直近 1 秒に受理したパケットの時刻（秒）",
    "violation_times": "時間窓内の違反の時刻（秒）",
    "last_shot_s": "最後に受理した射撃の時刻（秒）。未射撃なら None"
  },
  "補足": ["時刻は呼び出し側が単調増加で渡す", "副作用は内部の記録だけで、通信や時計には触れない"]
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct Validator {
    limits: ValidateLimits,
    packet_times: VecDeque<f64>,
    violation_times: VecDeque<f64>,
    last_shot_s: Option<f64>,
}

impl Validator {
    /// 処理: 閾値を指定して空の検査器を作る。
    /// 引数: `limits` 検査の閾値。戻り値: 検査器。
    pub fn new(limits: ValidateLimits) -> Self {
        Self {
            limits,
            packet_times: VecDeque::new(),
            violation_times: VecDeque::new(),
            last_shot_s: None,
        }
    }

    /// 処理: 1 パケットのフレーム数と 1 秒あたりの頻度を検査し、受理なら記録する。
    /// 引数: `now_s` 受信時刻（秒）、`frame_count` パケットのフレーム数。
    /// 戻り値: 受理なら Ok。違反なら Err（頻度超過は Drop で累積の対象）。
    pub fn check_packet(&mut self, now_s: f64, frame_count: usize) -> Result<(), Violation> {
        if frame_count == 0 || frame_count > MAX_INPUT_FRAMES {
            return Err(Violation::FrameCount { count: frame_count });
        }
        prune(&mut self.packet_times, now_s, 1.0);
        if self.packet_times.len() >= self.limits.max_packets_per_s as usize {
            return Err(Violation::PacketRate {
                limit: self.limits.max_packets_per_s,
            });
        }
        self.packet_times.push_back(now_s);
        Ok(())
    }

    /// 処理: 1 tick の移動を検査する。位置はクライアントから受けず、サーバーの計算結果を渡す。
    /// 引数: `prev` 直前の位置、`next` 計算後の位置（[x, y, z] m）、`max_speed_mps` 上限の速さ（ダッシュ速度など）、`is_walkable` 地形・壁の中でないかを返す関数。
    /// 戻り値: 問題なければ Ok。違反なら Err（呼び出し側は直前の位置へ戻す）。
    pub fn check_move(
        &self,
        prev: [f32; 3],
        next: [f32; 3],
        max_speed_mps: f32,
        is_walkable: impl Fn([f32; 3]) -> bool,
    ) -> Result<(), Violation> {
        for v in prev.iter().chain(next.iter()) {
            check_finite("pos", *v)?;
        }
        let dx = next[0] - prev[0];
        let dy = next[1] - prev[1];
        let dz = next[2] - prev[2];
        let dist_m = (dx * dx + dy * dy + dz * dz).sqrt();
        let max_m = max_speed_mps * self.limits.tick_dt_s + self.limits.move_margin_m;
        if dist_m > max_m {
            return Err(Violation::MoveTooFar { dist_m, max_m });
        }
        if !is_walkable(next) {
            return Err(Violation::Blocked);
        }
        Ok(())
    }

    /// 処理: 射撃を検査し、受理なら射撃時刻を記録する（リロード・武器切替中は撃てない）。
    /// 引数: `now_s` 射撃時刻（秒）、`interval_s` 連射間隔（秒）、`block` 撃てない状態（無ければ None）。
    /// 戻り値: 受理なら Ok。違反なら Err（無視する）。
    pub fn try_fire(
        &mut self,
        now_s: f64,
        interval_s: f32,
        block: Option<FireBlock>,
    ) -> Result<(), Violation> {
        if let Some(by) = block {
            return Err(Violation::FireBlocked { by });
        }
        check_finite("fire_interval", interval_s)?;
        if let Some(last) = self.last_shot_s {
            let elapsed = now_s - last;
            // 浮動小数の誤差で境界が落ちないよう、わずかな許容を入れる。
            let slack = 1e-6;
            if elapsed + slack < f64::from(interval_s) {
                return Err(Violation::FireTooSoon {
                    wait_s: (f64::from(interval_s) - elapsed) as f32,
                });
            }
        }
        self.last_shot_s = Some(now_s);
        Ok(())
    }

    /// 処理: 違反を時間窓の累積に記録し、閾値を超えたら切断を返す。累積対象でない違反は記録しない。
    /// 引数: `now_s` 違反の時刻（秒）、`violation` 起きた違反。
    /// 戻り値: 接続を続けるか切断するか。
    pub fn record(&mut self, now_s: f64, violation: &Violation) -> Decision {
        if !violation.counts_as_violation() {
            return Decision::Keep;
        }
        prune(&mut self.violation_times, now_s, self.limits.violation_window_s);
        self.violation_times.push_back(now_s);
        let count = self.violation_times.len();
        if count > self.limits.violations_to_kick as usize {
            Decision::Kick { count }
        } else {
            Decision::Keep
        }
    }
}

/*
{
  "責務": { "prune": "時間窓の外に出た古い時刻を先頭から取り除く" },
  "引数": { "times": "時刻の列（昇順）", "now_s": "現在の時刻（秒）", "window_s": "窓の長さ（秒）" },
  "副作用": "times の先頭から要素を取り除く"
}
*/
fn prune(times: &mut VecDeque<f64>, now_s: f64, window_s: f64) {
    // 窓の外（now - 時刻 が窓以上）になった古い要素を先頭から捨てる。
    while let Some(&front) = times.front() {
        if now_s - front >= window_s {
            times.pop_front();
        } else {
            break;
        }
    }
}

/*
{
  "責務": { "check_finite": "浮動小数が有限値（NaN・無限大でない）かを検査する" },
  "引数": { "field": "項目名（違反の表示用）", "v": "検査する値" },
  "戻り値": "有限なら Ok、そうでなければ NonFinite"
}
*/
pub fn check_finite(field: &'static str, v: f32) -> Result<(), Violation> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(Violation::NonFinite { field })
    }
}

/*
{
  "責務": { "check_move_axis": "移動入力の 1 軸が -1〜1（i8 の -127〜127）に収まるかを検査する" },
  "引数": { "field": "項目名", "value": "移動入力（i8）" },
  "戻り値": "範囲内なら Ok、-128 なら MoveOutOfRange",
  "補足": "プロトコルは -127〜127 を -1.0〜1.0 に対応させるため、-128 だけが範囲外になる"
}
*/
pub fn check_move_axis(field: &'static str, value: i8) -> Result<(), Violation> {
    if value == i8::MIN {
        Err(Violation::MoveOutOfRange { field, value })
    } else {
        Ok(())
    }
}

/*
{
  "責務": { "check_aim_deg": "視点（度）が有限で、pitch が ±90 度以内かを検査する" },
  "引数": { "yaw_deg": "視点の yaw（度）", "pitch_deg": "視点の pitch（度）" },
  "戻り値": "問題なければ Ok。NaN・無限大は NonFinite、pitch が範囲外なら AimOutOfRange"
}
*/
pub fn check_aim_deg(yaw_deg: f32, pitch_deg: f32) -> Result<(), Violation> {
    check_finite("yaw", yaw_deg)?;
    check_finite("pitch", pitch_deg)?;
    // 量子化の丸めで境界がわずかにずれても落ちないよう、小さな許容を入れる。
    if pitch_deg.abs() > 90.0 + 1e-3 {
        return Err(Violation::AimOutOfRange { pitch_deg });
    }
    Ok(())
}

/*
{
  "責務": { "clamp_buttons": "空中で許可されないボタン（ダッシュ・ジャンプ）と未定義のビットを除去する" },
  "引数": { "buttons": "受け取ったボタン", "airborne": "空中にいるなら true" },
  "戻り値": "(丸めたボタン, 除去したビットがあれば DisallowedButton)",
  "補足": "除去は違反として数えず、処理を続ける（丸める）"
}
*/
pub fn clamp_buttons(buttons: Buttons, airborne: bool) -> (Buttons, Option<Violation>) {
    // 定義済みのボタンは 5 ビット（ダッシュ・ジャンプ・しゃがみ・射撃・覗き込み）。
    const KNOWN_MASK: u8 = Buttons::DASH | Buttons::JUMP | Buttons::CROUCH | Buttons::FIRE | Buttons::ADS;
    let unknown = buttons.bits & !KNOWN_MASK;
    let mut kept = buttons.bits & KNOWN_MASK;
    if airborne {
        kept &= !(Buttons::DASH | Buttons::JUMP);
    }
    let removed = ((buttons.bits & KNOWN_MASK) & !kept) | unknown;
    let clamped = if removed != 0 {
        Some(Violation::DisallowedButton { bits: removed })
    } else {
        None
    };
    (Buttons { bits: kept }, clamped)
}

/*
{
  "責務": { "check_frame": "1 フレームの移動・視点・ボタンを検査し、丸めた結果を返す" },
  "引数": { "frame": "受け取ったフレーム", "airborne": "空中にいるなら true" },
  "戻り値": "Ok((丸めたフレーム, 丸めた内容があれば DisallowedButton))。値が不正なら Err（フレームを捨てる）"
}
*/
pub fn check_frame(
    frame: &InputFrame,
    airborne: bool,
) -> Result<(InputFrame, Option<Violation>), Violation> {
    check_move_axis("move_fwd", frame.move_fwd)?;
    check_move_axis("move_side", frame.move_side)?;
    check_aim_deg(dequantize_angle16(frame.yaw), dequantize_pitch8(frame.pitch))?;
    let (buttons, clamped) = clamp_buttons(frame.buttons, airborne);
    Ok((InputFrame { buttons, ..*frame }, clamped))
}

/*
{
  "責務": { "check_pickup": "拾得物との距離が拾得距離以内かを検査する" },
  "引数": { "player": "プレイヤーの位置（m）", "item": "拾得物の位置（m）" },
  "戻り値": "拾得距離以内なら Ok。遠ければ PickupTooFar（無視する）。NaN・無限大は NonFinite"
}
*/
pub fn check_pickup(player: [f32; 3], item: [f32; 3]) -> Result<(), Violation> {
    for v in player.iter().chain(item.iter()) {
        check_finite("pos", *v)?;
    }
    let dx = player[0] - item[0];
    let dy = player[1] - item[1];
    let dz = player[2] - item[2];
    let dist_m = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist_m > PICKUP_RANGE_M {
        return Err(Violation::PickupTooFar {
            dist_m,
            limit_m: PICKUP_RANGE_M,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 試験用: 既定の閾値の検査器を作る。
    fn v() -> Validator {
        Validator::new(ValidateLimits::default())
    }

    /// 試験用: 常に歩ける地形。
    fn open(_p: [f32; 3]) -> bool {
        true
    }

    /// 試験用: 指定の値で入力フレームを作る（視点は 0 度）。
    fn frame(fwd: i8, side: i8, buttons: u8) -> InputFrame {
        InputFrame {
            seq: 1,
            move_fwd: fwd,
            move_side: side,
            yaw: 0,
            pitch: 128,
            buttons: Buttons { bits: buttons },
        }
    }

    #[test]
    fn move_axis_accepts_range_and_rejects_min() {
        assert!(check_move_axis("move_fwd", 127).is_ok());
        assert!(check_move_axis("move_fwd", -127).is_ok());
        assert_eq!(
            check_move_axis("move_fwd", -128),
            Err(Violation::MoveOutOfRange { field: "move_fwd", value: -128 })
        );
    }

    #[test]
    fn check_frame_accepts_normal_and_rejects_bad_move() {
        assert!(check_frame(&frame(127, -127, 0), false).is_ok());
        assert!(check_frame(&frame(-128, 0, 0), false).is_err());
        assert!(check_frame(&frame(0, -128, 0), false).is_err());
    }

    #[test]
    fn aim_rejects_nan_infinity_and_pitch_over_90() {
        assert!(check_aim_deg(10.0, 90.0).is_ok());
        assert!(check_aim_deg(10.0, -90.0).is_ok());
        assert_eq!(
            check_aim_deg(f32::NAN, 0.0),
            Err(Violation::NonFinite { field: "yaw" })
        );
        assert_eq!(
            check_aim_deg(0.0, f32::INFINITY),
            Err(Violation::NonFinite { field: "pitch" })
        );
        assert_eq!(
            check_aim_deg(0.0, f32::NEG_INFINITY),
            Err(Violation::NonFinite { field: "pitch" })
        );
        assert_eq!(
            check_aim_deg(0.0, 95.0),
            Err(Violation::AimOutOfRange { pitch_deg: 95.0 })
        );
    }

    #[test]
    fn non_finite_positions_are_rejected() {
        let mut val = v();
        assert_eq!(
            val.check_move([0.0, 0.0, 0.0], [f32::NAN, 0.0, 0.0], 8.0, open),
            Err(Violation::NonFinite { field: "pos" })
        );
        assert_eq!(
            check_pickup([0.0, 0.0, 0.0], [0.0, f32::INFINITY, 0.0]),
            Err(Violation::NonFinite { field: "pos" })
        );
        assert_eq!(
            val.try_fire(1.0, f32::NAN, None),
            Err(Violation::NonFinite { field: "fire_interval" })
        );
    }

    #[test]
    fn buttons_clamp_airborne_dash_and_jump_and_unknown_bits() {
        // 地上ではダッシュ・ジャンプとも通る
        let (b, c) = clamp_buttons(Buttons { bits: Buttons::DASH | Buttons::JUMP }, false);
        assert_eq!(b.bits, Buttons::DASH | Buttons::JUMP);
        assert!(c.is_none());
        // 空中では除去され、丸めとして返る（累積の対象にはならない）
        let (b, c) = clamp_buttons(Buttons { bits: Buttons::DASH | Buttons::FIRE }, true);
        assert_eq!(b.bits, Buttons::FIRE);
        assert_eq!(c, Some(Violation::DisallowedButton { bits: Buttons::DASH }));
        assert!(!c.unwrap().counts_as_violation());
        // 未定義のビットも除去される
        let (b, c) = clamp_buttons(Buttons { bits: 0x80 | Buttons::ADS }, false);
        assert_eq!(b.bits, Buttons::ADS);
        assert_eq!(c, Some(Violation::DisallowedButton { bits: 0x80 }));
    }

    #[test]
    fn packet_rate_allows_70_per_second_and_rejects_71st() {
        let mut val = v();
        for i in 0..70 {
            assert!(val.check_packet(i as f64 * 0.01, 1).is_ok(), "{i} 件目は受理");
        }
        assert_eq!(
            val.check_packet(0.9, 1),
            Err(Violation::PacketRate { limit: 70 })
        );
        // 1 秒後には窓が空いて受理される
        assert!(val.check_packet(1.5, 1).is_ok());
    }

    #[test]
    fn frame_count_must_be_1_to_3() {
        let mut val = v();
        assert_eq!(val.check_packet(0.0, 0), Err(Violation::FrameCount { count: 0 }));
        assert_eq!(val.check_packet(0.0, 4), Err(Violation::FrameCount { count: 4 }));
        assert!(val.check_packet(0.0, 3).is_ok());
    }

    #[test]
    fn move_limit_is_dash_speed_per_tick_plus_margin() {
        let val = v();
        // 8 m/s × 1/60 s + 0.25 m ≒ 0.383 m まで。0.3 m は受理、0.5 m は拒否
        assert!(val.check_move([0.0, 0.0, 0.0], [0.3, 0.0, 0.0], 8.0, open).is_ok());
        let err = val.check_move([0.0, 0.0, 0.0], [0.5, 0.0, 0.0], 8.0, open);
        assert!(matches!(err, Err(Violation::MoveTooFar { .. })));
        assert_eq!(err.unwrap_err().action(), Action::Revert);
    }

    #[test]
    fn move_into_wall_is_blocked_and_reverted() {
        let val = v();
        // x が 0.05 を超える位置は壁の中とみなす
        let wall = |p: [f32; 3]| p[0] <= 0.05;
        assert_eq!(
            val.check_move([0.0, 0.0, 0.0], [0.1, 0.0, 0.0], 8.0, wall),
            Err(Violation::Blocked)
        );
        assert!(Violation::Blocked.counts_as_violation());
        assert_eq!(Violation::Blocked.action(), Action::Revert);
    }

    #[test]
    fn fire_respects_interval_and_blocks() {
        let mut val = v();
        assert!(val.try_fire(1.0, 0.5, None).is_ok());
        assert!(matches!(
            val.try_fire(1.2, 0.5, None),
            Err(Violation::FireTooSoon { .. })
        ));
        assert!(val.try_fire(1.5, 0.5, None).is_ok());
        assert_eq!(
            val.try_fire(3.0, 0.5, Some(FireBlock::Reloading)),
            Err(Violation::FireBlocked { by: FireBlock::Reloading })
        );
        assert_eq!(
            Violation::FireTooSoon { wait_s: 0.1 }.action(),
            Action::Ignore
        );
    }

    #[test]
    fn pickup_range_is_checked() {
        assert!(check_pickup([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]).is_ok());
        assert!(matches!(
            check_pickup([0.0, 0.0, 0.0], [2.0, 0.0, 0.0]),
            Err(Violation::PickupTooFar { .. })
        ));
    }

    #[test]
    fn violations_within_window_kick_after_limit_exceeded() {
        let mut val = v();
        let bad = Violation::Blocked;
        // 30 回までは切断しない
        for i in 0..30 {
            assert_eq!(val.record(i as f64 * 0.1, &bad), Decision::Keep, "{i} 回目");
        }
        // 31 回目で切断
        assert_eq!(val.record(3.0, &bad), Decision::Kick { count: 31 });
    }

    #[test]
    fn old_violations_expire_after_window() {
        let mut val = v();
        for i in 0..30 {
            val.record(i as f64 * 0.1, &Violation::Blocked);
        }
        // 10 秒後は古い違反が窓から外れ、切断されない
        assert_eq!(val.record(20.0, &Violation::Blocked), Decision::Keep);
    }

    #[test]
    fn non_counting_violations_do_not_accumulate() {
        let mut val = v();
        let ignored = Violation::FireTooSoon { wait_s: 0.1 };
        for i in 0..100 {
            assert_eq!(val.record(i as f64 * 0.01, &ignored), Decision::Keep);
        }
        let dropped = Violation::FrameCount { count: 0 };
        assert_eq!(val.record(1.0, &dropped), Decision::Keep);
    }
}
