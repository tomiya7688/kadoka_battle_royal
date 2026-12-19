//! bench: br_core の World を複数試合ぶん順に進め、tick 時間の統計と 1 コアの目安試合数を出す。

use std::process::ExitCode;
use std::time::Instant;

use br_core::match_state::MatchPhase;
use br_core::units::TICK_HZ;
use br_core::world::World;

/// 1 試合あたりの人数（ボットのみ。server の既定 players_per_match と同じ）。
const BENCH_PLAYERS: u32 = 20;

/// 1 tick に使ってよい時間（マイクロ秒）。TICK_HZ から求める。
const TICK_BUDGET_US: f64 = 1_000_000.0 / TICK_HZ as f64;

/*
{
  "責務": { "TickStats": "tick 時間の統計（マイクロ秒）" },
  "フィールド": {
    "count": "計測した tick 数",
    "mean_us": "平均",
    "p99_us": "99 パーセンタイル（最近傍順位法）",
    "max_us": "最大"
  },
  "補足": ["count が 0 のときは各値とも 0.0"]
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickStats {
    /// 計測した tick 数。
    pub count: usize,
    /// 平均（マイクロ秒）。
    pub mean_us: f64,
    /// 99 パーセンタイル（マイクロ秒）。
    pub p99_us: f64,
    /// 最大（マイクロ秒）。
    pub max_us: f64,
}

/*
{
  "責務": { "BenchReport": "bench の結果（全 tick の統計と 1 コアの目安試合数）" },
  "フィールド": {
    "matches": "同時に回した試合数",
    "ticks": "1 試合あたりの tick 数",
    "stats": "全 tick の統計",
    "result_ticks": "結果段階だった tick 数（統計に含む）",
    "per_core_mean": "平均基準で 60Hz を満たす試合数の目安（計測不能なら None）",
    "per_core_p99": "p99 基準で 60Hz を満たす試合数の目安（計測不能なら None）"
  }
}
*/
#[derive(Debug, Clone, PartialEq)]
pub struct BenchReport {
    /// 同時に回した試合数。
    pub matches: u32,
    /// 1 試合あたりの tick 数。
    pub ticks: u32,
    /// 全 tick の統計。
    pub stats: TickStats,
    /// 結果段階だった tick 数（統計に含む）。
    pub result_ticks: u64,
    /// 平均基準の目安試合数。
    pub per_core_mean: Option<u32>,
    /// p99 基準の目安試合数。
    pub per_core_p99: Option<u32>,
}

/*
{
  "責務": { "summarize": "tick 時間の列から平均・p99・最大を求める純粋関数" },
  "処理": [
    "空なら全て 0.0 の統計を返す",
    "コピーを昇順に並べ、平均と最大を求める",
    "p99 は最近傍順位法（順位 = ceil(0.99 * n)、1 始まり、1〜n に丸める）で選ぶ"
  ],
  "引数": { "samples_us": "tick 時間の列（マイクロ秒）" },
  "戻り値": { "stats": "統計" },
  "副作用": { "なし": "引数は変更しない" }
}
*/
/// tick 時間の列から統計を求める。
///
/// 引数: `samples_us` tick 時間の列（マイクロ秒）。
/// 戻り値: 統計（件数・平均・p99・最大）。
pub fn summarize(samples_us: &[f64]) -> TickStats {
    if samples_us.is_empty() {
        return TickStats {
            count: 0,
            mean_us: 0.0,
            p99_us: 0.0,
            max_us: 0.0,
        };
    }
    let mut sorted = samples_us.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let sum: f64 = sorted.iter().sum();
    // 最近傍順位法の順位（1 始まり）
    let rank = ((0.99 * n as f64).ceil() as usize).clamp(1, n);
    TickStats {
        count: n,
        mean_us: sum / n as f64,
        p99_us: sorted[rank - 1],
        max_us: sorted[n - 1],
    }
}

