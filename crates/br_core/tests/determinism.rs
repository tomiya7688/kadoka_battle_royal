//! 決定性テスト（W3-1）。同じ seed と入力列で state_hash が一致し、ボットだけの試合が勝者で終わることを確かめる。

use br_core::map::MapKind;
use br_core::world::{PlayerInput, World};

/// 試合の tick 上限（20 分相当）。これを超えても勝者が決まらなければ失敗とする。
const MAX_TICKS: u64 = 60 * 60 * 20;

/// 参加者 19 体の ID（1〜19）を返す。
fn bot_ids() -> Vec<u32> {
    (1..=19).collect()
}

/// 人間（ID 1）の決まった入力を tick から作る。
fn scripted_input(tick: u64) -> Vec<PlayerInput> {
    vec![PlayerInput {
        id: 1,
        move_dir: [(tick % 120) as f32 / 60.0 - 1.0, 0.5],
        sprint: tick % 200 < 50,
        fire: tick.is_multiple_of(30),
        aim_yaw: tick as f32 * 0.01,
        use_heal: tick.is_multiple_of(500),
        ..Default::default()
    }]
}

#[test]
/// 同じ seed と同じ入力列なら、毎 tick の state_hash が一致する。
fn same_seed_and_inputs_give_same_hash() {
    let mut a = World::new(7, &bot_ids()).expect("試合の作成に失敗");
    let mut b = World::new(7, &bot_ids()).expect("試合の作成に失敗");
    for t in 0..600u64 {
        let input = scripted_input(t);
        a.step(&input);
        b.step(&input);
        if t % 60 == 0 {
            assert_eq!(a.state_hash(), b.state_hash(), "tick {t} で状態がずれた");
        }
    }
    assert_eq!(a.state_hash(), b.state_hash());
}

/*
{
  "責務": { "ring_same_seed_and_inputs_give_same_hash": "環状道路の試合も、同じ seed と入力列なら毎 tick の state_hash が一致する" },
  "処理": ["同じ seed と種類で 2 試合を作り、同じ入力を 600 tick 与えて 60 tick ごとに state_hash を比べる"],
  "副作用": { "なし": "試合を 2 つ作って進めるだけ" }
}
*/
#[test]
/// 環状道路の試合も、同じ seed と同じ入力列なら毎 tick の state_hash が一致する。
fn ring_same_seed_and_inputs_give_same_hash() {
    let mut a = World::new_with_kind(7, MapKind::Ring, &bot_ids()).expect("試合の作成に失敗");
    let mut b = World::new_with_kind(7, MapKind::Ring, &bot_ids()).expect("試合の作成に失敗");
    for t in 0..600u64 {
        let input = scripted_input(t);
        a.step(&input);
        b.step(&input);
        if t % 60 == 0 {
            assert_eq!(
                a.state_hash(),
                b.state_hash(),
                "環状道路の tick {t} で状態がずれた"
            );
        }
    }
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
/// 初期状態から seed が違えば state_hash も違う（ハッシュが状態を区別する）。
fn different_seed_gives_different_hash() {
    let a = World::new(7, &bot_ids()).expect("試合の作成に失敗");
    let b = World::new(8, &bot_ids()).expect("試合の作成に失敗");
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
/// ボット19体だけの試合が、tick 上限内に勝者を決めて終わる。
fn bots_only_match_reaches_winner() {
    let mut world = World::new(12345, &bot_ids()).expect("試合の作成に失敗");
    while world.phase() != br_core::match_state::MatchPhase::Result && world.tick() < MAX_TICKS {
        world.step(&[]);
    }
    assert_eq!(
        world.phase(),
        br_core::match_state::MatchPhase::Result,
        "tick 上限 {MAX_TICKS} までに試合が終わらなかった"
    );
    assert!(world.winner().is_some(), "勝者が決まらなかった");
    assert_eq!(world.alive_count(), 1, "結果段階なのに生存者が1人ではない");
}
