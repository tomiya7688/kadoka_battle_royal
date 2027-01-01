//! ボットだけの試合で強さを測る統合テスト（#50 の検証基準: 順位の分布・生存 tick・安置内 tick）。
//! 既定では 1 試合を動かし、環境変数 BOT_BENCH_MATCHES で試合数を指定する。
//! 判断は既存の bot::decide（World::step の中で呼ばれる）に任せ、ここでは新しい判断を書かない。

use br_core::match_state::MatchPhase;
use br_core::world::World;

/// 参加者の数（全員ボット。ID は 1〜PLAYERS）。
const PLAYERS: u32 = 19;
/// 試合の tick 上限（20 分相当）。これを超えても結果段階にならない試合は「未決着」として数える。
const MAX_TICKS: u64 = 60 * 60 * 20;
/// 試合数の既定値（軽く 1 試合）。
const DEFAULT_MATCHES: usize = 1;
/// 試合 i の seed は BASE_SEED + i とする（同じ試合数なら同じ結果になる）。
const BASE_SEED: u64 = 1000;
/// 上位 10% の閾値（順位 / 参加者数 がこれ以下なら上位とみなす）。
const TOP_10_RATIO: f64 = 0.10;
/// 上位 25% の閾値（順位 / 参加者数 がこれ以下なら上位とみなす）。
const TOP_25_RATIO: f64 = 0.25;

/*
{
  "責務": { "BotResult": "1 試合での 1 体の成績（順位・生存 tick・安置内 tick）" },
  "フィールド": {
    "rank": "順位（1 が優勝）。未決着の試合では None",
    "survived_ticks": "生存していた tick 数（各 tick の step の後に数える）",
    "safe_ticks": "生存中に安置（ストームの現在の円の内側）にいた tick 数"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BotResult {
    /// 順位（1 が優勝）。未決着なら None。
    rank: Option<u32>,
    /// 生存していた tick 数。
    survived_ticks: u64,
    /// 生存中に安置内にいた tick 数。
    safe_ticks: u64,
}

/*
{
  "責務": { "MatchResult": "1 試合の結果（決着の有無・総 tick 数・各ボットの成績）" },
  "フィールド": {
    "finished": "結果段階まで進んだか（tick 上限内に決着したか）",
    "total_ticks": "試合の総 tick 数",
    "bots": "各ボットの成績（ID の昇順）"
  }
}
*/
#[derive(Debug, Clone, PartialEq, Eq)]
struct MatchResult {
    /// 結果段階まで進んだか。
    finished: bool,
    /// 試合の総 tick 数。
    total_ticks: u64,
    /// 各ボットの成績（ID の昇順）。
    bots: Vec<BotResult>,
}

/*
{
  "責務": { "Summary": "全試合の集計結果（標準出力に出す値）" },
  "フィールド": {
    "matches": "試合数",
    "unfinished_matches": "tick 上限までに決着しなかった試合数",
    "bot_count": "集計したボットの件数（試合数 × 参加者数）",
    "ranked_count": "順位が確定したボットの件数（決着した試合のみ）",
    "rank_mean": "順位の平均（確定分のみ）",
    "rank_median": "順位の中央値（確定分のみ）",
    "top10_rate": "上位 10% に入った割合（確定分のみ）",
    "top25_rate": "上位 25% に入った割合（確定分のみ）",
    "survived_mean": "生存 tick の平均（全ボット）",
    "safe_mean": "安置内 tick の平均（全ボット）",
    "safe_share": "生存中に占める安置内の割合（全ボット）",
    "total_ticks": "全試合の総 tick 数"
  }
}
*/
#[derive(Debug, Clone, Copy, PartialEq)]
struct Summary {
    /// 試合数。
    matches: usize,
    /// tick 上限までに決着しなかった試合数。
    unfinished_matches: usize,
    /// 集計したボットの件数。
    bot_count: usize,
    /// 順位が確定したボットの件数。
    ranked_count: usize,
    /// 順位の平均（確定分のみ）。
    rank_mean: f64,
    /// 順位の中央値（確定分のみ）。
    rank_median: f64,
    /// 上位 10% に入った割合（確定分のみ）。
    top10_rate: f64,
    /// 上位 25% に入った割合（確定分のみ）。
    top25_rate: f64,
    /// 生存 tick の平均。
    survived_mean: f64,
    /// 安置内 tick の平均。
    safe_mean: f64,
    /// 生存中に占める安置内の割合。
    safe_share: f64,
    /// 全試合の総 tick 数。
    total_ticks: u64,
}

