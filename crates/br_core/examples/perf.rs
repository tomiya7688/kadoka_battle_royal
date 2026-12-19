//! 性能計測の例（設計書 9.2）。
//!
//! 20人の試合（ID 1 は人間相当の固定入力、ID 2〜20 はボット19体）を seed 固定で 10800 tick（3分相当）進め、
//! tick ごとの計算時間・ボット判断の推定時間・マップ生成の時間を集計して、9.2 の目標と比べる。
//! 実行: `cargo run --release -p br_core --example perf`（終了コードは計測が完了したら 0。合否は出力に表示する）

use std::hint::black_box;
use std::time::Instant;

use br_core::map;
use br_core::match_state::MatchPhase;
use br_core::world::{PlayerInput, World};

/*
{
  "責務": { "定数": "計測の条件（seed・人数・tick 数・回数）と 9.2 の目標値（ms）をまとめる" },
  "補足": ["目標値は docs/spec/battle-royale/design.md の 9.2 節と一致させる", "DECIDE_PERIOD は br_core の world.rs の非公開定数の複製"]
}
*/
/// 試合の seed（固定）。
const SEED: u64 = 42;
/// 参加者の人数（人間1＋ボット19）。
const PLAYERS: u32 = 20;
/// 3 分相当の tick 数（60Hz × 180 秒）。
const TICKS: u64 = 10_800;
/// マップ生成の計測回数（seed を変えて実行する）。
const MAP_RUNS: u64 = 10;
/// ボットの判断周期（world.rs の DECIDE_PERIOD の複製。非公開のため値を合わせて保つ）。
const DECIDE_PERIOD: f64 = 6.0;
/// 目標: 1 tick の平均（ms）。
const TARGET_TICK_MEAN_MS: f64 = 1.0;
/// 目標: 1 tick の 99 パーセンタイル（ms）。
const TARGET_TICK_P99_MS: f64 = 3.0;
/// 目標: ボット判断の tick 平均（ms）。
const TARGET_BOT_TICK_MEAN_MS: f64 = 0.3;
/// 目標: 1 回の判断ラウンド（全員）の時間（ms）。
const TARGET_BOT_ROUND_MS: f64 = 2.0;
/// 目標: マップ生成 1 回の時間（ms）。
const TARGET_MAP_MS: f64 = 100.0;

/*
{
  "責務": { "Stats": "時間の標本（ms）から平均・99 パーセンタイル・最大を持つ" },
  "フィールド": {
    "mean": "平均（ms）",
    "p99": "99 パーセンタイル（ms、最近傍順位法）",
    "max": "最大（ms）"
  }
}
*/
#[derive(Debug, Clone, Copy)]
struct Stats {
    /// 平均（ms）。
    mean: f64,
    /// 99 パーセンタイル（ms）。
    p99: f64,
    /// 最大（ms）。
    max: f64,
}

/*
{
  "責務": { "RunResult": "1 試合の計測結果（tick ごとの時間と結果段階の tick 数）を持つ" },
  "フィールド": {
    "tick_ms": "tick ごとの step の時間（ms）",
    "result_ticks": "step の後に結果段階だった tick 数"
  }
}
*/
struct RunResult {
    /// tick ごとの step の時間（ms）。
    tick_ms: Vec<f64>,
    /// step の後に結果段階だった tick 数。
    result_ticks: u64,
}

/*
{
  "責務": { "summarize": "時間の標本から平均・p99・最大を求める" },
  "処理": ["昇順に並べ、平均・最近傍順位の 99 パーセンタイル・最大を求める"],
  "引数": { "samples_ms": "時間の標本（ms）。並べ替えるため可変参照" },
  "戻り値": { "stats": "平均・p99・最大。標本が空なら全て 0" }
}
*/
/// 時間の標本から平均・p99・最大を求める。
fn summarize(samples_ms: &mut [f64]) -> Stats {
    if samples_ms.is_empty() {
        return Stats {
            mean: 0.0,
            p99: 0.0,
            max: 0.0,
        };
    }
    samples_ms.sort_by(f64::total_cmp);
    let n = samples_ms.len();
    let mean = samples_ms.iter().sum::<f64>() / n as f64;
    // 最近傍順位法: 順位 = ceil(0.99 × n)、添字はその 1 つ手前
    let rank = ((n as f64 * 0.99).ceil() as usize).clamp(1, n);
    Stats {
        mean,
        p99: samples_ms[rank - 1],
        max: samples_ms[n - 1],
    }
}

