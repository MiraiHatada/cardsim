//! 直前の決断について `Agent` が報告する内容。対局中の画面の候補に使う（記録には書かない）。

use cardsim_core::{Action, CardDb, CardDef, CardId, CardKind, Class, Game};
use cardsim_eumenides::{Agent, GreedyAgent, MctsAgent, MctsConfig, RandomAgent};

fn db() -> CardDb {
    let mut db = CardDb::new();
    for (id, cost, atk, life) in [
        (1u32, 1u8, 1i32, 1i32),
        (2, 2, 2, 2),
        (3, 3, 3, 3),
        (4, 4, 4, 4),
    ] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("follower {atk}/{life} cost {cost}"),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost,
            atk,
            life,
            ..Default::default()
        });
    }
    db
}

fn deck(count: usize) -> Vec<CardId> {
    (0..count)
        .map(|i| CardId::new(((i % 4) + 1) as u32))
        .collect()
}

/// 先攻のプレイヤーの `Main` フェーズの対局。
fn game(db: &CardDb) -> Game {
    let mut game = Game::new(db, [deck(30), deck(30)], 11).expect("valid decks");
    for _ in 0..2 {
        game.step(db, Action::Mulligan { swap: 0 })
            .expect("mulligan");
    }
    assert_eq!(game.turn, 1);
    game
}

#[test]
fn random_reports_no_thought() {
    let db = db();
    let game = game(&db);
    let mut agent = RandomAgent::new(11);
    agent.act(&db, &game);
    assert!(agent.last_thought().is_none());
}

#[test]
fn greedy_reports_one_value_per_candidate() {
    let db = db();
    let game = game(&db);
    let legal = game.legal_actions(&db);
    assert!(legal.len() > 1, "a meaningful decision");

    let mut agent = GreedyAgent::new(11);
    assert!(agent.last_thought().is_none());
    let action = agent.act(&db, &game);
    assert!(legal.contains(&action));

    let thought = agent.last_thought().expect("greedy reports its scores");
    assert!(thought.summary.is_none());
    assert_eq!(thought.candidates.len(), legal.len());
    for (candidate, expected) in thought.candidates.iter().zip(&legal) {
        assert_eq!(candidate.action, *expected);
        assert!(candidate.visits.is_none());
        assert!(
            candidate.value.is_some_and(f32::is_finite),
            "every compared action gets a finite score"
        );
    }
}

#[test]
fn mcts_reports_root_visits_and_values() {
    let db = db();
    let game = game(&db);
    let legal = game.legal_actions(&db);
    assert!(legal.len() > 1, "a meaningful decision");

    let config = MctsConfig {
        iterations: 8,
        candidates: 1,
        horizon_turns: 0,
        ..MctsConfig::default()
    };
    let mut agent = MctsAgent::new(11, config);
    assert!(agent.last_thought().is_none());
    let action = agent.act(&db, &game);
    assert!(legal.contains(&action));

    let thought = agent.last_thought().expect("mcts reports its root");
    assert_eq!(thought.candidates.len(), legal.len());
    for (candidate, expected) in thought.candidates.iter().zip(&legal) {
        assert_eq!(candidate.action, *expected);
        assert!(candidate.visits.is_some());
        if let Some(value) = candidate.value {
            assert!(value.is_finite());
        }
    }
    let visits: u32 = thought
        .candidates
        .iter()
        .map(|c| c.visits.unwrap_or(0))
        .sum();
    assert!(visits > 0, "the root visits reach the thought");
}
