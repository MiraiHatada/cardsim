//! 場に出す：フォロワー・トークンを場に出す効果。

use super::*;
use crate::common;

/// 《文面:10133320》
/// 《文面:10134110》
/// 《FAQ:s99nerwk4》の【例1】の形。
/// (card:10133320) で出した(card:90031140) と、(card:10134110) の【エンハンス_10】で出た3枚を破壊し、13/13の(card:90034120) を出す。
#[test]
fn quon_enhance_ten_destroys_shikigami_and_summons_a_13_13_kijin() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ONI_CALL, QUON], 10, 10)); // (card:10133320)（(card:90031140) を1枚出す）
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(hand_ids(&g, Seat::First), vec![QUON]);
    common::player_mut(&mut g, Seat::First).pp = 10;
    step(&mut g, &db, Action::Play { hand: 0 }); // 【エンハンス_10】
    let me = g.player(Seat::First);
    assert_eq!(
        me.board
            .iter()
            .filter(|u| u.card == CardId::new(KIJIN))
            .count(),
        1,
        "one kijin"
    );
    let kijin = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(KIJIN))
        .expect("the kijin is on the board");
    assert_eq!(
        (kijin.atk, kijin.life),
        (13, 13),
        "FAQ s99nerwk4 example 1 gives +12/+12"
    );
    assert!(
        me.board
            .iter()
            .all(|u| u.card != CardId::new(TENKOU) && u.card != CardId::new(KATASHIRO)),
        "all shikigami are destroyed"
    );
}

/// 《文面:10331120》
/// ファンファーレと進化時で1枚ずつ出る。
#[test]
fn five_element_ascetic_summons_katashiro_twice() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FIVE_ELEMENT_ASCETIC], 4, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).board[1].card, CardId::new(KATASHIRO));
    step(&mut g, &db, Action::Evolve { unit: 0 });
    assert_eq!(g.player(Seat::First).board.len(), 3, "one more at evolve");
    assert_eq!(g.player(Seat::First).board[2].card, CardId::new(KATASHIRO));
}

/// 《文面:10332310》
/// 2枚がこの順で出る。
#[test]
fn dual_create_summons_guardian_then_clay_golem() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![DUAL_CREATE], 4, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    let board = &g.player(Seat::First).board;
    assert_eq!(board[0].card, CardId::new(GUARDIAN_GOLEM));
    assert_eq!(board[1].card, CardId::new(CLAY_GOLEM));
}

// 《文面:10031320》
// (card:90031110) 2/2が1枚出る。
#[test]
fn summon_truth_puts_out_a_clay_golem() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![SUMMON_TRUTH], 2, 7));
    step(&mut g, &db, Action::Play { hand: 0 });
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(CLAY_GOLEM));
    assert_eq!((me.board[0].atk, me.board[0].life), (2, 2));
}

// (card:10631120)：ファンファーレで(card:10002120) を出し、超進化時に他の味方フォロワーへ【突進】を与える。
#[test]
fn librarian_summons_a_mammoth_and_grants_rush() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![FANTASY_LIBRARIAN], 6, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[1].card, CardId::new(CARAVAN_MAMMOTH));
    assert!(!me.board[1].keywords.contains(Keywords::RUSH));

    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let me = g.player(Seat::First);
    assert!(me.board[1].keywords.contains(Keywords::RUSH));
}

// (card:10631310)：(card:10631110) 2体を自分の場に出す。
#[test]
fn celestial_gift_puts_out_two_celestial_hands() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CELESTIAL_GIFT], 2, 7));
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(me.board[0].card, CardId::new(CELESTIAL_HAND));
    assert_eq!(me.board[1].card, CardId::new(CELESTIAL_HAND));
}

// (card:10632110)：ファンファーレで(card:10631110) 2体を出し、自分の(card:10631110) が場に出るたびに自分のリーダーを1回復する。
#[test]
fn celestial_student_summons_two_hands_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![CELESTIAL_STUDENT], 5, 7));
    common::player_mut(&mut g, Seat::First).life = 15;
    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert_eq!(me.life, 17);
}

// 《文面:11031310》
#[test]
fn workshop_move_summons_three_clay_golems() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WORKSHOP_MOVE], 4));

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert!(me.board.iter().all(|u| u.card == CardId::new(CLAY_GOLEM)));
    assert!(
        me.board
            .iter()
            .all(|u| !u.keywords.contains(Keywords::STORM)),
        "no storm without the enhance"
    );
}

// (card:11031310) の【エンハンス_8】では、出した3枚すべてが【疾走】を持つ。
#[test]
fn workshop_move_enhance_eight_gives_storm_to_all_three() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::main(vec![WORKSHOP_MOVE], 8));

    step(&mut g, &db, Action::Play { hand: 0 });

    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 3);
    assert!(
        me.board
            .iter()
            .all(|u| u.card == CardId::new(CLAY_GOLEM) && u.keywords.contains(Keywords::STORM)),
        "all three have storm"
    );
}

// 《文面:11132110》
#[test]
fn glorious_witch_fills_the_board_with_snowmen_and_buffs_them() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![11132110], 8, 10));
    step(&mut g, &db, Action::Play { hand: 0 });
    let cards: Vec<u32> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(cards, [11132110, 90001140, 90001140, 90001130, 90001130]);
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    let stats: Vec<_> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| (u.atk, u.life))
        .collect();
    assert_eq!(stats, [(7, 7), (3, 2), (3, 2), (2, 4), (2, 4)]);
}
