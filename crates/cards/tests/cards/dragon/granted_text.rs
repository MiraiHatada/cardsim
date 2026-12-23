//! 能力の付与と喪失。

use super::*;
use crate::common;

// (card:10142130) は【超進化時】に味方の他のフォロワー1枚へ【疾走】を与える。
#[test]
fn zell_super_evolve_grants_storm() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 7;
    p1.sep = 1;
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10142130,
        CardKind::Follower,
        3,
        3,
        Keywords::NONE,
        1,
    ));
    p1.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));

    let p1 = game.player(Seat::First);
    // (card:10142130)：3/3 + 3/3 = 6/6
    assert_eq!(p1.board[0].atk, 6);
    assert_eq!(p1.board[0].life, 6);
    // 味方のフォロワーが【疾走】を得た
    assert!(p1.board[1].keywords.contains(Keywords::STORM));
}

// (card:10141120) は【覚醒】なら【ファンファーレ】で【疾走】を持つ。
#[test]
fn trench_greatsword_dragon_overflow() {
    let db = card_db();

    // 1. PP最大値6: 【疾走】を持たない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10141120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(
            !game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::STORM)
        );
    }

    // 2. PP最大値7: 【疾走】を持つ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10141120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::STORM)
        );
    }
}

#[test]
fn flame_sword_grants_a_last_word_that_returns_the_sword() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![follower(400, QUICKBLADER, 1, 1)];
    enemy_follower(&mut game, 9, 20, Keywords::NONE);
    set_hand_and_pp(&mut game, Seat::First, &[FLAME_SWORD], 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Engage { unit: 1 }).unwrap();
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(
        board_ids(&game, Seat::First),
        vec![QUICKBLADER],
        "the sword destroyed itself"
    );
    let u = &game.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (2, 2));
    assert_eq!(u.granted, vec![(CardId::new(FLAME_SWORD), 1)]);

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(board_ids(&game, Seat::First), vec![FLAME_SWORD]);
}

// 与えられたテキストは、手札に戻すと失われる [rule:text.lost-with-abilities]。
#[test]
fn thief_returns_to_hand_without_its_last_word() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![follower(400, THIEF, 1, 1)];
    enemy_follower(&mut game, 9, 20, Keywords::NONE);
    common::player_mut(&mut game, Seat::First).hand.clear();
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    let hand = &game.player(Seat::First).hand;
    assert_eq!(hand.len(), 1);
    assert_eq!(hand[0].card(), CardId::new(THIEF));
    assert!(hand[0].lost_last_words());

    // もう一度プレイしても【ラストワード】は無いまま。
    common::player_mut(&mut game, Seat::First).pp = 1;
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let u = game.player(Seat::First).board.last().unwrap();
    assert!(u.lost_last_words(&db));
    assert!(
        !u.keywords.contains(Keywords::STORM),
        "no leader attack last turn"
    );
}
