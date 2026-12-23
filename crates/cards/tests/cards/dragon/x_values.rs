//! Xを使うカード。

use super::*;
use crate::common;

// Xはダメージを与える前に1回だけ数える [rule:damage.x-board-count]。
#[test]
fn prominence_roar_deals_follower_count_to_each_follower_and_ignores_amulets() {
    let db = card_db();

    // 味方のフォロワー2枚とアミュレット1枚、相手のフォロワー3枚。X = 5。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, PROMINENCE_ROAR)];
    p1.board = vec![
        common::make_unit_with_tribes(
            10,
            KNIGHT,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            11,
            KNIGHT,
            CardKind::Follower,
            2,
            7,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit(
            12,
            DISDAIN_NATION,
            CardKind::Amulet,
            0,
            0,
            Keywords::NONE,
            0,
        ),
    ];
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            1,
            1,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            21,
            KNIGHT,
            CardKind::Follower,
            2,
            6,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            22,
            KNIGHT,
            CardKind::Follower,
            3,
            8,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    // 味方の1/1は破壊され、2/7は5ダメージで体力2。アミュレットは残る。
    let b1 = &game.player(Seat::First).board;
    assert_eq!(b1.len(), 2);
    assert_eq!((b1[0].id.0, b1[0].life), (test_id(11).0, 2));
    assert_eq!(b1[1].id.0, test_id(12).0);

    // 相手の1/1は破壊され、2/6は体力1、3/8は体力3。
    let b2 = &game.player(Seat::Second).board;
    assert_eq!(b2.len(), 2);
    assert_eq!((b2[0].id.0, b2[0].life), (test_id(21).0, 1));
    assert_eq!((b2[1].id.0, b2[1].life), (test_id(22).0, 3));

    // フォロワーが1枚だけなら1ダメージ。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, PROMINENCE_ROAR)];
    p1.board.clear();
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        2,
        4,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 3);
}

#[test]
fn nami_dansai_draws_follower_and_deals_its_cost_or_zero_when_none() {
    let db = card_db();

    // 山札のフォロワーはコスト4の(card:10001130) だけ。引いて4ダメージ。
    let mut game = common::init_game(&db);
    let deck = vec![
        common::deck_card(&mut game, GOLIATH),
        common::deck_card(&mut game, PROMINENCE_ROAR),
    ];
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, NAMI_DANSAI)];
    p1.deck = deck.into();
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        3,
        6,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(GOLIATH));
    assert_eq!(common::deck_ids(&p1.deck), vec![PROMINENCE_ROAR]);
    assert_eq!(game.player(Seat::Second).board[0].life, 2);

    // デッキにフォロワーが無ければ何も引かず、0ダメージを与えて【バリア】をはがす [rule:damage.x-drawn-cost]。
    let mut game = common::init_game(&db);
    let deck = vec![common::deck_card(&mut game, PROMINENCE_ROAR)];
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = vec![common::make_hand_card(100, NAMI_DANSAI)];
    p1.deck = deck.into();
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        3,
        6,
        Keywords::BARRIER,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(game.player(Seat::First).hand.is_empty());
    assert_eq!(game.player(Seat::First).deck.len(), 1);
    let opp = game.player(Seat::Second);
    assert!(
        !opp.board[0].keywords.contains(Keywords::BARRIER),
        "0 damage takes the barrier"
    );
    assert_eq!(opp.board[0].life, 6);

    // 手札が上限でも、引いたフォロワーは燃えてXに数える。
    let mut game = common::init_game(&db);
    let deck = vec![common::deck_card(&mut game, GOLIATH)];
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 10;
    p1.max_pp = 10;
    p1.hand = (0..=MAX_HAND as u32)
        .map(|i| common::make_hand_card(100 + i, NAMI_DANSAI))
        .collect();
    p1.deck = deck.into();
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit_with_tribes(
        20,
        KNIGHT,
        CardKind::Follower,
        3,
        6,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), MAX_HAND);
    assert!(
        game.player(Seat::First).banished.is_empty(),
        "the burned card is not banished"
    );
    assert_eq!(
        game.player(Seat::First).cards_sent_to_cemetery,
        2,
        "the spell and the burned card"
    );
    assert_eq!(game.player(Seat::Second).board[0].life, 2);
}
