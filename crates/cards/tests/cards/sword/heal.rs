//! リーダーとフォロワーを回復する効果。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10121130)：自分の兵士フォロワーが場に出るたびに1回復 [rule:play.tribe-enters]。
#[test]
fn lilala_heals_per_soldier() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 10;
    put_in_hand(&mut game, Seat::First, &[LILALA], 3);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).life, 11);
    // (card:10122120) は(card:90021120) 3体を出そうとするが、場の上限5枚のため2体しか入らない。
    put_in_hand(&mut game, Seat::First, &[LUMINOUS_MAGE], 5);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).board.len(), 5);
    assert_eq!(game.player(Seat::First).life, 13);
}

// (card:10121130) がいるとき、(card:10122310) の【モード】（1）で出る2枚の兵士で2回復する《カードQ&A:10121130》 [rule:play.tribe-enters]。
#[test]
fn lilala_heals_for_the_two_soldiers_of_ironcrown_majesty() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 10;
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 600, LILALA)];
    put_in_hand(&mut game, Seat::First, &[IRONCROWN_MAJESTY], 3);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(0))).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.life, 12, "one heal for each entering officer");
    assert_eq!(me.board.len(), 3);
}

#[test]
fn golden_cup_shoes_and_necklace_heal_and_buff() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).life = 10;
    common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 1, QUICKBLADER)];
    put_in_hand(
        &mut game,
        Seat::First,
        &[GOLDEN_CUP, GOLDEN_SHOES, GOLDEN_NECKLACE],
        3,
    );
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).life, 12);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let u = &game.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (2, 2));
    assert!(u.keywords.contains(Keywords::RUSH));
    assert!(u.keywords.contains(Keywords::WARD));
}

// 《文面:11121120》
#[test]
fn gift_brawler_makes_both_draw_and_heals_both_leaders() {
    let db = card_db();
    let mut game = evolvable_game(&db, &[11121120], 5);
    common::player_mut(&mut game, Seat::First).life = 10;
    common::player_mut(&mut game, Seat::Second).life = 19;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(game.player(Seat::Second).hand.len(), 1);
    assert_eq!(game.player(Seat::First).life, 12);
    assert_eq!(game.player(Seat::Second).life, 20, "capped at the maximum");
}
