//! リーダーを回復する効果。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Keywords, Seat};

/// 《文面:10002110》
#[test]
fn henriette_heals_two_on_evolve_and_four_on_super_evolve() {
    let db = card_db();

    // 進化: 2回復。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 5;
        p1.ep = 1;
        p1.life = 15;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            HENRIETTE,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Evolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).life, 17);
        assert_eq!(game.player(Seat::First).board[0].atk, 5);
        assert_eq!(game.player(Seat::First).board[0].life, 5);
    }

    // 超進化: 4回復。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.turns_taken = 7;
        p1.sep = 1;
        p1.life = 15;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            HENRIETTE,
            CardKind::Follower,
            3,
            3,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).life, 19);
        assert_eq!(game.player(Seat::First).board[0].atk, 6);
        assert_eq!(game.player(Seat::First).board[0].life, 6);
    }
}

/// 《文面:10402110》
#[test]
fn cosmos_angel_heals_followers_and_the_leader_at_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let p = common::player_mut(&mut game, Seat::First);
    p.life = 10;
    let mut other = unit(701, common::QUICKBLADER, 1, 3, Keywords::NONE);
    other.max_life = 5;
    p.board = vec![board_card(&db, 700, 10402110), other];
    game.step(&db, Action::EndTurn).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.life, 11);
    assert_eq!(me.board[1].life, 4);
    assert!(me.board[0].keywords.contains(Keywords::AURA));
}

/// 《文面:10404112》
#[test]
fn sandalphon_crest_heals_at_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    common::player_mut(&mut game, Seat::First).life = 10;
    hold_crest(&mut game, Seat::First, 800, 10404112, Some(2));
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).life, 11);
}

/// 《文面:10404112》
#[test]
fn sandalphon_crest_heals_followers_too() {
    let db = card_db();
    let mut game = setup(&db, &[], 5);
    let mut other = unit(701, common::QUICKBLADER, 1, 3, Keywords::NONE);
    other.max_life = 5;
    common::player_mut(&mut game, Seat::First).board = vec![other];
    hold_crest(&mut game, Seat::First, 800, 10404112, Some(2));
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::First).board[0].life, 4);
}
