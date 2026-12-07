//! 【ラストワード】。

use super::*;
use crate::common;

// (card:10641120) は【エンハンス_6】で自身のコピー2枚を出し、【ラストワード】でリーダーを1回復。
#[test]
fn ripe_fish_enhance_and_last_words() {
    let db = card_db();

    // 1. 2 PPで【エンハンス】なし
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, RIPE_FISH));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.player(Seat::First).board.len(), 1);
    }

    // 2. 6 PPで【エンハンス】: 自身のコピー2枚を出す
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 6;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, RIPE_FISH));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        for u in &p1.board {
            assert_eq!(u.card, CardId::new(RIPE_FISH));
        }
    }

    // 3. 【ラストワード】でリーダーを1回復
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.life = 15;
        p1.board.clear();
        p1.board.push(common::make_unit(
            1,
            RIPE_FISH,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            0,
        ));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            2,
            FIRE_LIZARD,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            1,
        ));

        game.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .unwrap();

        assert_eq!(game.player(Seat::First).life, 16);
    }
}

// (card:10141110) は【守護】を持ち、【ラストワード】で(card:90041120) を出す。
#[test]
fn sea_of_clouds_dragon_rider_last_words() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.clear();
    p1.board.push(common::make_unit(
        1,
        10141110,
        CardKind::Follower,
        6,
        6,
        Keywords::WARD,
        0,
    ));

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        6,
        6,
        Keywords::NONE,
        1,
    ));

    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].card, WINGED_DRAGON);
}

// 《文面:10841120》
#[test]
fn sand_dust_treasure_keeper_last_words() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.board.clear();
    p1.hand.clear();
    // 前のターンからいるので攻撃できる
    p1.board.push(common::make_unit(
        1,
        SAND_DUST,
        CardKind::Follower,
        7,
        11,
        Keywords::WARD,
        0,
    ));
    let deck_before = p1.deck.len();

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board.clear();
    p2.board.push(common::make_unit(
        2,
        FIRE_LIZARD,
        CardKind::Follower,
        11,
        11,
        Keywords::NONE,
        1,
    ));

    // 11/11のフォロワーを攻撃し、2枚とも破壊
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 0);
    assert_eq!(p1.hand.len(), 3); // 【ラストワード】で3枚引く
    assert_eq!(p1.deck.len(), deck_before - 3);
}

/// 《文面:11041110》
///
/// 【突進】を持ち、破壊されると(card:90001210) が手札に加わる。
#[test]
fn marauder_has_rush_and_adds_a_clue_when_it_dies() {
    let db = card_db();
    let mut game = setup(&db, &[OBLIVIATION_MARAUDER], 1);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        game.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::RUSH)
    );

    // 1/1の相手と相打ちになる。
    let mut game = setup(&db, &[], 1);
    common::player_mut(&mut game, Seat::First).board =
        vec![follower(10, OBLIVIATION_MARAUDER, 1, 1)];
    common::player_mut(&mut game, Seat::Second).board = vec![follower(20, QUICKBLADER, 1, 1)];
    attack(&db, &mut game, 0, Target::Follower(0));

    assert_eq!(hand_ids(&game, Seat::First), vec![CLUE]);
}
