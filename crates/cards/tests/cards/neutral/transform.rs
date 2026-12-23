//! カードのコピー。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardId, Keywords, Pick, Seat};

#[test]
fn goddess_discards_three_and_copies_what_remains() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 2;
    let mut g = unit(1, GODDESS, 1, 5, Keywords::NONE);
    g.entered_turn = 0;
    p1.board = vec![g];
    p1.hand = [QUICKBLADER, LOUPE, GUILD, QUICKBLADER, LOUPE]
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(100 + i as u32, c))
        .collect();
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    for _ in 0..3 {
        // 常に残った中で最も左を選ぶ。手札の0、1、2の順。
        let pick = game
            .legal_actions(&db)
            .into_iter()
            .find(|a| matches!(a, Action::Choose(Pick::Hand(_))))
            .expect("a hand pick");
        game.step(&db, pick).unwrap();
    }
    let hand: Vec<u32> = game
        .player(Seat::First)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect();
    // 3枚捨てて2枚残り、残った2枚のコピーを加える（3枚に満たないため）。
    assert_eq!(hand.len(), 4, "{hand:?}");
    assert_eq!(hand[2..], hand[..2]);
}

// コピーは元のカードのコスト変更を引き継ぐ [rule:copy.inherits]。
#[test]
fn goddess_copies_keep_cost_changes() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 2;
    let mut g = unit(1, GODDESS, 1, 5, Keywords::NONE);
    g.entered_turn = 0;
    p1.board = vec![g];
    p1.hand = [GUILD, QUICKBLADER, QUICKBLADER, QUICKBLADER]
        .iter()
        .enumerate()
        .map(|(i, &c)| common::make_hand_card(100 + i as u32, c))
        .collect();
    p1.hand[0].state_mut().cost = cardsim_core::Timed::settled(-2);
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    // コストを下げた(card:10002210) を左に残し、3枚の(card:10021110) を捨てる。
    for i in 1..4 {
        game.step(&db, Action::Choose(Pick::Hand(i))).unwrap();
    }
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 2);
    assert_eq!(hand[1].card(), CardId::new(GUILD));
    assert_eq!(hand[1].state().cost.permanent(), -2);
    assert_ne!(hand[1].id, hand[0].id);
}
