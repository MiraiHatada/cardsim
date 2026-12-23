//! 攻撃力と体力の強化。

use super::*;
use crate::common;

// (card:10142140) は【ファンファーレ】で味方の他のフォロワー1枚を+2/+2。【覚醒】なら+3/+3。
#[test]
fn marion_fanfare_buff() {
    let db = card_db();

    // 1. PP最大値6: +2/+2
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 4;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10142140));
        p1.board.clear();
        p1.board.push(common::make_unit(
            10,
            FIRE_LIZARD,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 4);
        assert_eq!(p1.board[0].life, 4);
    }

    // 2. PP最大値7: +3/+3
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 4;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10142140));
        p1.board.clear();
        p1.board.push(common::make_unit(
            10,
            FIRE_LIZARD,
            CardKind::Follower,
            2,
            2,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board[0].atk, 5);
        assert_eq!(p1.board[0].life, 5);
    }
}

// 《文面:10741120》
#[test]
fn carry_wyvern_fanfare_and_hand_buff() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.board.clear();
    // 盤面の味方: 2/2のフォロワー
    p1.board.push(common::make_unit(
        1,
        FIRE_LIZARD,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    p1.hand.clear();
    // 手札0: (card:10741120)
    p1.hand.push(common::make_hand_card(10, 10741120));
    // 手札1: 別のフォロワー（(card:10041110) 2/2）
    p1.hand.push(common::make_hand_card(11, FIRE_LIZARD));

    // (card:10741120) をプレイ。【ファンファーレ】で盤面の味方のフォロワーを+2/+2。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    assert_eq!(game.legal_actions(&db), vec![Action::Choose(Pick::Ally(0))]);
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    // 味方のフォロワーが4/4になる
    assert_eq!(game.player(Seat::First).board[0].atk, 4);
    assert_eq!(game.player(Seat::First).board[0].life, 4);

    // 盤面のユニット1の(card:10741120) を進化。手札のフォロワーを+2/+2。
    game.step(&db, Action::Evolve { unit: 1 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    assert_eq!(game.legal_actions(&db), vec![Action::Choose(Pick::Hand(0))]);
    game.step(&db, Action::Choose(Pick::Hand(0))).unwrap();

    // 強化したフォロワーを手札からプレイ（コスト2。残りPPは6 - 4 = 2）。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    if game.phase == Phase::Choosing(Seat::First) {
        // (card:10041110) の【ファンファーレ】は相手に選べるフォロワーが無いので何もしない
    }

    // 出したフォロワーは手札で受けた+2/+2を保ち、2/2から4/4。
    let played = &game.player(Seat::First).board[2];
    assert_eq!(played.atk, 4);
    assert_eq!(played.life, 4);
}

// (card:10343110) は【ファンファーレ】で両方の盤面のフォロワーに3ダメージ。
// 体力3以下でターン終了すると、手札にいるドラゴン・フォロワーを+1/+1。
#[test]
fn contempt_unifier_damages_all_and_buffs_the_hand_at_turn_end() {
    let db = common::card_db();

    let mut g = setup(&db, &[10343110], 6);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[0].life, 4, "3 damage to 7 life");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        6,
        "all followers on board"
    );

    // 《文面:10343110》
    // 体力3以下でターン終了すると、手札にいるドラゴン・フォロワーが+1/+1。ドラゴンのスペルは変わらない。
    let mut g = setup(&db, &[PHILRAIN, KNIGHT, 90044310], 0);
    let mut unifier = unit(&db, 600, 10343110);
    unifier.life = 3;
    common::player_mut(&mut g, Seat::First).board = vec![unifier];
    g.step(&db, Action::EndTurn).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        (me.hand[0].state().atk_mod, me.hand[0].state().life_mod),
        (1, 1),
        "dragon card"
    );
    assert_eq!(
        (me.hand[1].state().atk_mod, me.hand[1].state().life_mod),
        (0, 0),
        "sword card unchanged"
    );
    assert_eq!(
        (me.hand[2].state().atk_mod, me.hand[2].state().life_mod),
        (0, 0),
        "dragon spell unchanged (follower only)"
    );

    // 体力4: 働かない。
    let mut g = setup(&db, &[PHILRAIN], 0);
    let mut unifier = unit(&db, 600, 10343110);
    unifier.life = 4;
    common::player_mut(&mut g, Seat::First).board = vec![unifier];
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).hand[0].state().atk_mod, 0);
}

// (card:10441120) のターン終了時は、超進化したフォロワー1枚だけを+1/+1。
#[test]
fn marippe_buffs_a_super_evolved_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let mut evolved = follower(2, QUICKBLADER, 1, 5);
    evolved.evolution = cardsim_core::Evolution::SuperEvolved;
    common::player_mut(&mut game, Seat::First).board = vec![
        follower(1, MARIPPE, 1, 5),
        evolved,
        follower(3, QUICKBLADER, 1, 5),
    ];
    game.step(&db, Action::EndTurn).unwrap();
    let stats: Vec<(i32, i32)> = game
        .player(Seat::First)
        .board
        .iter()
        .map(|u| (u.atk, u.life))
        .collect();
    assert_eq!(stats, vec![(1, 5), (2, 6), (1, 5)]);
}
