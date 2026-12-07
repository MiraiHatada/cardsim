//! 手札を捨てる効果。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10312210》
///
/// 捨てて2枚引き、【アクト】で-0/-2。
#[test]
fn unkilling_village_discards_draws_and_engages() {
    let db = card_db();
    let mut g = setup_hand(&db, &[UNKILLING_VILLAGE, FAIRY], 3);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![QUICKBLADER, QUICKBLADER],
        "the fairy is discarded and two cards are drawn"
    );
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the engage destroys this"
    );
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        4,
        "one enemy follower gets -0/-2"
    );
}
