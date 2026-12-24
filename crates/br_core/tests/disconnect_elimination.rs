//! 切断による脱落の結合テスト（W7-6）。remove_player が切断者を脱落（原因=切断）にし、生存者の勝敗が正しく決まり、切断済みの人への入力が無視されることを公開 API だけで確かめる。

use br_core::match_state::MatchPhase;
use br_core::world::{EliminationCause, PlayerInput, SelfView, World, WorldEvent};

/// 降下から探索へ入るまで進める tick の上限（降下は 7200 tick 以内に終わる）。
const DESCENT_TICK_LIMIT: u64 = 7200;

/*
{
  "責務": { "explore_world": "指定した参加者で試合を作り、降下が終わって探索段階に入った状態を返す" },
  "処理": [
    "シード 7 で試合を作る",
    "段階が降下の間は、入力なしで 1 tick ずつ進める（上限 DESCENT_TICK_LIMIT）",
    "探索段階に入ったことを確かめ、それまでに溜まったイベントを捨てる"
  ],
  "引数": { "players": "参加者の ID の列" },
  "戻り値": { "world": "探索段階の試合（イベントは空）" },
  "エラー": { "パニック": "上限までに探索段階へ入らなければ失敗とする" }
}
*/
/// 指定した参加者で、探索段階に入った試合を作る。
fn explore_world(players: &[u32]) -> World {
    let mut w = World::new(7, players).expect("参加者は有効");
    for _ in 0..DESCENT_TICK_LIMIT {
        if w.phase() != MatchPhase::Descent {
            break;
        }
        w.step(&[]);
    }
    assert_eq!(w.phase(), MatchPhase::Exploring, "降下が終わり探索に入る");
    let _ = w.take_events();
    w
}

/*
{
  "責務": { "count_disconnect_elims": "イベントの中で、指定した人の切断による脱落の数を数える" },
  "引数": { "events": "取り出したイベント", "victim": "脱落した人の ID" },
  "戻り値": { "count": "原因=切断・撃破者なしの脱落の回数" }
}
*/
/// 指定した人の、切断による脱落イベントの数を数える。
fn count_disconnect_elims(events: &[WorldEvent], victim: u32) -> usize {
    events
        .iter()
        .filter(|e| {
            matches!(
                e,
                WorldEvent::Eliminated {
                    victim: v,
                    killer: None,
                    cause: EliminationCause::Disconnect,
                } if *v == victim
            )
        })
        .count()
}

/*
{
  "責務": { "disconnected_player_becomes_eliminated": "探索中に切断された人は、原因=切断・撃破者なしの脱落として 1 回だけ扱われることを確かめる" },
  "処理": [
    "3 人で探索に入り、ID 1 を切断する",
    "Eliminated（原因=切断・撃破者なし）が 1 件だけ出ることを見る",
    "生存者が 2 人になり、段階は探索のまま、優勝者はまだ無いことを見る",
    "その人の自分の状態が生存でなくなっていることを見る",
    "同じ人の 2 回目の切断は false で、イベントは出ないことを見る"
  ]
}
*/
#[test]
/// 探索中に切断された人は、切断による脱落として 1 回だけ扱われる。
fn disconnected_player_becomes_eliminated() {
    let mut w = explore_world(&[0, 1, 2]);
    assert!(w.remove_player(1), "生存中の人は切断で脱落する");
    let events = w.take_events();
    assert_eq!(
        events,
        vec![WorldEvent::Eliminated {
            victim: 1,
            killer: None,
            cause: EliminationCause::Disconnect,
        }],
        "切断の脱落が 1 件だけ出る"
    );
    assert_eq!(w.alive_count(), 2);
    assert_eq!(w.phase(), MatchPhase::Exploring);
    assert_eq!(w.winner(), None);
    assert_eq!(w.self_view(1).map(|v| v.alive), Some(false));

    assert!(!w.remove_player(1), "2 回目は生存中ではないので false");
    assert!(w.take_events().is_empty(), "2 回目では何も出ない");
    assert!(!w.remove_player(99), "いない ID は false");
}

