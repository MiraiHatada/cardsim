//! 進化と超進化。

use super::*;
use crate::common;

// (card:10143120) は【覚醒】なら【ファンファーレ】で進化し、進化するとPP最大値を+1。
#[test]
fn ryufu_fanfare_overflow_and_evolved() {
    let db = card_db();

    // 1. PP最大値6: 進化しない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10143120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 3);
        assert_eq!(p1.board[0].life, 3);
        assert_eq!(p1.max_pp, 6);
    }

    // 2. PP最大値7: 5/5に進化し、PP最大値が8になる
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10143120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 5);
        assert_eq!(p1.board[0].life, 5);
        assert_eq!(p1.max_pp, 8);
    }
}

// (card:10941120) は【潜伏】を持ち、【覚醒】なら【ファンファーレ】で進化。
#[test]
fn cave_dragon_fanfare_overflow() {
    let db = card_db();

    // 1. PP最大値6: 進化しない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10941120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 5);
        assert_eq!(p1.board[0].life, 3);
        assert!(p1.board[0].keywords.contains(Keywords::AMBUSH));
    }

    // 2. PP最大値7: 7/5に進化
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10941120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 7);
        assert_eq!(p1.board[0].life, 5);
        assert!(p1.board[0].keywords.contains(Keywords::AMBUSH));
    }
}

// 《文面:10841110》
// 体力が10以下のときは、EPを使わずに進化する。
#[test]
fn gid_evolves_only_at_low_life() {
    let db = card_db();

    // 1. リーダーの体力20: 進化せず、EPも減らない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.life = 20;
        p1.pp = 4;
        p1.max_pp = 4;
        p1.ep = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10841110));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 1);
        assert_eq!(p1.board[0].life, 7);
        assert_eq!(p1.ep, 2);
    }

    // 2. リーダーの体力10: 自身が進化して+2/+2し、出たターンから相手のフォロワーを攻撃できる（【突進】のキーワードは持たない）。EPは減らない。
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.life = 10;
        p1.pp = 4;
        p1.max_pp = 4;
        p1.ep = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10841110));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 3); // 1 + 2
        assert_eq!(p1.board[0].life, 9); // 7 + 2
        assert!(!p1.board[0].keywords.contains(Keywords::RUSH));
        assert!(p1.board[0].keywords.contains(Keywords::WARD));
        assert!(p1.board[0].keywords.contains(Keywords::BANE));
        assert_eq!(p1.ep, 2); // EPは消費しない
    }
}

/// 《文面:11043110》
#[test]
fn robber_evolve_damages_the_chosen_enemy_follower() {
    let db = card_db();
    let mut game = setup(&db, &[OBLIVIATION_ROBBER], 4);
    common::player_mut(&mut game, Seat::Second).board =
        vec![follower(900, common::QUICKBLADER, 1, 5)];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 1);
}

/// 《文面:10544120》
#[test]
fn yuube_evolve_discards_and_raises_the_max_pp() {
    let db = card_db();
    let mut game = setup(&db, &[10544120, common::QUICKBLADER], 3);

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    // 残った手札は(card:10021110) 1枚だけ。
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

    let me = game.player(Seat::First);
    assert!(me.hand.is_empty(), "the chosen hand card is discarded");
    assert_eq!(me.cemetery, 1);
    assert_eq!(me.max_pp, 4, "the max PP rises by 1");
    assert!(
        me.leader_area
            .crests
            .iter()
            .any(|crest| crest.card == CardId::new(YUUBE_CREST)),
        "the crest is gained"
    );
}

// (card:11142110) は【ファンファーレ】と【進化時】にそれぞれPP最大値を+1する。
#[test]
fn dragonwear_craftsman_raises_max_pp_on_fanfare_and_evolve() {
    let db = card_db();
    let mut g = setup(&db, &[], 6);
    play(&db, &mut g, Seat::First, CRAFTSMAN, 6);
    assert_eq!(g.player(Seat::First).max_pp, 7);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).max_pp, 8);
}

// (card:11142120) の【進化時】は相手のフォロワー1枚に2ダメージ。
#[test]
fn zell_mistralreader_deals_2_on_evolve() {
    let db = card_db();
    let mut g = setup(&db, &[], 2);
    enemy_follower(&mut g, 1, 5, Keywords::NONE);
    play(&db, &mut g, Seat::First, ZELL_MISTRAL, 2);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 3);
}
