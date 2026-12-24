//! カードを場に出す。

use super::*;
use crate::common;

// (card:10941310) は(card:90041110) を出し、【エンハンス_3】で相手のフォロワー1枚に3ダメージ。
#[test]
fn young_dragon_tantrum_enhance() {
    let db = card_db();

    // 1. 1 PPで【エンハンス】なし
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 1;
        p1.max_pp = 1;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10941310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].card, BABY_FIREDRAKE);
        assert_eq!(game.player(Seat::Second).board[0].life, 5);
    }

    // 2. 3 PPで【エンハンス】
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 3;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10941310));

        let p2 = common::player_mut(&mut game, Seat::Second);
        p2.board.clear();
        p2.board.push(common::make_unit(
            20,
            FIRE_LIZARD,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        ));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].card, BABY_FIREDRAKE);
        assert_eq!(game.player(Seat::Second).board[0].life, 2); // 5 - 3
    }
}

// (card:10141140) は【ファンファーレ】と【進化時】で(card:90041110) を出す。
#[test]
fn dragon_breeder_fanfare_and_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 2;
    p1.max_pp = 2;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10141140));

    // プレイで(card:90041110) を出す
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[0].card, CardId::new(10141140));
    assert_eq!(p1.board[1].card, BABY_FIREDRAKE);

    // 進化でもう1枚出す
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[0].atk, 3); // 1 + 2
    assert_eq!(p1.board[0].life, 3); // 1 + 2
    assert_eq!(p1.board[2].card, BABY_FIREDRAKE);
}

// (card:10741110) は【突進】を持ち、【エンハンス_4】で自身のコピー2枚を出す。
#[test]
fn herald_dragonewt_enhances_into_copies() {
    let db = card_db();

    // 1. 2 PPで【エンハンス】なし
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 2;
        p1.max_pp = 2;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10741110));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
    }

    // 2. 4 PPで【エンハンス】
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 4;
        p1.max_pp = 4;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10741110));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        for u in &p1.board {
            assert_eq!(u.card, CardId::new(10741110));
            assert!(u.keywords.contains(Keywords::RUSH));
        }
    }
}

// (card:10242120) は【ファンファーレ】で(card:90041130) 2枚、【進化時】で1枚を出す。
#[test]
fn veteran_merman_fanfare_and_evolve() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 5;
    p1.max_pp = 5;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10242120));

    // プレイで(card:90041130) 2枚
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[0].card, CardId::new(10242120));
    assert_eq!(p1.board[1].card, ORCA);
    assert_eq!(p1.board[2].card, ORCA);

    // 進化で(card:90041130) 1枚
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 4);
    assert_eq!(p1.board[3].card, ORCA);
}

// (card:10143130) は【守護】を持ち、【ファンファーレ】で(card:90041120) を出す。
#[test]
fn zahar_fanfare_summons_winged_dragon() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10143130));

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    // (card:10143130)：3/3、【守護】
    assert_eq!(p1.board[0].card, CardId::new(10143130));
    assert_eq!(p1.board[0].atk, 3);
    assert_eq!(p1.board[0].life, 3);
    assert!(p1.board[0].keywords.contains(Keywords::WARD));

    // (card:90041120)：5/5
    assert_eq!(p1.board[1].card, WINGED_DRAGON);
    assert_eq!(p1.board[1].atk, 5);
    assert_eq!(p1.board[1].life, 5);
}

// 《文面:10042120》
#[test]
fn roaring_dragonewt_enhance() {
    let db = card_db();

    // 1. 5 PP: 【エンハンス】なしで(card:90041120) は出ない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 5;
        p1.max_pp = 5;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10042120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].atk, 5);
    }

    // 2. 7 PP: 【エンハンス】で(card:90041120) を出す
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 7;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10042120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.pp, 0);
        assert_eq!(p1.board.len(), 2);
        assert_eq!(p1.board[1].card, WINGED_DRAGON);
        assert_eq!(p1.board[1].atk, 5);
        assert_eq!(p1.board[1].life, 5);
    }
}

// (card:10144130) は(card:90044110) と(card:90044120) を出し、超進化で【疾走】と【バリア】を与える。
#[test]
fn dragon_man_romance_garyu_summons_and_grants() {
    let db = common::card_db();
    let mut g = setup(&db, &[GARYU], 8);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        me.board.iter().map(|u| u.card.raw()).collect::<Vec<u32>>(),
        vec![GARYU, HAIDOU_GOLD, HAIDOU_SILVER]
    );
    assert!(
        me.board[1].keywords.contains(Keywords::WARD),
        "the summoned gold dragon has ward"
    );

    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.board[1].keywords.contains(Keywords::STORM),
        "gold dragons have storm"
    );
    assert!(
        me.board[2].keywords.contains(Keywords::BARRIER),
        "silver dragons have barrier"
    );
}