/*
{
  "責務": { "same_tick_disconnects_keep_outcome": "同じ tick（step の間）に複数人が切断しても、生存者数・段階・優勝者が一貫することを確かめる" },
  "処理": [
    "4 人で探索に入り、ID 1 と ID 2 を続けて切断する",
    "2 人とも切断の脱落が 1 件ずつ出て、生存者は 2 人・優勝者は無し・段階は探索のままであることを見る",
    "残りの 1 人（ID 3）を切断すると、残った ID 0 が優勝で結果段階になることを見る"
  ],
  "補足": ["順位の値（placements や rank_of）は World の公開 API に無いので、ここでは直接見ない"]
}
*/
#[test]
/// 同じ tick に複数人が切断しても、生存者数・段階・優勝者が一貫する。
fn same_tick_disconnects_keep_outcome() {
    let mut w = explore_world(&[0, 1, 2, 3]);
    assert!(w.remove_player(1));
    assert!(w.remove_player(2));
    let events = w.take_events();
    assert_eq!(events.len(), 2, "切断の脱落は 2 件だけ出る");
    assert_eq!(count_disconnect_elims(&events, 1), 1);
    assert_eq!(count_disconnect_elims(&events, 2), 1);
    assert_eq!(w.alive_count(), 2);
    assert_eq!(w.phase(), MatchPhase::Exploring);
    assert_eq!(w.winner(), None, "生存者が 2 人なので優勝はまだ決まらない");
    assert_eq!(w.self_view(1).map(|v| v.alive), Some(false));
    assert_eq!(w.self_view(2).map(|v| v.alive), Some(false));
    assert_eq!(w.self_view(0).map(|v| v.alive), Some(true));

    assert!(w.remove_player(3));
    assert_eq!(w.phase(), MatchPhase::Result);
    assert_eq!(w.winner(), Some(0), "最後に残った ID 0 が優勝");
    assert_eq!(w.alive_count(), 1);
    let last = w.take_events();
    assert_eq!(count_disconnect_elims(&last, 3), 1);
}

/*
{
  "責務": { "disconnected_input_is_ignored": "切断済みの人に入力を送っても、パニックせず、その人の状態と試合の進みが変わらないことを確かめる" },
  "処理": [
    "3 人で探索に入り、ID 1 を切断して、その時の自分の状態を控える",
    "ID 1 に移動・射撃・回復・拾得の入力を付けて 120 tick 進める",
    "ID 1 の状態が控えたものと同じで、tick は 120 増えることを見る",
    "その間に ID 1 が撃たれた・撃った・拾ったイベントが出ないことを見る"
  ]
}
*/
#[test]
/// 切断済みの人に入力を送っても、パニックせず、その人の状態は変わらない。
fn disconnected_input_is_ignored() {
    let mut w = explore_world(&[0, 1, 2]);
    assert!(w.remove_player(1));
    let _ = w.take_events();
    let before: SelfView = w.self_view(1).expect("参加者がいる");
    let tick_before = w.tick();

    let mut touched = false;
    for _ in 0..120 {
        w.step(&[PlayerInput {
            id: 1,
            move_dir: [1.0, 0.0],
            sprint: true,
            aim_yaw: 1.0,
            fire: true,
            use_heal: true,
            pickup: Some(0),
            ..Default::default()
        }]);
        touched |= w.take_events().iter().any(|e| match e {
            WorldEvent::Hit {
                shooter, target, ..
            } => *shooter == 1 || *target == 1,
            WorldEvent::Eliminated { victim, .. } => *victim == 1,
            WorldEvent::Picked { player, .. } => *player == 1,
        });
    }
    assert!(!touched, "切断済みの人に関するイベントは出ない");
    assert_eq!(w.self_view(1), Some(before), "状態は変わらない");
    assert_eq!(w.tick(), tick_before + 120, "試合は進む");
}
