//! 単位・定数・tick の定義。

/*
{
  "責務": { "TICK_HZ": "ゲームの固定 tick の周波数（Hz）を定める" },
  "補足": ["ゲームの更新は全てこの tick 単位で進み、実時間に依存しない", "1 tick = 1/60 秒"]
}
*/
pub const TICK_HZ: u32 = 60;

/*
{
  "責務": { "TICK_SECONDS": "1 tick の長さ（秒）を TICK_HZ から求めて保持する" },
  "補足": ["単位は秒（s）"]
}
*/
pub const TICK_SECONDS: f32 = 1.0 / TICK_HZ as f32;

/*
{
  "責務": { "SNAPSHOT_HZ": "スナップショット送信の基準周波数（Hz）を定める" },
  "補足": ["設定ファイルで変更できる既定値", "20Hz は 3 tick ごとの送信に相当する"]
}
*/
pub const SNAPSHOT_HZ: u32 = 20;
