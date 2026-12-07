//! 行動を決める席（`Game::deciding_seat`）。

use crate::common::*;
use cardsim_core::{Action, Game, Outcome, Phase, Seat};

/// マリガンでは、手札を替える席が決める。
#[test]
fn the_deciding_seat_during_the_mulligan_is_the_seat_that_swaps() {
    let db = db();
    let mut g = Game::new(&db, [deck(1, 30), deck(2, 30)], 7).expect("valid decks");
    assert_eq!(g.deciding_seat(), Some(Seat::First));
    g.step(&db, Action::Mulligan { swap: 0 })
        .expect("the first player mulligans");
    assert_eq!(g.deciding_seat(), Some(Seat::Second));
}

/// メインでは手番の席が決める。
#[test]
fn the_deciding_seat_during_the_main_phase_is_the_active_seat() {
    let db = db();
    let mut g = build_game(&db, [deck(1, 30), deck(2, 30)], 7);
    assert_eq!(g.deciding_seat(), Some(Seat::First));
    g.step(&db, Action::EndTurn).expect("EndTurn succeeds");
    assert_eq!(g.deciding_seat(), Some(Seat::Second));
}

/// 選択中は、対象を選ぶ席が決める。
#[test]
fn the_deciding_seat_during_a_choice_is_the_seat_that_chooses() {
    let db = db();
    let mut g = build_game(&db, [deck(1, 30), deck(2, 30)], 7);
    g.phase = Phase::Choosing(Seat::Second);
    assert_eq!(g.deciding_seat(), Some(Seat::Second));
}

/// 終局では決める席が無い。
#[test]
fn the_deciding_seat_after_the_end_is_none() {
    let db = db();
    let mut g = build_game(&db, [deck(1, 30), deck(2, 30)], 7);
    g.phase = Phase::Over(Outcome::Win(Seat::Second));
    assert_eq!(g.deciding_seat(), None);
}
