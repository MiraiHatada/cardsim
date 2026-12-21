//! 体力・攻撃力を条件にする対象。

use super::*;
use crate::common;
use crate::common::card_db;
use crate::common::test_id;
use cardsim_cards::ABOMINATION;

#[test]
fn cat_navy_destroys_only_life_one_enemies() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 8;
    p1.max_pp = 8;
    p1.hand = vec![common::make_hand_card(100, CAT_NAVY)];
    p1.board = vec![common::make_unit_with_tribes(
        10,
        KNIGHT,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        0,
        cardsim_core::Tribes::OFFICER,
    )];

    // 今の体力が1のフォロワーを破壊する。
    // ダメージで最大体力3から1になったものも含む [rule:cond.life-current]。
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            3,
            1,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        {
            let mut damaged = follower_with_tribes(21, KNIGHT, 4, 1, cardsim_core::Tribes::OFFICER);
            damaged.max_life = 3;
            damaged
        },
        common::make_unit_with_tribes(
            22,
            KNIGHT,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let opp_ids: Vec<u32> = game
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.id.0)
        .collect();
    assert_eq!(opp_ids, vec![test_id(22).0]);

    let ally_board = &game.player(Seat::First).board;
    assert_eq!(ally_board.len(), 2);
    assert_eq!(ally_board[0].id.0, test_id(10).0);
    assert_eq!(ally_board[1].card, CardId::new(CAT_NAVY));
    assert!(ally_board[1].keywords.contains(Keywords::STORM));
}

#[test]
fn relive_relife_kills_max_atk_enemy_and_enhance_summons_three_abominations() {
    let db = card_db();

    // 基本（4 PP）：-10/-10で攻撃力最大の相手を倒す。トークンは出ない。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 4;
    p1.hand = vec![common::make_hand_card(100, RELIVE_RELIFE)];
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            3,
            5,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            21,
            KNIGHT,
            CardKind::Follower,
            8,
            9,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp_board = &game.player(Seat::Second).board;
    assert_eq!(opp_board.len(), 1);
    assert_eq!(opp_board[0].id.0, test_id(20).0);
    assert!(game.player(Seat::First).board.is_empty());

    // 【エンハンス_6】（6 PP）：攻撃力最大の相手を倒し、(card:90022110)（4/1、【突進】）3体を出す。
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.hand = vec![common::make_hand_card(100, RELIVE_RELIFE)];
    common::player_mut(&mut game, Seat::Second).board = vec![
        common::make_unit_with_tribes(
            20,
            KNIGHT,
            CardKind::Follower,
            2,
            4,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
        common::make_unit_with_tribes(
            21,
            KNIGHT,
            CardKind::Follower,
            6,
            10,
            Keywords::NONE,
            0,
            cardsim_core::Tribes::OFFICER,
        ),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp_board = &game.player(Seat::Second).board;
    assert_eq!(opp_board.len(), 1);
    assert_eq!(opp_board[0].id.0, test_id(20).0);

    let ally_board = &game.player(Seat::First).board;
    assert_eq!(ally_board.len(), 3);
    for u in ally_board {
        assert_eq!(u.card, ABOMINATION);
        assert_eq!((u.atk, u.life), (4, 1));
        assert!(u.keywords.contains(Keywords::RUSH));
    }
}