/*
{
  "責務": { "match_count": "環境変数 BOT_BENCH_MATCHES から試合数を読む" },
  "処理": [
    "未設定なら既定の試合数（1）を返す",
    "設定されていれば 1 以上の整数として読む。それ以外は panic する"
  ],
  "戻り値": { "count": "試合数（1 以上）" },
  "副作用": { "なし": "環境変数は読むだけ" }
}
*/
/// 環境変数 BOT_BENCH_MATCHES から試合数を読む。
fn match_count() -> usize {
    match std::env::var("BOT_BENCH_MATCHES") {
        Ok(v) => v
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|&n| n >= 1)
            .expect("BOT_BENCH_MATCHES は 1 以上の整数で指定する"),
        Err(_) => DEFAULT_MATCHES,
    }
}

/*
{
  "責務": { "run_bot_match": "ボットだけの試合を 1 つ動かし、各ボットの成績を集める" },
  "処理": [
    "World::new で 19 体のボットの試合を作る（入力は空。ボットの判断は World::step が bot::decide で出す）",
    "結果段階になるまで、または tick 上限まで step を進める",
    "各 tick の後、生存中のボットの生存 tick を数え、ストームの現在の円の内側なら安置内 tick も数える",
    "結果段階になった試合だけ rank_of で各ボットの順位を読む（未決着なら順位は None）"
  ],
  "引数": { "seed": "試合の乱数の seed" },
  "戻り値": { "result": "決着の有無・総 tick 数・各ボットの成績（ID の昇順）" },
  "副作用": { "なし": "試合は呼び出しの中だけで動き、外の状態は変えない" },
  "補足": [
    "tick 上限までに決着しない試合は失敗にせず、未決着として集計に出す",
    "安置の判定は storm_view の現在の円（中心と半径）で、境界を含む（Storm の contains と同じ）"
  ]
}
*/
/// ボットだけの試合を 1 つ動かし、各ボットの成績を集める。
fn run_bot_match(seed: u64) -> MatchResult {
    let ids: Vec<u32> = (1..=PLAYERS).collect();
    let mut world = World::new(seed, &ids).expect("試合の作成に失敗");
    let mut survived = vec![0u64; ids.len()];
    let mut safe = vec![0u64; ids.len()];

    while world.phase() != MatchPhase::Result && world.tick() < MAX_TICKS {
        world.step(&[]);
        let zone = world.storm_view();
        for (i, &id) in ids.iter().enumerate() {
            let Some(view) = world.self_view(id) else {
                continue;
            };
            if !view.alive {
                continue;
            }
            survived[i] += 1;
            // 足元の位置の x は pos[0]、z は pos[2]。円の中心は [x, z]。
            let dx = view.pos[0] - zone.center[0];
            let dz = view.pos[2] - zone.center[1];
            if dx * dx + dz * dz <= zone.radius * zone.radius {
                safe[i] += 1;
            }
        }
    }

    let finished = world.phase() == MatchPhase::Result;
    let bots = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| BotResult {
            rank: if finished { world.rank_of(id) } else { None },
            survived_ticks: survived[i],
            safe_ticks: safe[i],
        })
        .collect();
    MatchResult {
        finished,
        total_ticks: world.tick(),
        bots,
    }
}

