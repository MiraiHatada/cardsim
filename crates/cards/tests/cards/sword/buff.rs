//! フォロワーのステータスを上げる効果と、上がる条件。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10621110)：【エンハンス_3】で+1/+1、【突進】。
#[test]
fn brave_soldier_enhance_buffs_only_at_three_pp() {
    let db = card_db();

    // 1. 2 PPでは適用しない。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[VALIANT_SOLDIER], 2);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.pp, 0);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].atk, 2);
        assert_eq!(p1.board[0].life, 2);
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
    }

    // 2. 3 PPでは適用する。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[VALIANT_SOLDIER], 3);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.pp, 0);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].atk, 3); // 攻撃力2 + 1 = 3。
        assert_eq!(p1.board[0].life, 3); // 体力2 + 1 = 3。
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
    }
}

// (card:10622110)：【エンハンス_4】で+2/+2、【守護】。【進化時】で相手のフォロワーに3ダメージ。
#[test]
fn loyal_guardsman_enhance_buffs_and_evolve_damages() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 4;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand = vec![common::make_hand_card(1, LOYAL_GUARDSMAN)];

    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        2,
        DRAGON_FOLLOWER,
        CardKind::Follower,
        3,
        5,
        Keywords::NONE,
        1,
    )];

    // 4 PPでプレイ：強化されて5/5。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let u = &game.player(Seat::First).board[0];
    assert_eq!(u.atk, 5);
    assert_eq!(u.life, 5);
    assert!(u.keywords.contains(Keywords::WARD));

    // 進化：相手のフォロワーに3ダメージ。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    assert_eq!(game.player(Seat::Second).board[0].life, 2); // 5 - 3 = 2。
    assert_eq!(game.player(Seat::First).board[0].atk, 7); // 5 + 2 = 7。
}

// (card:10922120)：【ファンファーレ】で(card:90021120) 2体を出し、強化すると2体と自身に+3/+0と【突進】を与える。
#[test]
fn ferocious_commander_enhance_buffs_itself_and_the_knights() {
    let db = card_db();

    // 1. 5 PPでは強化しない。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[FEROCIOUS_COMMANDER], 5);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        // 自身：4/4、【突進】なし。
        assert_eq!(p1.board[0].atk, 4);
        assert_eq!(p1.board[0].life, 4);
        assert!(!p1.board[0].keywords.contains(Keywords::RUSH));
        // 出た(card:90021120)：2/2、【突進】なし。
        assert_eq!(p1.board[1].atk, 2);
        assert_eq!(p1.board[1].life, 2);
        assert!(!p1.board[1].keywords.contains(Keywords::RUSH));
        assert_eq!(p1.board[2].atk, 2);
        assert_eq!(p1.board[2].life, 2);
        assert!(!p1.board[2].keywords.contains(Keywords::RUSH));
    }

    // 2. 7 PPでは強化する。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[FEROCIOUS_COMMANDER], 7);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.pp, 0);
        assert_eq!(p1.board.len(), 3);
        // 自身：7/4、【突進】あり。
        assert_eq!(p1.board[0].atk, 7);
        assert_eq!(p1.board[0].life, 4);
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
        // 出た(card:90021120)：5/2、【突進】あり。
        assert_eq!(p1.board[1].atk, 5);
        assert_eq!(p1.board[1].life, 2);
        assert!(p1.board[1].keywords.contains(Keywords::RUSH));
        assert_eq!(p1.board[2].atk, 5);
        assert_eq!(p1.board[2].life, 2);
        assert!(p1.board[2].keywords.contains(Keywords::RUSH));
    }
}

// (card:10121110)：【守護】。【ファンファーレ】で他の味方フォロワー1体を+1/+1。
#[test]
fn ian_buffs_another_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 3;
    p1.max_pp = 3;
    p1.hand = vec![common::make_hand_card(1, IAN)];
    p1.board = vec![common::make_unit_with_tribes(
        10,
        KNIGHT,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
        cardsim_core::Tribes::OFFICER,
    )];

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[0].atk, 2);
    assert_eq!(p1.board[0].life, 2);
    assert_eq!(p1.board[1].card, CardId::new(IAN));
    assert!(p1.board[1].keywords.contains(Keywords::WARD));
}

// (card:10123120)：相手フォロワー1枚に5点。強化すると自身は+2/+2を得て【潜伏】を持つ。
#[test]
fn waltz_enhance_buffs_and_hides_it() {
    let db = card_db();

    // 1. 3 PPでは強化しない。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[WALTZ], 3);
        common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
            10,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        )];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        let waltz = &game.player(Seat::First).board[0];
        assert_eq!(waltz.atk, 2);
        assert_eq!(waltz.life, 1);
        assert!(!waltz.keywords.contains(Keywords::AMBUSH));
    }

    // 2. 6 PPでは強化する。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[WALTZ], 6);
        common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
            10,
            DRAGON_FOLLOWER,
            CardKind::Follower,
            5,
            5,
            Keywords::NONE,
            1,
        )];

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        assert_eq!(game.phase, Phase::Choosing(Seat::First));
        game.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

        assert_eq!(game.player(Seat::Second).board.len(), 0);
        let waltz = &game.player(Seat::First).board[0];
        assert_eq!(waltz.atk, 4); // 攻撃力2 + 2 = 4。
        assert_eq!(waltz.life, 3); // 体力1 + 2 = 3。
        assert!(waltz.keywords.contains(Keywords::AMBUSH));
    }
}

