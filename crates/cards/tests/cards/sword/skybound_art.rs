//! 【奥義】・【解放奥義】のゲージとカード。

use super::*;
use crate::common;
use crate::common::card_db;

#[test]
fn siete_evolves_all_at_10_and_super_evolves_at_15_including_itself() {
    let db = card_db();

    // 奥義値9：何も進化しない。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 6;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.board = vec![common::make_unit(
        1,
        QUICKBLADER,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
    )];
    let mut siete = common::make_hand_card(100, SIETE);
    siete.state_mut().evolutions_seen = 3;
    p1.hand = vec![siete];
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        game.player(Seat::First)
            .board
            .iter()
            .all(|u| u.evolution == Evolution::None)
    );

    // 奥義値10：進化前の味方フォロワーすべて（自身も）が進化し、進化済みはそのまま。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 6;
    p1.pp = 10;
    p1.max_pp = 10;
    let mut already_evo =
        common::make_unit(1, QUICKBLADER, CardKind::Follower, 3, 3, Keywords::RUSH, 1);
    already_evo.evolution = Evolution::Evolved;
    p1.board = vec![
        already_evo,
        common::make_unit(2, QUICKBLADER, CardKind::Follower, 1, 1, Keywords::NONE, 1),
    ];
    let mut siete = common::make_hand_card(100, SIETE);
    siete.state_mut().evolutions_seen = 4;
    let watcher = common::make_hand_card(101, MEG);
    p1.hand = vec![siete, watcher];
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let b = &game.player(Seat::First).board;
    assert_eq!(b.len(), 3);
    assert_eq!(b[0].evolution, Evolution::Evolved);
    assert_eq!(b[0].atk, 3, "already-evolved follower is not evolved again");
    assert_eq!(b[1].evolution, Evolution::Evolved);
    assert_eq!(b[1].atk, 3);
    assert_eq!(b[2].evolution, Evolution::Evolved, "Siete evolves itself");
    assert_eq!(b[2].atk, 6);
    assert_eq!(b[2].life, 5);
    assert_eq!(
        game.player(Seat::First).hand[0].state().evolutions_seen,
        2,
        "two followers evolved while watcher was in hand"
    );

    // 奥義値15：進化前の味方フォロワーすべて（自身も）が超進化する。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 10;
    p1.pp = 10;
    p1.max_pp = 10;
    p1.board = vec![common::make_unit(
        1,
        QUICKBLADER,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
    )];
    let mut siete = common::make_hand_card(100, SIETE);
    siete.state_mut().evolutions_seen = 5;
    p1.hand = vec![siete];
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let b = &game.player(Seat::First).board;
    assert_eq!(b[0].evolution, Evolution::SuperEvolved);
    assert_eq!(b[0].atk, 4);
    assert_eq!(b[1].evolution, Evolution::SuperEvolved);
    assert_eq!(b[1].atk, 7);
    assert_eq!(b[1].life, 6);
}