/*
{
  "責務": { "scripted_input": "指定した ID の人間相当の決まった入力を tick から作る" },
  "引数": { "id": "プレイヤー ID", "tick": "現在の tick" },
  "戻り値": { "input": "その tick の入力" },
  "補足": ["決定性テストと同じ系列の入力を使い、移動・射撃・回復を一通り発生させる"]
}
*/
/// 指定した ID の人間相当の決まった入力を tick から作る。
fn scripted_input(id: u32, tick: u64) -> PlayerInput {
    PlayerInput {
        id,
        move_dir: [(tick % 120) as f32 / 60.0 - 1.0, 0.5],
        sprint: tick % 200 < 50,
        fire: tick.is_multiple_of(30),
        aim_yaw: tick as f32 * 0.01 + id as f32 * 0.1,
        use_heal: tick.is_multiple_of(500),
        ..Default::default()
    }
}

/*
{
  "責務": { "run_match": "20人の試合を TICKS 回進め、tick ごとの step の時間を記録する" },
  "処理": [
    "ID 1〜20 で World::new を作る（seed 固定）",
    "all_human が偽なら ID 1 だけ入力を与え、残りはボットに任せる（判断あり）",
    "all_human が真なら全員に入力を与え、ボットの判断を走らせない（判断なし）",
    "step だけを Instant で挟んで時間を測り、結果段階の tick 数を数える"
  ],
  "引数": { "all_human": "全員に入力を与えるか（真ならボット判断なしの比較用）" },
  "戻り値": { "result": "計測結果。試合の作成に失敗したら Err の説明文" },
  "副作用": { "なし": "標準出力には何も出さない" }
}
*/
/// 20人の試合を TICKS 回進め、tick ごとの step の時間を記録する。
fn run_match(all_human: bool) -> Result<RunResult, String> {
    let ids: Vec<u32> = (1..=PLAYERS).collect();
    let mut world = World::new(SEED, &ids).map_err(|e| format!("試合の作成に失敗: {e:?}"))?;
    let mut tick_ms = Vec::with_capacity(TICKS as usize);
    let mut result_ticks = 0_u64;
    for t in 0..TICKS {
        // 入力の組み立ては計測の外で行う
        let inputs: Vec<PlayerInput> = if all_human {
            ids.iter().map(|&id| scripted_input(id, t)).collect()
        } else {
            vec![scripted_input(1, t)]
        };
        let start = Instant::now();
        world.step(&inputs);
        tick_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        if world.phase() == MatchPhase::Result {
            result_ticks += 1;
        }
    }
    Ok(RunResult {
        tick_ms,
        result_ticks,
    })
}

