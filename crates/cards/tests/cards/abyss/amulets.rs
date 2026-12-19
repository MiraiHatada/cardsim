//! アミュレット。【カウントダウン】と【アクト】。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Pick, Seat};

/// 《文面:10152210》
/// 墓場が2増え、アクトで自身が破壊されて(card:90051130) が2枚出る。
/// 文面にコストの無い【アクト】はPPを払わずに使える [rule:amulet.act-free]。
#[test]
fn graveyard_amulet_fanfare_and_engage() {
    let db = common::card_db();
    let mut g = setup(&db, &[10152210], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).pp, 0, "the cost 3 used all PP");
    assert_eq!(g.player(Seat::First).cemetery, 2, "the cemetery gains 2");
    g.step(&db, Action::Engage { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board.iter().all(|u| u.card == CardId::new(GHOST)),
        "the amulet is destroyed and two tokens are summoned"
    );
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.pp, 0, "a free act pays no PP");
}

/// 《文面:10352210》
/// アクトでもう一度モードを選び、アミュレットは破壊される。
#[test]
fn synergy_castle_engage_repeats_the_fanfare() {
    let db = common::card_db();
    let mut g = setup(&db, &[10352210], 10);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    assert_eq!(g.player(Seat::First).hand.len(), 1, "one card drawn");
    g.step(&db, Action::Engage { unit: 1 }).unwrap();
    g.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "the amulet is destroyed");
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (2, 2),
        "one random follower gains +1/+1"
    );
    assert_eq!(me.pp, 7, "the engage costs 1 (10 - 2 - 1)");
}