/*
{
  "責務": { "summarize": "全試合の成績を集計し、標準出力に出す値にまとめる" },
  "処理": [
    "決着した試合のボットだけ順位を集め、平均と中央値を求める（中央値は偶数件なら中央の 2 つの平均）",
    "順位 / 参加者数 が 0.10 以下なら上位 10%、0.25 以下なら上位 25% とみなし、確定分に対する割合を求める",
    "生存 tick と安置内 tick の平均を全ボットで求め、生存中に占める安置内の割合も求める",
    "未決着の試合数と総 tick 数を数える"
  ],
  "引数": { "matches": "全試合の結果" },
  "戻り値": { "summary": "集計結果" },
  "副作用": { "なし": "引数を読むだけ" },
  "補足": ["確定した順位が無い場合の割合・平均は 0 とする（0 除算を避ける）"]
}
*/
/// 全試合の成績を集計する。
fn summarize(matches: &[MatchResult]) -> Summary {
    let bots: Vec<BotResult> = matches
        .iter()
        .flat_map(|m| m.bots.iter().copied())
        .collect();
    let n = bots.len() as f64;

    let mut ranks: Vec<f64> = bots.iter().filter_map(|b| b.rank.map(f64::from)).collect();
    ranks.sort_by(f64::total_cmp);
    let ranked = ranks.len();
    let rank_mean = if ranked == 0 {
        0.0
    } else {
        ranks.iter().sum::<f64>() / ranked as f64
    };
    let rank_median = match ranked {
        0 => 0.0,
        k if k % 2 == 0 => (ranks[k / 2 - 1] + ranks[k / 2]) / 2.0,
        k => ranks[k / 2],
    };

    let players = f64::from(PLAYERS);
    let within = |ratio: f64| {
        if ranked == 0 {
            return 0.0;
        }
        ranks.iter().filter(|&&r| r / players <= ratio).count() as f64 / ranked as f64
    };

    let survived_total: u64 = bots.iter().map(|b| b.survived_ticks).sum();
    let safe_total: u64 = bots.iter().map(|b| b.safe_ticks).sum();

    Summary {
        matches: matches.len(),
        unfinished_matches: matches.iter().filter(|m| !m.finished).count(),
        bot_count: bots.len(),
        ranked_count: ranked,
        rank_mean,
        rank_median,
        top10_rate: within(TOP_10_RATIO),
        top25_rate: within(TOP_25_RATIO),
        survived_mean: survived_total as f64 / n,
        safe_mean: safe_total as f64 / n,
        safe_share: if survived_total == 0 {
            0.0
        } else {
            safe_total as f64 / survived_total as f64
        },
        total_ticks: matches.iter().map(|m| m.total_ticks).sum(),
    }
}

/*
{
  "責務": { "print_summary": "集計結果を標準出力に出す" },
  "引数": { "s": "集計結果" },
  "副作用": { "標準出力": "試合数・未決着数・順位・上位割合・生存 tick・安置内 tick・総 tick 数を出す" },
  "補足": ["テストを --nocapture で動かすと見える"]
}
*/
/// 集計結果を標準出力に出す。
fn print_summary(s: &Summary) {
    println!(
        "ボット試合の集計: 試合数={} 未決着={} ボット件数={} 順位確定={}",
        s.matches, s.unfinished_matches, s.bot_count, s.ranked_count
    );
    println!(
        "  順位: 平均 {:.2} / 中央値 {:.1}",
        s.rank_mean, s.rank_median
    );
    println!(
        "  上位10%に入った割合: {:.1}% / 上位25%に入った割合: {:.1}%",
        s.top10_rate * 100.0,
        s.top25_rate * 100.0
    );
    println!("  生存 tick: 平均 {:.1}", s.survived_mean);
    println!(
        "  安置内 tick: 平均 {:.1} / 生存中に占める割合 {:.1}%",
        s.safe_mean,
        s.safe_share * 100.0
    );
    println!(
        "  総 tick 数: 合計 {} / 試合あたり {:.1}",
        s.total_ticks,
        s.total_ticks as f64 / s.matches as f64
    );
}

#[test]
/// ボットだけの試合を指定数だけ動かし、同じ seed の結果が一致することを確かめてから集計を出す。
fn bot_only_matches_measure_strength() {
    let count = match_count();
    let matches: Vec<MatchResult> = (0..count as u64)
        .map(|i| run_bot_match(BASE_SEED + i))
        .collect();

    // 決定性: 同じ seed で動かし直すと、決着の有無・順位・生存 tick・安置内 tick がすべて同じになる
    let again = run_bot_match(BASE_SEED);
    assert_eq!(matches[0], again, "同じ seed なのに結果が一致しなかった");

    // 決着した試合は、全ボットの順位が確定している
    for m in matches.iter().filter(|m| m.finished) {
        assert!(
            m.bots.iter().all(|b| b.rank.is_some()),
            "決着した試合に順位の無いボットがいる"
        );
    }

    let summary = summarize(&matches);
    assert_eq!(summary.bot_count, count * PLAYERS as usize);
    print_summary(&summary);
}