/*
{
  "責務": { "measure_map": "マップ生成（map::generate）の時間を MAP_RUNS 回計測する" },
  "処理": ["seed を変えながら map::generate を呼び、1 回ごとの時間（ms）を記録する", "戻り値は black_box で最適化により消されないようにする"],
  "戻り値": { "samples_ms": "1 回ごとのマップ生成時間（ms）" }
}
*/
/// マップ生成（map::generate）の時間を MAP_RUNS 回計測する。
fn measure_map() -> Vec<f64> {
    (0..MAP_RUNS)
        .map(|i| {
            let start = Instant::now();
            black_box(map::generate(SEED + i));
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect()
}

/*
{
  "責務": { "judge": "実測値が目標以下なら合、超えたら否の文字列を返す" },
  "引数": { "actual_ms": "実測（ms）", "target_ms": "目標の上限（ms）" },
  "戻り値": { "verdict": "合または否" }
}
*/
/// 実測値が目標以下なら「合」、超えたら「否」を返す。
fn judge(actual_ms: f64, target_ms: f64) -> &'static str {
    if actual_ms <= target_ms {
        "合"
    } else {
        "否"
    }
}

/*
{
  "責務": { "main": "計測を行い、9.2 の各指標の値と合否を標準出力に出す" },
  "処理": [
    "ボット判断あり（A）の試合を計測する",
    "全員に入力を与えた比較（B）の試合を計測し、A と B の差をボット判断の推定時間とする",
    "マップ生成を計測する",
    "各指標の平均・p99・最大と目標との合否を表示する"
  ],
  "副作用": { "出力": "標準出力に計測結果と合否を書く" },
  "補足": [
    "ボット判断の時間は decide_for が非公開のため直接計れない。A と B の差で推定する（試合の状態が少しずつ違うため近似）",
    "判断ラウンドの時間は、tick 平均の推定値に判断周期（6 tick）を掛けて推定する",
    "スナップショットのサイズ・クライアントの 1 フレーム・1 コアの同時試合数は本例の対象外"
  ]
}
*/
/// 計測を行い、9.2 の各指標の値と合否を標準出力に出す。
fn main() -> Result<(), String> {
    let build = if cfg!(debug_assertions) {
        "debug（注意: 目標判定は release で行う）"
    } else {
        "release"
    };
    println!("=== 性能計測（設計書 9.2） ===");
    println!(
        "環境: OS={} ARCH={} ビルド={}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        build
    );
    println!(
        "試合: seed={SEED} 人数={PLAYERS}（人間1＋ボット{}） tick={TICKS}",
        PLAYERS - 1
    );

    let a = run_match(false)?;
    let b = run_match(true)?;
    let map_samples = measure_map();

    let tick_a = summarize(&mut a.tick_ms.clone());
    let tick_b = summarize(&mut b.tick_ms.clone());
    let map = summarize(&mut map_samples.clone());

    // ボット判断の推定: A（判断あり）と B（判断なし）の tick 平均の差
    let bot_tick_mean = (tick_a.mean - tick_b.mean).max(0.0);
    let bot_round = bot_tick_mean * DECIDE_PERIOD;

    println!();
    println!("[1] 1 tick の計算時間（A: ボット19＋人間1）");
    println!(
        "    平均 {:.4} ms / p99 {:.4} ms / 最大 {:.4} ms",
        tick_a.mean, tick_a.p99, tick_a.max
    );
    println!(
        "    目標: 平均 <= {TARGET_TICK_MEAN_MS:.1} ms → {} / p99 <= {TARGET_TICK_P99_MS:.1} ms → {}",
        judge(tick_a.mean, TARGET_TICK_MEAN_MS),
        judge(tick_a.p99, TARGET_TICK_P99_MS)
    );
    println!("[2] ボット判断（推定: A の平均 − B の平均）");
    println!(
        "    tick 平均 {bot_tick_mean:.4} ms → 目標 <= {TARGET_BOT_TICK_MEAN_MS:.1} ms: {}",
        judge(bot_tick_mean, TARGET_BOT_TICK_MEAN_MS)
    );
    println!("    1 判断ラウンド（推定: tick 平均 × {DECIDE_PERIOD:.0}） {bot_round:.4} ms → 目標 <= {TARGET_BOT_ROUND_MS:.1} ms: {}", judge(bot_round, TARGET_BOT_ROUND_MS));
    println!("[3] マップ生成（{MAP_RUNS} 回）");
    println!(
        "    平均 {:.4} ms / 最大 {:.4} ms → 目標 <= {TARGET_MAP_MS:.0} ms（最大で判定）: {}",
        map.mean,
        map.max,
        judge(map.max, TARGET_MAP_MS)
    );
    println!(
        "[参考] B（全員に入力・判断なし）: 平均 {:.4} ms / p99 {:.4} ms / 最大 {:.4} ms",
        tick_b.mean, tick_b.p99, tick_b.max
    );
    println!(
        "[参考] 結果段階だった tick 数: A={} / B={}",
        a.result_ticks, b.result_ticks
    );

    let all_pass = judge(tick_a.mean, TARGET_TICK_MEAN_MS) == "合"
        && judge(tick_a.p99, TARGET_TICK_P99_MS) == "合"
        && judge(bot_tick_mean, TARGET_BOT_TICK_MEAN_MS) == "合"
        && judge(bot_round, TARGET_BOT_ROUND_MS) == "合"
        && judge(map.max, TARGET_MAP_MS) == "合";
    println!();
    println!(
        "総合: {}（未計測: スナップショット 1200 B、クライアントの 1 フレーム、1 コアの同時試合数）",
        if all_pass { "合" } else { "否" }
    );
    Ok(())
}
