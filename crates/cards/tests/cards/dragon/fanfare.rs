//! 【ファンファーレ】で相手のフォロワーを破壊する。

use super::*;
use crate::common;

// (card:10141130) は【ファンファーレ】で相手のフォロワー1枚を破壊。
#[test]
fn novice_dragonslayer_fanfare() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 4;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10141130));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        10,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    assert_eq!(game.player(Seat::First).board.len(), 1);
}

// (card:10742110) は【守護】を持ち、【ファンファーレ】で相手のフォロワー1枚を破壊。
#[test]
fn mighty_dragon_gatekeeper_destroys_a_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.max_pp = 7;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10742110));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        20,
        FIRE_LIZARD,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    let gatekeeper = &game.player(Seat::First).board[0];
    assert_eq!(gatekeeper.atk, 10);
    assert_eq!(gatekeeper.life, 10);
    assert!(gatekeeper.keywords.contains(Keywords::WARD));
}