/*
{
  "責務": { "matches_per_core": "1 tick の平均時間から、60Hz を満たす同時試合数の目安を求める純粋関数" },
  "処理": [
    "1 tick の予算（1 秒 ÷ TICK_HZ、マイクロ秒）を、1 試合の tick 時間で割る",
    "小数点以下は切り捨てる"
  ],
  "引数": { "tick_us": "1 試合の 1 tick の時間（マイクロ秒）" },
  "戻り値": { "matches": "目安の試合数。tick_us が 0 以下または NaN なら None" },
  "補足": ["1 コアで順に回す前提の目安であり、実際の並列性能とは一致しない"]
}
*/
/// 60Hz を満たす同時試合数の目安を求める。
///
/// 引数: `tick_us` 1 試合の 1 tick の時間（マイクロ秒）。
/// 戻り値: 目安の試合数。計測不能（0 以下・NaN）なら None。
pub fn matches_per_core(tick_us: f64) -> Option<u32> {
    if tick_us.is_nan() || tick_us <= 0.0 {
        return None;
    }
    let n = (TICK_BUDGET_US / tick_us).floor();
    Some(n.min(u32::MAX as f64) as u32)
}

/*
{
  "責務": { "run_matches": "ボットだけの試合を matches 件作り、全 tick を順に進めて計時する" },
  "処理": [
    "各試合のシードを 1 から振り、BENCH_PLAYERS 人の ID で World::new を作る",
    "tick ごとに全試合を 1 回ずつ step し、その時間を記録する（入力は空＝全員ボット）",
    "記録の後に take_events で イベントを捨て、蓄積させない",
    "全 tick の時間から統計と目安試合数を求める"
  ],
  "引数": { "matches": "同時に回す試合数", "ticks": "1 試合あたりの tick 数" },
  "戻り値": { "report": "計測結果。World の作成に失敗したら Err（理由の文字列）" },
  "副作用": { "時刻": "Instant で時間を計る（1 スレッドで順に実行する）" }
}
*/
/// ボットだけの試合を回して計測する。
///
/// 引数: `matches` 同時に回す試合数。`ticks` 1 試合あたりの tick 数。
/// 戻り値: 計測結果。試合の作成に失敗したら理由の文字列。
pub fn run_matches(matches: u32, ticks: u32) -> Result<BenchReport, String> {
    let ids: Vec<u32> = (0..BENCH_PLAYERS).collect();
    let mut worlds = Vec::with_capacity(matches as usize);
    for i in 0..matches {
        let seed = u64::from(i) + 1;
        let world =
            World::new(seed, &ids).map_err(|e| format!("試合 {seed} の作成に失敗: {e:?}"))?;
        worlds.push(world);
    }

    let mut samples_us = Vec::with_capacity(matches as usize * ticks as usize);
    let mut result_ticks: u64 = 0;
    for _ in 0..ticks {
        for world in worlds.iter_mut() {
            if world.phase() == MatchPhase::Result {
                result_ticks += 1;
            }
            let start = Instant::now();
            world.step(&[]);
            samples_us.push(start.elapsed().as_secs_f64() * 1_000_000.0);
            // イベントを捨てて蓄積させない（計時の外で行う）
            let _ = world.take_events();
        }
    }

    let stats = summarize(&samples_us);
    Ok(BenchReport {
        matches,
        ticks,
        stats,
        result_ticks,
        per_core_mean: matches_per_core(stats.mean_us),
        per_core_p99: matches_per_core(stats.p99_us),
    })
}

