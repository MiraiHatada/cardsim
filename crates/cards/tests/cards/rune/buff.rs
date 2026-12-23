//! 手札と場のフォロワーへの+X/+Y。

use super::*;
use crate::common;

// (card:10633110)：ファンファーレで(card:10631110) 2体を出し、進化時に場の(card:10631110) すべてを+1/+0する。
#[test]
fn celestial_teacher_buffs_the_hands_on_evolve() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CELESTIAL_TEACHER], 4, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.board[1].atk, 1);
    assert_eq!(me.board[2].atk, 1);

    step(&mut g, &db, Action::Evolve { unit: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board[1].atk, 2);
    assert_eq!(me.board[2].atk, 2);
}

// (card:10932310)：場に出た(card:10931110) と手札に加えた(card:10931110) がそれぞれ+1/+0される。
#[test]
fn human_love_buffs_the_summoned_and_the_added_subject() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![HUMAN_LOVE], 3, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(IMMERSIVE_SUBJECT));
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 2));

    assert_eq!(me.hand.len(), 1);
    assert_eq!(me.hand[0].card(), CardId::new(IMMERSIVE_SUBJECT));
    assert_eq!(me.hand[0].state().atk_mod, 1);
    assert_eq!(me.hand[0].state().life_mod, 0);
}
