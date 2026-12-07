//! 開いた記録を読むだけの対局。`Session::open` の対局は誰も進めず、`resume_from` の対局は進められる。

mod common;

use cardsim_app::{Cards, Resume, Session};
use cardsim_core::Action;
use cardsim_eumenides::GreedyAgent;

/// `agents` の席で `limit` 手まで指した対局。
fn played(cards: &Cards, agents: [&str; 2], limit: usize) -> Session {
    let sword = common::test_sword();
    let dragon = common::test_dragon();
    let setup = cards
        .deck_setup(3, [(&sword, "sword"), (&dragon, "dragon")], agents)
        .expect("valid decks");
    let mut session = Session::start(cards, setup).expect("a new game");
    let mut agent = GreedyAgent::new(3);
    while session.len() < limit {
        session
            .step_agent(cards, &mut agent)
            .expect("the agent acts");
    }
    session
}

fn opened(cards: &Cards, session: &Session) -> Session {
    let record = session.to_record(cards).expect("a record");
    let mut opened = Session::default();
    opened
        .open(cards, &record, "test.kamo")
        .expect("the record replays");
    opened
}

#[test]
fn an_opened_record_never_moves_on() {
    let cards = common::test_cards();
    let played = played(&cards, ["human", "human"], 12);
    assert!(!played.is_over());
    assert!(!played.is_read_only());
    assert!(played.can_advance());
    let legal = played.game().legal_actions(cards.db());

    let mut session = opened(&cards, &played);
    assert!(session.is_read_only());
    let len = session.len();
    session.goto_latest();
    assert!(session.at_latest());
    assert!(!session.can_advance());

    assert!(!session.apply(&cards, legal[0]));
    assert!(!session.apply(&cards, Action::EndTurn));
    assert!(
        session
            .step_agent(&cards, &mut GreedyAgent::new(3))
            .is_none()
    );
    assert!(session.agent_turn().is_none());
    assert!(!session.disarm_extra_pp());
    session.goto(1);
    assert!(!session.resume(9), "the history stays");
    assert_eq!(session.len(), len);
}

#[test]
fn an_agent_move_is_not_applied_to_an_opened_record() {
    let cards = common::test_cards();
    let played = played(&cards, ["greedy", "greedy"], 12);
    let turn = played.agent_turn().expect("the agent's turn");
    let mut opponent = cardsim_app::Opponent::new(cardsim_app::AgentKind::Greedy, 3);
    let agent_move = opponent.think(&cards, &turn);

    let mut session = opened(&cards, &played);
    session.goto_latest();
    let len = session.len();
    assert!(session.agent_turn().is_none());
    assert!(!session.apply_agent_move(&cards, agent_move));
    assert_eq!(session.len(), len);
}

#[test]
fn an_opened_record_cannot_be_operated_but_can_be_browsed() {
    let cards = common::test_cards();
    let played = played(&cards, ["human", "human"], 12);
    let mut session = opened(&cards, &played);
    session.goto_latest();
    let last = session.current();

    let interaction = cards.interaction(&session);
    assert!(!interaction.operable());
    assert!(!interaction.can_step_agent());
    assert!(interaction.buttons().is_empty());
    assert!(interaction.sources().is_empty());

    session.goto_first();
    assert_eq!(session.current(), 0);
    session.goto_next();
    assert_eq!(session.current(), 1);
    session.goto_latest();
    assert_eq!(session.current(), last);
}

/// 手札の公開は席で決まり、読むだけでも変わらない。
#[test]
fn opening_keeps_the_seats_and_the_visibility() {
    let cards = common::test_cards();
    let played = played(&cards, ["human", "greedy"], 6);
    let session = opened(&cards, &played);
    assert_eq!(session.human_seats(), [true, false]);
    assert_eq!(session.visibility(false), played.visibility(false));
    assert_eq!(session.visibility(true), played.visibility(true));
}

#[test]
fn resuming_a_record_can_move_on() {
    let cards = common::test_cards();
    let played = played(&cards, ["greedy", "greedy"], 12);
    let record = played.to_record(&cards).expect("a record");
    // 読むだけの対局の上に再開しても、指せるようになる。
    let mut session = opened(&cards, &played);
    assert!(session.is_read_only());
    session
        .resume_from(
            &cards,
            &record,
            &Resume {
                source: "test.kamo".to_string(),
                step: 6,
                humans: None,
                agent: "greedy".to_string(),
            },
        )
        .expect("the record resumes");
    assert!(!session.is_read_only());
    assert!(
        !session.can_advance(),
        "a continued record waits for a new random seed"
    );
    assert!(session.resume(9));
    assert!(session.can_advance());
    assert!(cards.interaction(&session).operable());
    let legal = session.game().legal_actions(cards.db());
    assert!(session.apply(&cards, legal[0]));
}

/// 新しく始めた対局は読むだけでない。
#[test]
fn a_new_session_is_not_read_only() {
    let cards = common::test_cards();
    let played = played(&cards, ["human", "greedy"], 1);
    assert!(!played.is_read_only());
    assert!(!Session::default().is_read_only());
}