// (card:10342120) は【覚醒】なら(card:90041130) 2枚、そうでなければ1枚。
#[test]
fn ocean_rider_summons_one_or_two_orcas() {
    let db = card_db();
    for (pp, orcas) in [(3u8, 1usize), (7, 2)] {
        let mut game = common::init_game(&db);
        play(&db, &mut game, Seat::First, OCEAN_RIDER, pp);
        let board = &game.player(Seat::First).board;
        let summoned = board.iter().filter(|u| u.card == ORCA).count();
        assert_eq!(summoned, orcas, "max PP {pp}");
    }
}

// (card:10842110) は【ファンファーレ】で自身のコピーを出し、ターン終了時に(card:90041130) を手札に加える。
#[test]
fn leaf_and_roro_copy_and_turn_end_orcas() {
    let db = card_db();
    let mut game = common::init_game(&db);
    play(&db, &mut game, Seat::First, LEAF_RORO, 5);
    assert_eq!(game.player(Seat::First).board.len(), 2);
    let hand_before = game.player(Seat::First).hand.len();
    game.step(&db, Action::EndTurn).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.hand.len(), hand_before + 2);
    assert_eq!(me.hand.iter().filter(|h| h.card() == ORCA).count(), 2);
}

/// 《文面:11042110》
///
/// 2枚を選んで破壊し、(card:90001210) を2枚手札に加える。
#[test]
fn carrier_destroys_two_chosen_followers_and_adds_two_clues() {
    let db = card_db();
    let mut game = setup(&db, &[OBLIVIATION_CARRIER], 7);
    common::player_mut(&mut game, Seat::Second).board = vec![
        follower(900, common::QUICKBLADER, 1, 2),
        follower(901, common::QUICKBLADER, 1, 2),
        follower(902, common::QUICKBLADER, 1, 2),
    ];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    game.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();

    let board = &game.player(Seat::Second).board;
    assert_eq!(board.len(), 1);
    assert_eq!(
        board[0].id,
        follower(902, common::QUICKBLADER, 1, 2).id,
        "the unchosen one stays"
    );
    assert_eq!(hand_ids(&game, Seat::First), vec![CLUE, CLUE]);
}

// (card:11141120) は(card:90041130) を2枚出し、進化時は海洋フォロワーすべてを+0/+2する。
#[test]
fn mermaid_summons_two_orcas_and_buffs_marine_followers() {
    let db = card_db();
    let mut g = setup(&db, &[], 4);
    play(&db, &mut g, Seat::First, MERMAID, 4);
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![MERMAID, ORCA.raw(), ORCA.raw()]
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let stats: Vec<(i32, i32)> = g
        .player(Seat::First)
        .board
        .iter()
        .map(|u| (u.atk, u.life))
        .collect();
    assert_eq!(stats, vec![(3, 3), (2, 4), (2, 4)]);
}

// (card:11143110) は【覚醒】のときだけ(card:90001140) を出す。
#[test]
fn eyfa_mistralrider_summons_a_wild_snowman_only_in_overflow() {
    let db = card_db();
    for (pp, expected) in [(6, vec![EYFA]), (7, vec![EYFA, WILD_SNOWMAN])] {
        let mut g = setup(&db, &[], pp);
        play(&db, &mut g, Seat::First, EYFA, pp);
        assert_eq!(board_ids(&g, Seat::First), expected, "max PP {pp}");
        assert!(
            g.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::RUSH)
        );
    }
}

// (card:11144120) は(card:11144122) を出し、【覚醒】なら2枚。進化時はさらに1枚。
#[test]
fn filene_whitefrost_summons_one_crystal_or_two_in_overflow() {
    let db = card_db();
    for (pp, crystals) in [(6, 1), (7, 2)] {
        let mut g = setup(&db, &[], pp);
        play(&db, &mut g, Seat::First, FILENE_WHITEFROST, pp);
        let mut expected = vec![FILENE_WHITEFROST];
        expected.resize(1 + crystals, FILENE_CRYSTAL);
        assert_eq!(board_ids(&g, Seat::First), expected, "max PP {pp}");
        g.step(&db, Action::Evolve { unit: 0 }).unwrap();
        expected.push(FILENE_CRYSTAL);
        assert_eq!(board_ids(&g, Seat::First), expected, "max PP {pp}");
    }
}
