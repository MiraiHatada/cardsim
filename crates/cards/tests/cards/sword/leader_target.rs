//! 相手の場のフォロワーと相手のリーダーのどちらかを対象にする効果。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:90021310》
#[test]
fn golden_sword_can_pick_leader_or_follower() {
    let db = card_db();

    // 1. 相手の場に【守護】のフォロワーがいても、相手のリーダーを選べる。
    let mut game = hand_game(&db, &[GOLDEN_SWORD], 1);
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        2,
        2,
        Keywords::WARD,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    let legal = game.legal_actions(&db);
    assert_eq!(
        legal
            .iter()
            .filter(|&&a| a == Action::Choose(Pick::EnemyLeader))
            .count(),
        1
    );
    assert!(legal.contains(&Action::Choose(Pick::Enemy(0))));

    game.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));
    assert_eq!(game.player(Seat::Second).life, 19);
    assert_eq!(game.player(Seat::Second).board[0].life, 2);

    // 2. 相手のフォロワーを選ぶ。
    let mut game = hand_game(&db, &[GOLDEN_SWORD], 1);
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.player(Seat::Second).life, 20);
    assert_eq!(game.player(Seat::Second).board[0].life, 1);
}

#[test]
fn stealth_and_aura_followers_are_not_offered_but_the_leader_is() {
    let db = card_db();
    let mut game = hand_game(&db, &[GOLDEN_SWORD], 1);
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            2,
            2,
            Keywords::AMBUSH,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            21,
            KNIGHT,
            CardKind::Follower,
            2,
            2,
            Keywords::AURA,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    // 相手のリーダーは候補になるので、(card:90021310) はプレイできる。
    assert!(game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));

    let legal = game.legal_actions(&db);
    assert_eq!(legal, vec![Action::Choose(Pick::EnemyLeader)]);

    game.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();
    assert_eq!(game.player(Seat::Second).life, 19);
}

#[test]
fn tentacle_bite_damages_leader_or_follower() {
    let db = card_db();

    // 相手のリーダーを選ぶ：相手プレイヤーに5ダメージ、自分のリーダーは体力の減った状態から5回復。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 12;
    p1.pp = 7;
    p1.max_pp = 7;
    p1.hand = vec![common::make_hand_card(100, TENTACLE_BITE)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let legal = game.legal_actions(&db);
    assert_eq!(legal, vec![Action::Choose(Pick::EnemyLeader)]);
    game.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();

    assert_eq!(game.player(Seat::Second).life, 15);
    assert_eq!(game.player(Seat::First).life, 17);

    // 相手のフォロワーを選ぶ：5ダメージで倒れ、自分のリーダーは5回復。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.life = 14;
    p1.pp = 7;
    p1.max_pp = 7;
    p1.hand = vec![common::make_hand_card(100, TENTACLE_BITE)];
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        4,
        5,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let legal = game.legal_actions(&db);
    assert_eq!(
        legal
            .iter()
            .filter(|&&a| a == Action::Choose(Pick::EnemyLeader))
            .count(),
        1
    );
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert!(game.player(Seat::Second).board.is_empty());
    assert_eq!(game.player(Seat::Second).life, 20);
    assert_eq!(game.player(Seat::First).life, 19);
}

#[test]
fn shoes_need_a_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board.clear();
    put_in_hand(&mut game, Seat::First, &[GOLDEN_SHOES], 3);
    assert!(!game.legal_actions(&db).contains(&Action::Play { hand: 0 }));
}