// (card:10121120)：【ファンファーレ】と【進化時】で他の味方フォロワーを+1/+1。
#[test]
fn ernesta_fanfare_and_evolve_buff_other_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 6;
    p1.max_pp = 6;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand = vec![common::make_hand_card(1, ERNESTA)];
    p1.board = vec![common::make_unit_with_tribes(
        10,
        KNIGHT,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
        cardsim_core::Tribes::OFFICER,
    )];

    // プレイ：【ファンファーレ】で(card:90021110) が2/2になる。
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 2);
    assert_eq!(p1.board[0].life, 2);
    assert_eq!(p1.board[1].atk, 4);
    assert_eq!(p1.board[1].life, 6);

    // 進化：(card:90021110) が3/3になり、自身が6/8になる。
    game.step(&db, Action::Evolve { unit: 1 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board[0].atk, 3);
    assert_eq!(p1.board[0].life, 3);
    assert_eq!(p1.board[1].atk, 6);
    assert_eq!(p1.board[1].life, 8);
}

// 《文面:90023110》
//
// (card:10223120) がいるときだけ強くなる。
#[test]
fn quiet_maid_nonya_needs_prim_on_the_board() {
    let db = card_db();

    let mut g = evolvable_game(&db, &[NONYA], 2);
    common::player_mut(&mut g, Seat::First).board = vec![card_unit(&db, 600, PRIM)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[1].atk, me.board[1].life), (3, 3), "+1/+1");
    assert!(me.board[1].keywords.contains(Keywords::BANE), "Bane");
    assert!(me.board[1].keywords.contains(Keywords::WARD), "Ward");

    let mut g = evolvable_game(&db, &[NONYA], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(
        (me.board[0].atk, me.board[0].life),
        (2, 2),
        "Prim is not on the board"
    );
    assert!(!me.board[0].keywords.contains(Keywords::BANE));
}

#[test]
fn kiseru_needs_two_spells() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[KISERU, GOLD_COIN], 3);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let u = &game.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (3, 3));
    assert!(!u.keywords.contains(Keywords::WARD));

    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[KISERU, GOLD_COIN, GOLD_COIN], 3);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let u = &game.player(Seat::First).board[0];
    assert_eq!((u.atk, u.life), (4, 4));
    assert!(u.keywords.contains(Keywords::WARD));
}

#[test]
fn gelt_buffs_with_a_super_evolved_follower() {
    let db = card_db();
    for (sevo, gain) in [(false, 0), (true, 1)] {
        let mut game = common::init_game(&db);
        let mut q = card_unit(&db, 2, QUICKBLADER);
        if sevo {
            q.evolution = Evolution::SuperEvolved;
        }
        common::player_mut(&mut game, Seat::First).board = vec![card_unit(&db, 1, GELT), q];
        game.step(&db, Action::EndTurn).unwrap();
        assert_eq!(game.player(Seat::First).board[0].atk, 3 + gain);
        assert!(
            game.player(Seat::First).board[0]
                .keywords
                .contains(Keywords::WARD)
        );
    }
}

#[test]
fn cesar_buffs_other_sword_followers_only() {
    let db = card_db();
    let mut g = hand_game(&db, &[CESAR], 10);
    common::player_mut(&mut g, Seat::First).board = vec![
        follower(600, QUICKBLADER, 1, 1),
        follower(601, DRAGON_FOLLOWER, 1, 1),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let board = &g.player(Seat::First).board;
    let find = |card: u32| board.iter().filter(move |u| u.card == CardId::new(card));
    let blader = find(QUICKBLADER).next().unwrap();
    assert_eq!((blader.atk, blader.life), (2, 4));
    assert!(blader.keywords.contains(Keywords::WARD));
    let dragon = find(DRAGON_FOLLOWER).next().unwrap();
    assert_eq!((dragon.atk, dragon.life), (1, 1), "not a sword follower");
    let knights: Vec<_> = find(STEEL_KNIGHT).collect();
    assert_eq!(knights.len(), 2);
    assert!(
        knights.iter().all(|k| (k.atk, k.life) == (3, 5)),
        "the summoned knights too"
    );
    let cesar = find(CESAR).next().unwrap();
    assert_eq!((cesar.atk, cesar.life), (5, 7), "not itself");
}

/// (card:90044310) でコストが3になった(card:10621110) でも【エンハンス_3】は働く 《FAQ:58l6gieuz2》。
#[test]
fn brave_soldier_enhances_with_its_cost_raised_to_the_enhance_value() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[VALIANT_SOLDIER], 3);
    common::player_mut(&mut game, Seat::First).board.clear();
    game.step(&db, Action::EndTurn).unwrap();
    put_in_hand(&mut game, Seat::Second, &[90044310], 10);
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    game.step(&db, Action::Choose(Pick::Mode(1))).unwrap();
    game.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut game, Seat::First).pp = 3;
    let at = hand_ids(&game, Seat::First)
        .iter()
        .position(|&c| c == VALIANT_SOLDIER)
        .expect("the soldier is still in the hand");
    let def = db.get(CardId::new(VALIANT_SOLDIER));
    assert_eq!(game.player(Seat::First).hand[at].cost(def), 3);
    game.step(&db, Action::Play { hand: at }).unwrap();
    let me = game.player(Seat::First);
    assert_eq!(me.pp, 0);
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 3));
}
