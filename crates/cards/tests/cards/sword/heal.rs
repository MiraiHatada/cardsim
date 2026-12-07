//! リーダーとフォロワーを回復する効果。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10121130)：自分の兵士フォロワーが場に出るたびに1回復。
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