/*
{
  "責務": { "run_cli": "bench サブコマンドを実行し、結果を標準出力へ出す" },
  "処理": [
    "matches と ticks が 1 以上か確かめる（違えば標準エラーへ出して 1 を返す）",
    "run_matches で計測し、統計と 60Hz の目安を表示する"
  ],
  "引数": { "matches": "同時に回す試合数", "ticks": "1 試合あたりの tick 数" },
  "戻り値": { "exit": "成功なら 0、引数不正・試合の作成失敗は 1" },
  "エラー": { "引数不正": "0 を指定すると理由を標準エラーに出して 1", "試合の作成失敗": "理由を標準エラーに出して 1" },
  "副作用": { "標準出力": "結果を表示する" }
}
*/
/// bench サブコマンドを実行する。
///
/// 引数: `matches` 同時に回す試合数。`ticks` 1 試合あたりの tick 数。
/// 戻り値: 成功なら 0、失敗なら 1。
pub fn run_cli(matches: u32, ticks: u32) -> ExitCode {
    if matches == 0 || ticks == 0 {
        eprintln!("bench: --matches と --ticks は 1 以上を指定してください");
        return ExitCode::from(1);
    }
    let report = match run_matches(matches, ticks) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("bench: {e}");
            return ExitCode::from(1);
        }
    };
    let s = report.stats;
    let show = |v: Option<u32>| v.map_or("計測不能".to_string(), |n| format!("{n} 試合"));
    println!(
        "bench: {} 試合 × {} tick（1 試合 {BENCH_PLAYERS} 人、ボットのみ）",
        report.matches, report.ticks
    );
    println!(
        "tick 時間 [us]: 平均 {:.1} / p99 {:.1} / 最大 {:.1}（計 {} tick、うち結果段階 {}）",
        s.mean_us, s.p99_us, s.max_us, s.count, report.result_ticks
    );
    println!(
        "60Hz（1 tick の予算 {TICK_BUDGET_US:.0} us）の 1 コア目安: 平均基準 {} / p99 基準 {}",
        show(report.per_core_mean),
        show(report.per_core_p99)
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /*
    {
      "責務": { "近い値の比較": "浮動小数の比較を許容誤差つきで行う" },
      "引数": { "a": "期待値", "b": "実際の値" },
      "戻り値": { "eq": "差が 1e-6 以下なら真" }
    }
    */
    /// 浮動小数が許容誤差内で等しいかを返す（テスト用）。
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn summarize_empty_is_zero() {
        let s = summarize(&[]);
        assert_eq!(s.count, 0);
        assert!(close(s.mean_us, 0.0));
        assert!(close(s.p99_us, 0.0));
        assert!(close(s.max_us, 0.0));
    }

    #[test]
    fn summarize_single_sample() {
        let s = summarize(&[5.0]);
        assert_eq!(s.count, 1);
        assert!(close(s.mean_us, 5.0));
        assert!(close(s.p99_us, 5.0));
        assert!(close(s.max_us, 5.0));
    }

    #[test]
    fn summarize_one_to_hundred() {
        // 1..=100 を逆順で渡しても並べ替えて求まること
        let samples: Vec<f64> = (1..=100).rev().map(f64::from).collect();
        let s = summarize(&samples);
        assert_eq!(s.count, 100);
        assert!(close(s.mean_us, 50.5));
        // 最近傍順位法: ceil(0.99 * 100) = 99 番目の値
        assert!(close(s.p99_us, 99.0));
        assert!(close(s.max_us, 100.0));
    }

    #[test]
    fn summarize_does_not_reorder_input() {
        let samples = [3.0, 1.0, 2.0];
        let _ = summarize(&samples);
        assert_eq!(samples, [3.0, 1.0, 2.0]);
    }

    #[test]
    fn matches_per_core_uses_budget() {
        // 60Hz の予算は約 16666.7 us。1000 us なら 16 試合
        assert_eq!(matches_per_core(1000.0), Some(16));
        // 予算を超える 1 試合が 1 tick で 20000 us なら 0 試合
        assert_eq!(matches_per_core(20000.0), Some(0));
    }

    #[test]
    fn matches_per_core_rejects_invalid_time() {
        assert_eq!(matches_per_core(0.0), None);
        assert_eq!(matches_per_core(-1.0), None);
        assert_eq!(matches_per_core(f64::NAN), None);
    }

    #[test]
    fn run_matches_counts_every_tick() {
        let report = run_matches(2, 5).expect("試合は作れるはず");
        assert_eq!(report.matches, 2);
        assert_eq!(report.ticks, 5);
        assert_eq!(report.stats.count, 10);
        assert!(report.stats.max_us >= report.stats.p99_us);
        assert!(report.stats.p99_us >= 0.0);
    }
}
