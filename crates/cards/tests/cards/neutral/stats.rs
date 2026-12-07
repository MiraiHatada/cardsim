//! ステータスの増減と、データどおりのステータス。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Keywords, Seat};

/// 《文面:10001110》
#[test]
fn unyielding_fighter_gains_stats_with_enhance() {
    let db = card_db();

    // 2 PPで【エンハンス】なし: 2/2。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, UNYIELDING_FIGHTER));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 2);
        assert_eq!(p1.board[0].life, 2);
    }

    // 4 PPで【エンハンス】: 5/5。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 4;
        p1.max_pp = 4;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, UNYIELDING_FIGHTER));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 5); // 2 + 3
        assert_eq!(p1.board[0].life, 5); // 2 + 3
    }
}

/// 《文面:10801110》
#[test]
fn hamsa_gains_five_five_on_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        HAMSA,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    // 1/1 + 2/2（進化）+ 5/5（能力）= 8/8。
    assert_eq!(p1.board[0].atk, 8);
    assert_eq!(p1.board[0].life, 8);
}

/// (card:90004120) は13/13。能力も印刷された性質も無い。
#[test]
fn satans_servant_is_vanilla() {
    let db = common::card_db();
    let def = db.get(CardId::new(SATANS_SERVANT));
    assert_eq!((def.atk, def.life), (13, 13));
    assert!(def.abilities.is_empty(), "no text");
    assert_eq!(def.keywords, Keywords::NONE);
}
