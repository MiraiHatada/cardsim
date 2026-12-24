//! カードを場に出す効果。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::{Action, CardId, CardKind, Keywords, Seat};

/// 《文面:10702110》
#[test]
fn gods_reporter_summons_two_and_draws_on_last_words() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 7;
    p1.sep = 1;
    p1.hand.clear();
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10702110,
        CardKind::Follower,
        3,
        2,
        Keywords::NONE,
        0,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        10,
        10041110,
        CardKind::Follower,
        6,
        6,
        Keywords::NONE,
        1,
    ));

    // 超進化: (card:10702110) 2枚を場に出す。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    // 進化した1体: 3/2 + 3/3 = 6/5。
    assert_eq!(p1.board[0].atk, 6);
    assert_eq!(p1.board[0].life, 5);
    assert_eq!(p1.board[1].card, CardId::new(10702110));
    assert_eq!(p1.board[2].card, CardId::new(10702110));

    // 出した3/2は出たターンに攻撃できない。
    // 次の自分のターンに6/6を攻撃して破壊され、【ラストワード】で1枚引く（超進化した6/5は自分のターンにダメージを受けない [rule:evolve.super-no-damage]）。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    let p1 = game.player(Seat::First);
    let deck_len = p1.deck.len();
    let hand_len = p1.hand.len();
    game.step(
        &db,
        Action::Attack {
            attacker: 1,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.hand.len(), hand_len + 1);
    assert_eq!(p1.deck.len(), deck_len - 1);
}

/// 《文面:10101310》
#[test]
fn goblin_raid_summons_five_goblins() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.max_pp = 5;
    p1.board.clear();
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10101310));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 5);
    for u in &p1.board {
        assert_eq!(u.card, GOBLIN);
        assert_eq!(u.atk, 1);
        assert_eq!(u.life, 2);
    }
}

/// 《文面:11102110》
#[test]
fn rosso_brings_two_reindeer_and_shields_another_follower() {
    let db = card_db();
    let mut g = setup(&db, &[11102110], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &g.player(Seat::First).board;
    assert_eq!(board.len(), 3);
    for u in &board[1..] {
        assert_eq!((u.card.raw(), u.atk, u.life), (11161120, 2, 4));
        assert!(u.keywords.contains(Keywords::RUSH));
    }

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert!(
        !g.legal_actions(&db)
            .contains(&Action::Choose(cardsim_core::Pick::Ally(0)))
    );
    g.step(&db, Action::Choose(cardsim_core::Pick::Ally(2)))
        .unwrap();
    let board = &g.player(Seat::First).board;
    assert!(board[2].keywords.contains(Keywords::BARRIER));
    assert!(!board[1].keywords.contains(Keywords::BARRIER));
}
