//! 人間とCPUの対局。デッキからの対局開始、CPU用の盤面の複製、選んだ手の適用を検査する。

use std::path::Path;

use cardsim_app::{AgentKind, DeckFile, Opponent, Session, list_decks};
use cardsim_eumenides::GreedyAgent;

mod common;

fn decks() -> Vec<(std::path::PathBuf, DeckFile)> {
    list_decks(Path::new("fixtures/decks"))
        .or_else(|_| list_decks(Path::new("../../fixtures/decks")))
        .expect("the deck files are in the repository")
}

#[test]
fn the_deck_list_is_sorted_by_file_name() {
    let decks = decks();
    assert!(decks.len() >= 2);
    let names: Vec<_> = decks.iter().map(|(path, _)| path.clone()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn a_game_from_decks_records_the_players() {
    let cards = common::test_cards();
    let decks = [common::test_sword(), common::test_dragon()];
    let setup = cards
        .deck_setup(
            5,
            [(&decks[0], "first"), (&decks[1], "second")],
            ["human", "greedy"],
        )
        .expect("the decks hold card definitions");
    assert_eq!(setup.players[0].agent.kind, "human");
    assert_eq!(setup.players[1].agent.kind, "greedy");
    assert_eq!(
        setup.players[0]
            .deck
            .as_ref()
            .and_then(|deck| deck.name.clone()),
        decks[0].deck.name().map(str::to_string)
    );
    let session = Session::start(&cards, setup).expect("a new game");
    assert_eq!(session.human_seats(), [true, false]);
}

/// CPUは人間が操作しない席を受け持つ。
/// `seed` が同じなら `step_agent` と同じ手を選ぶ。
/// 計算開始時から履歴が進んでいれば、その計算で選んだ手は適用しない。
#[test]
fn the_agent_moves_only_for_its_own_seat() {
    let cards = common::test_cards();
    let decks = [common::test_sword(), common::test_dragon()];
    let setup = cards
        .deck_setup(
            9,
            [(&decks[0], "first"), (&decks[1], "second")],
            ["human", "greedy"],
        )
        .unwrap();
    let mut session = Session::start(&cards, setup.clone()).unwrap();
    // 先攻のマリガンは人間の番。
    assert!(session.agent_turn().is_none());
    let mulligan = cards.interaction(&session).mulligan_action();
    assert!(session.apply(&cards, mulligan));

    let turn = session.agent_turn().expect("the agent's mulligan");
    let mut opponent = Opponent::new(AgentKind::Greedy, 3);
    let chosen = opponent.think(&cards, &turn);
    // 同じ seed の `GreedyAgent` を `step_agent` に渡すと同じ手を選ぶ。
    let mut reference = Session::start(&cards, setup).unwrap();
    reference.apply(&cards, mulligan);
    let expected = reference
        .step_agent(&cards, &mut GreedyAgent::new(3))
        .expect("the agent acts");
    assert_eq!(chosen.action(), expected);

    // 盤面を複製した後に履歴が進んでいれば、選んだ手を適用しない。
    let mut moved = session.clone();
    moved.goto_first();
    assert!(!moved.apply_agent_move(&cards, chosen.clone()));
    assert!(session.apply_agent_move(&cards, chosen.clone()));
    assert_eq!(session.len(), 3);
    assert!(
        session.steps()[2].thought.is_some(),
        "greedy keeps its candidates"
    );
    // 同じ計算結果を二重に適用しない。
    assert!(!session.apply_agent_move(&cards, chosen));
    // 先攻の最初のターンは人間の番。
    assert!(session.agent_turn().is_none());
}

/// `Opponent` は別のスレッドへ渡せる。
#[test]
fn an_opponent_thinks_on_another_thread() {
    let cards = common::test_cards();
    let decks = [common::test_sword(), common::test_dragon()];
    let setup = cards
        .deck_setup(
            2,
            [(&decks[0], "first"), (&decks[1], "second")],
            ["random", "random"],
        )
        .unwrap();
    let mut session = Session::start(&cards, setup).unwrap();
    let cards = std::sync::Arc::new(cards);
    let mut opponent = Opponent::new(AgentKind::Random, 1);
    for _ in 0..20 {
        let Some(turn) = session.agent_turn() else {
            break;
        };
        let shared = cards.clone();
        let (back, chosen) = std::thread::spawn(move || {
            let chosen = opponent.think(&shared, &turn);
            (opponent, chosen)
        })
        .join()
        .unwrap();
        opponent = back;
        assert!(session.apply_agent_move(&cards, chosen));
    }
    assert!(session.len() > 1);
}
