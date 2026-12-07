//! 【進化時】と【超進化時】の効果。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_cards::NACHT_SOLDIER;

// (card:10821110)：【ファンファーレ】で(card:90021130) を出し、相手フォロワー全体に3点。
// 【超進化時】は【ファンファーレ】を繰り返す。
#[test]
fn nacht_and_vincent_super_evolve_repeats_fanfare() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.max_pp = 7;
    p1.turns_taken = 7;
    p1.sep = 1;
    p1.hand = vec![common::make_hand_card(1, NACHT_AND_VINCENT)];

    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        5,
        5,
        Keywords::NONE,
        1,
    )];

    // プレイ：(card:90021130) を出し、相手に3ダメージ。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, NACHT_SOLDIER);
    assert_eq!(game.player(Seat::Second).board[0].life, 2);

    // 超進化：【ファンファーレ】を繰り返す（(card:90021130) をもう1体出し、相手フォロワー全体に3ダメージ）。
    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[2].card, NACHT_SOLDIER);
    assert_eq!(game.player(Seat::Second).board.len(), 0); // 2 - 3 < 0で倒れる。
}

// (card:10123130)：【進化時】で(card:90021110) 2体を出し、他の味方フォロワーを+1/+1。
#[test]
fn statium_evolve_summons_knights_and_buffs_other_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board = vec![
        common::make_unit(1, STATIUM, CardKind::Follower, 4, 4, Keywords::NONE, 1),
        common::make_unit(2, QUICKBLADER, CardKind::Follower, 2, 2, Keywords::NONE, 1),
    ];

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 4);
    // 自身は4/4から6/6に進化。
    assert_eq!(p1.board[0].atk, 6);
    assert_eq!(p1.board[0].life, 6);
    // 先にいた味方：2/2が+1/+1されて3/3。
    assert_eq!(p1.board[1].atk, 3);
    assert_eq!(p1.board[1].life, 3);
    // 出た(card:90021110)：1/1が+1/+1されて2/2。
    assert_eq!(p1.board[2].card, CardId::new(KNIGHT));
    assert_eq!(p1.board[2].atk, 2);
    assert_eq!(p1.board[2].life, 2);
    assert_eq!(p1.board[3].card, CardId::new(KNIGHT));
    assert_eq!(p1.board[3].atk, 2);
    assert_eq!(p1.board[3].life, 2);
}

// (card:10421120)：【守護】。【進化時】で(card:10421130) を出す。
#[test]
fn arthur_evolve_summons_mordred() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board = vec![common::make_unit(
        1,
        ARTHUR,
        CardKind::Follower,
        2,
        3,
        Keywords::WARD,
        1,
    )];

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    // 自身は2/3 + 2/2 = 4/5。
    assert_eq!(p1.board[0].card, CardId::new(ARTHUR));
    assert_eq!(p1.board[0].atk, 4);
    assert_eq!(p1.board[0].life, 5);
    assert!(p1.board[0].keywords.contains(Keywords::WARD));

    // (card:10421130)：2/1、【疾走】。
    assert_eq!(p1.board[1].card, CardId::new(MORDRED));
    assert_eq!(p1.board[1].atk, 2);
    assert_eq!(p1.board[1].life, 1);
    assert!(p1.board[1].keywords.contains(Keywords::STORM));
}

// (card:10421130)：【疾走】。【進化時】で(card:10421120) を出す。
#[test]
fn mordred_evolve_summons_arthur() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board = vec![common::make_unit(
        1,
        MORDRED,
        CardKind::Follower,
        2,
        1,
        Keywords::STORM,
        1,
    )];

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    // 自身は2/1 + 2/2 = 4/3。
    assert_eq!(p1.board[0].card, CardId::new(MORDRED));
    assert_eq!(p1.board[0].atk, 4);
    assert_eq!(p1.board[0].life, 3);
    assert!(p1.board[0].keywords.contains(Keywords::STORM));

    // (card:10421120)：2/3、【守護】。
    assert_eq!(p1.board[1].card, CardId::new(ARTHUR));
    assert_eq!(p1.board[1].atk, 2);
    assert_eq!(p1.board[1].life, 3);
    assert!(p1.board[1].keywords.contains(Keywords::WARD));
}

// (card:10122140)：【潜伏】。【進化時】で自身のコピーを出す。
#[test]
fn musasabi_evolve_summons_a_copy() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board = vec![common::make_unit(
        1,
        MUSASABI,
        CardKind::Follower,
        2,
        1,
        Keywords::AMBUSH,
        1,
    )];

    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    // 進化した自身：2/1 + 2/2 = 4/3。
    assert_eq!(p1.board[0].card, CardId::new(MUSASABI));
    assert_eq!(p1.board[0].atk, 4);
    assert_eq!(p1.board[0].life, 3);
    assert!(p1.board[0].keywords.contains(Keywords::AMBUSH));

    // 出たコピー：2/1、【潜伏】。
    assert_eq!(p1.board[1].card, CardId::new(MUSASABI));
    assert_eq!(p1.board[1].atk, 2);
    assert_eq!(p1.board[1].life, 1);
    assert!(p1.board[1].keywords.contains(Keywords::AMBUSH));
}
