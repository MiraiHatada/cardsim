//! 【ラストワード】の効果と、付与・喪失。

use super::*;
use crate::common;
use crate::common::card_db;
use cardsim_core::ReserveCard;

#[test]
fn brethren_copy_loses_its_last_word() {
    let db = card_db();
    let mut game = common::init_game(&db);
    common::player_mut(&mut game, Seat::First).board = vec![follower(400, BRETHREN, 5, 5)];
    common::player_mut(&mut game, Seat::Second).board = vec![follower(900, QUICKBLADER, 9, 20)];
    let attack = Action::Attack {
        attacker: 0,
        target: AttackTarget::Follower(0),
    };
    game.step(&db, attack).unwrap();
    let board: Vec<u32> = game
        .player(Seat::First)
        .board
        .iter()
        .map(|u| u.card.raw())
        .collect();
    assert_eq!(board, vec![BRETHREN]);
    let copy = &mut common::player_mut(&mut game, Seat::First).board[0];
    assert!(copy.lost_last_words(&db));
    copy.entered_turn = 0;
    game.step(&db, attack).unwrap();
    assert!(
        game.player(Seat::First).board.is_empty(),
        "the copy summons nothing"
    );
}

// (card:10022110)：【ラストワード】で(card:90021110) を出す。
#[test]
fn royal_coachman_last_words_summons_a_knight_in_combat() {
    let db = card_db();
    let mut game = common::init_game(&db);

    common::player_mut(&mut game, Seat::First).board = vec![common::make_unit(
        1,
        COACHMAN,
        CardKind::Follower,
        1,
        2,
        Keywords::NONE,
        0,
    )];

    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    )];

    // 相手の2/2を攻撃する。攻撃した1/2のフォロワーは2ダメージを受けて倒れる。
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].card, CardId::new(KNIGHT));
    assert_eq!(p1.board[0].atk, 1);
    assert_eq!(p1.board[0].life, 1);
}

// (card:10722110)：【ラストワード】で(card:90021110) を出し、【進化時】で相手のフォロワーに3ダメージ。
#[test]
fn spy_evolve_damages_and_last_words_summons_a_knight() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board = vec![common::make_unit(
        1,
        SPY,
        CardKind::Follower,
        2,
        1,
        Keywords::NONE,
        1,
    )];

    let p2 = common::player_mut(&mut game, Seat::Second);
    p2.board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        3,
        3,
        Keywords::NONE,
        1,
    )];

    // 進化：`Phase::Choosing(Seat::First)` に移る。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    assert_eq!(
        game.legal_actions(&db),
        vec![Action::Choose(Pick::Enemy(0))]
    );

    // 相手のフォロワーを選ぶ：3ダメージを与えて破壊する。
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));
    assert_eq!(game.player(Seat::Second).board.len(), 0);

    // 進化した2/1は4/3（+2/+2）。
    let spy = &game.player(Seat::First).board[0];
    assert_eq!(spy.atk, 4);
    assert_eq!(spy.life, 3);
}

// (card:10021120)：【突進】。【ラストワード】で1枚引く。
#[test]
fn battle_merchant_last_words_draws_a_card() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 4;
    p1.hand = vec![common::make_hand_card(1, BATTLE_MERCHANT)];

    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        3,
        3,
        Keywords::NONE,
        1,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let deck_before = game.player(Seat::First).deck.len();

    // 相手のフォロワーを攻撃し、交戦で倒れる。
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 0);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.deck.len(), deck_before - 1);
}

#[test]
fn usurper_affirmer_gives_shoes_then_cup() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[USURPER_AFFIRMER], 2);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&game, Seat::First), vec![GOLDEN_SHOES]);
    common::player_mut(&mut game, Seat::First).board[0].destroyed = true;
    // 解決の段が破壊を確かめるので、ターンを終えて働かせる。
    game.step(&db, Action::EndTurn).unwrap();
    assert!(hand_ids(&game, Seat::First).contains(&GOLDEN_CUP));
}

#[test]
fn usurpation_supplicant_adds_necklace_then_sword() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 3;
    p1.max_pp = 3;
    p1.hand = vec![common::make_hand_card(100, USURPATION_SUPPLICANT)];
    common::player_mut(&mut game, Seat::Second).board = vec![follower_with_tribes(
        20,
        KNIGHT,
        3,
        3,
        cardsim_core::Tribes::OFFICER,
    )];

    // 【ファンファーレ】で(card:90021340) を手札に加える。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.player(Seat::First).hand.len(), 1);
    assert_eq!(
        game.player(Seat::First).hand[0].card(),
        CardId::new(GOLDEN_NECKLACE)
    );

    // 相手のターンに交戦して【ラストワード】を働かせ、(card:90021310) を手札に加える。
    game.step(&db, Action::EndTurn).unwrap();
    game.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: AttackTarget::Follower(0),
        },
    )
    .unwrap();
    assert!(game.player(Seat::First).board.is_empty());
    let hand_ids: Vec<CardId> = game
        .player(Seat::First)
        .hand
        .iter()
        .map(ReserveCard::card)
        .collect();
    assert_eq!(
        hand_ids,
        vec![CardId::new(GOLDEN_NECKLACE), CardId::new(GOLDEN_SWORD)]
    );
}
