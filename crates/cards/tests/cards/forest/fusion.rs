//! 【融合】と、融合したときの追加の効果。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10213310》
///
/// 【融合】していれば2枚、していなければ1枚。
#[test]
fn garden_guidance_draws_two_when_fused() {
    let db = card_db();
    let mut g = setup_hand(&db, &[GARDEN_GUIDANCE, FAIRY], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    g.step(&db, Action::Fuse { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    if g.legal_actions(&db).contains(&Action::Choose(Pick::Done)) {
        g.step(&db, Action::Choose(Pick::Done)).unwrap();
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![QUICKBLADER, QUICKBLADER],
        "two cards instead of one"
    );

    let mut g = setup_hand(&db, &[GARDEN_GUIDANCE], 2);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First),
        vec![QUICKBLADER],
        "one card without fusion"
    );
}
