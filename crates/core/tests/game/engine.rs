//! エンジンの決定性と、試し打ちが終わること。

use crate::common::*;
use cardsim_core::{CardId, Game, ReserveCard, Rng, Seat};

// 決定性：同じ seed・同じランダムな行動の並びのゲームは、同じ `Game` になる。
// seed を変えると初期の手札が変わる。
#[test]
fn determinism_and_seed_diversity() {
    let db = db();
    let seed = 42;
    let d1 = deck(1, 40);
    let d2 = deck(2, 40);

    let mut g1 = Game::new(&db, [d1.clone(), d2.clone()], seed).unwrap();
    let mut g2 = Game::new(&db, [d1, d2], seed).unwrap();
    let mut rng1 = Rng::new(999);
    let mut rng2 = Rng::new(999);

    for _ in 0..50 {
        let legal1 = g1.legal_actions(&db);
        let legal2 = g2.legal_actions(&db);
        assert_eq!(legal1, legal2);
        if legal1.is_empty() {
            break;
        }
        let idx1 = rng1.below(legal1.len());
        let idx2 = rng2.below(legal2.len());
        assert_eq!(idx1, idx2);
        g1.step(&db, legal1[idx1]).unwrap();
        g2.step(&db, legal2[idx2]).unwrap();
    }
    assert_eq!(g1, g2);

    let mut mixed = Vec::with_capacity(40);
    for &id in &[1, 2, 3, 4, 5, 6, 7, 11] {
        for _ in 0..5 {
            mixed.push(CardId::new(id));
        }
    }
    let mut opening_hands = Vec::new();
    for s in 1..=20 {
        let g = Game::new(&db, [mixed.clone(), mixed.clone()], s).unwrap();
        let hand: Vec<CardId> = g
            .player(Seat::First)
            .hand
            .iter()
            .map(ReserveCard::card)
            .collect();
        opening_hands.push(hand);
    }
    let any_differ = opening_hands.iter().any(|h| h != &opening_hands[0]);
    assert!(
        any_differ,
        "First player opening hands should differ across seeds 1..20"
    );
}

// ランダムな試し打ち：ランダムな合法手（seed つき）で200ゲームを進めると、すべて2000手のうちに終わり、`Game::step` はすべて `Ok` を返す。
#[test]
fn random_playouts_terminate_and_succeed() {
    let db = db();

    let mut varied_deck = Vec::with_capacity(40);
    for &id in &[1, 2, 3, 4, 5, 6, 7, 8, 9, 11] {
        for _ in 0..4 {
            varied_deck.push(CardId::new(id));
        }
    }

    for game_idx in 0..200 {
        let seed = 1000 + game_idx as u64;
        let mut game = Game::new(&db, [varied_deck.clone(), varied_deck.clone()], seed).unwrap();
        let mut rng = Rng::new(seed ^ 0x9E37_79B9_7F4A_7C15);
        let mut steps = 0;

        while !game.is_over() {
            assert!(
                steps < 2000,
                "game {} did not terminate within 2000 steps (turn: {})",
                game_idx,
                game.turn
            );
            let legal = game.legal_actions(&db);
            assert!(
                !legal.is_empty(),
                "game {game_idx} is not over but has no legal actions at step {steps}"
            );
            let choice = rng.below(legal.len());
            let action = legal[choice];
            let res = game.step(&db, action);
            assert!(
                res.is_ok(),
                "game {game_idx} step {steps} action {action:?} failed with {res:?}"
            );
            steps += 1;
        }
    }
}
