//! フォロワーを場に出す効果。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10721120)：【ファンファーレ】で(card:90021110) を出し、(card:90021120) を手札に加える。
#[test]
fn messenger_summons_a_knight_and_adds_a_steel_knight() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[MESSENGER], 3);

    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[0].card, CardId::new(MESSENGER));
    assert_eq!(p1.board[1].card, CardId::new(KNIGHT));
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(STEEL_KNIGHT));
}

// (card:10821130)：【ファンファーレ】で【突進】を持つ(card:90021120) を出し、【進化時】で【守護】を持つ(card:90021120) を出す。
#[test]
fn sasha_summons_a_rushing_knight_then_a_warding_knight() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 4;
    p1.max_pp = 4;
    p1.turns_taken = 5;
    p1.ep = 1;
    p1.hand = vec![common::make_hand_card(1, SASHA)];

    // プレイ：【ファンファーレ】で【突進】を持つ(card:90021120) を出す。
    game.step(&db, Action::Play { hand: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert_eq!(p1.board[1].card, CardId::new(STEEL_KNIGHT));
    assert!(p1.board[1].keywords.contains(Keywords::RUSH));
    assert!(!p1.board[1].keywords.contains(Keywords::WARD));

    // 進化：【守護】を持つ(card:90021120) を出す。
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[2].card, CardId::new(STEEL_KNIGHT));
    assert!(p1.board[2].keywords.contains(Keywords::WARD));
}

// (card:10522310) は(card:90021110) を2体出し、【エンハンス_4】では4体出す。
#[test]
fn gentle_reinforcements_summons_two_or_four_knights() {
    let db = card_db();

    // 1. 2 PPでは強化されず、(card:90021110) 2体。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[REINFORCEMENTS], 2);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 2);
        for u in &p1.board {
            assert_eq!(u.card, CardId::new(KNIGHT));
        }
    }

    // 2. 4 PPでは強化され、(card:90021110) 4体。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[REINFORCEMENTS], 4);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 4);
        for u in &p1.board {
            assert_eq!(u.card, CardId::new(KNIGHT));
        }
    }
}

// (card:10921310)：(card:90021120) 1体を出し、【守護】を与える。【エンハンス_6】では5体を出す。
#[test]
fn phalanx_summons_one_or_five_steel_knights() {
    let db = card_db();

    // 1. 2 PPでは強化されず、【守護】を持つ(card:90021120) 1体。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[PHALANX], 2);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].card, CardId::new(STEEL_KNIGHT));
        assert!(p1.board[0].keywords.contains(Keywords::WARD));
    }

    // 2. 6 PPでは強化され、【守護】を持つ(card:90021120) 5体。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[PHALANX], 6);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 5);
        for u in &p1.board {
            assert_eq!(u.card, CardId::new(STEEL_KNIGHT));
            assert!(u.keywords.contains(Keywords::WARD));
        }
    }
}

// (card:10121140)：【突進】。【エンハンス_6】でコピー2体を出す。
#[test]
fn military_dog_summons_two_copies_when_enhanced() {
    let db = card_db();

    // 1. 3 PPでは強化されず、1体。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[MILITARY_DOG], 3);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 1);
        assert_eq!(p1.board[0].card, CardId::new(MILITARY_DOG));
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
    }

    // 2. 6 PPでは強化され、合計3体。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[MILITARY_DOG], 6);

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 3);
        for u in &p1.board {
            assert_eq!(u.card, CardId::new(MILITARY_DOG));
            assert_eq!(u.atk, 4);
            assert_eq!(u.life, 2);
            assert!(u.keywords.contains(Keywords::RUSH));
        }
    }
}

// (card:10121310)：相手のフォロワーを破壊し、(card:90021120) を出す。
#[test]
fn swordsman_slash_destroys_and_summons_a_steel_knight() {
    let db = card_db();
    let mut game = common::init_game(&db);

    put_in_hand(&mut game, Seat::First, &[SWORDSMAN_SLASH], 4);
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
    assert_eq!(game.phase, Phase::Main(Seat::First));

    assert_eq!(game.player(Seat::Second).board.len(), 0);
    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 1);
    assert_eq!(p1.board[0].card, CardId::new(STEEL_KNIGHT));
}

// 相手の場にフォロワーがいないときはプレイできない《カードQ&A:10121310》。
#[test]
fn swordsman_slash_needs_an_enemy_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    put_in_hand(&mut game, Seat::First, &[SWORDSMAN_SLASH], 4);
    assert!(
        !game.legal_actions(&db).contains(&Action::Play { hand: 0 }),
        "not playable without an enemy follower"
    );
}

// 《文面:10322120》
//
// 安いロイヤル・フォロワーだけを出す。
#[test]
fn snappy_scout_summons_a_cheap_sword_follower() {
    let db = card_db();
    let mut g = evolvable_game(&db, &[SNAPPY_SCOUT], 5);
    let mut deck: Vec<cardsim_core::ReserveCard> = Vec::new();
    for _ in 0..10 {
        deck.extend(common::deck_cards(&mut g, USURPER_AFFIRMER, 1)); // (card:10321110) コスト2 2/1
        deck.extend(common::deck_cards(&mut g, USURPING_UNIFIER, 1)); // (card:10323110) コスト4 3/3
    }
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 2);
    assert_eq!(
        me.board[1].card,
        CardId::new(USURPER_AFFIRMER),
        "only cost 3 or less"
    );

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!((me.board[1].atk, me.board[1].life), (4, 3), "+2/+2");
}

// (card:10424110)：【突進】。
// 【ファンファーレ】でコピー1体を出し、強化するとコピーが【必殺】を持ち、自身が【疾走】を得る。
#[test]
fn zeta_and_beatrix_enhance_changes_the_copy() {
    let db = card_db();

    // 1. 4 PPでは強化しない。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[ZETA_AND_BEATRIX], 4);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 2);
        assert_eq!(p1.board[0].card, CardId::new(ZETA_AND_BEATRIX));
        assert_eq!(p1.board[1].card, CardId::new(ZETA_AND_BEATRIX));
        assert!(p1.board[0].keywords.contains(Keywords::RUSH));
        assert!(p1.board[1].keywords.contains(Keywords::RUSH));
        assert!(!p1.board[0].keywords.contains(Keywords::STORM));
        assert!(!p1.board[1].keywords.contains(Keywords::BANE));
    }

    // 2. 6 PPでは強化する。
    {
        let mut game = common::init_game(&db);
        put_in_hand(&mut game, Seat::First, &[ZETA_AND_BEATRIX], 6);

        game.step(&db, Action::Play { hand: 0 }).unwrap();

        let p1 = game.player(Seat::First);
        assert_eq!(p1.board.len(), 2);
        assert_eq!(p1.board[0].card, CardId::new(ZETA_AND_BEATRIX));
        assert_eq!(p1.board[1].card, CardId::new(ZETA_AND_BEATRIX));
        assert!(p1.board[0].keywords.contains(Keywords::STORM));
        assert!(p1.board[1].keywords.contains(Keywords::BANE));
    }
}

#[test]
fn tenken_juyo_summons_three_soldiers() {
    let db = card_db();
    for (pp, stats) in [(5, (2, 2)), (7, (4, 4))] {
        let mut game = common::init_game(&db);
        common::player_mut(&mut game, Seat::First).board.clear();
        put_in_hand(&mut game, Seat::First, &[TENKEN_JUYO], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let b = &game.player(Seat::First).board;
        assert_eq!(b.len(), 3);
        assert!(b.iter().all(|u| (u.atk, u.life) == stats), "pp {pp}");
    }
}

/// 【ファンファーレ】【エンハンス_7】【エンハンス_8】の3行がそれぞれ1体ずつ出し、各行の「それ」だけにキーワードを与える [rule:referent.same-sentence]。
/// 8 PPでは3行とも働くが、(card:10621110) のキーワードは1体ずつ違う。
/// 【エンハンス_8】でプレイすれば【エンハンス_7】の行も働く 《FAQ:m4yms1o-4pig》。
#[test]
fn lord_noel_summons_soldiers_with_different_keywords_by_enhance() {
    let db = card_db();
    // 兵士は【突進】を印刷されたキーワードとして持つので、付与された分だけを比べる。
    let granted = |u: &Unit| u.keywords.without(Keywords::RUSH);
    for (pp, n) in [(6, 1), (7, 2), (8, 3)] {
        let mut game = common::init_game(&db);
        common::player_mut(&mut game, Seat::First).board.clear();
        put_in_hand(&mut game, Seat::First, &[LORD_NOEL], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let b = &game.player(Seat::First).board;
        assert_eq!(b.len(), 1 + n, "pp {pp}");
        assert_eq!(
            granted(&b[1]),
            Keywords::BANE,
            "pp {pp}: the first soldier gets only Bane"
        );
        if n >= 2 {
            assert_eq!(
                granted(&b[2]),
                Keywords::DRAIN,
                "pp {pp}: the second soldier gets only Drain"
            );
        }
        if n >= 3 {
            assert_eq!(
                granted(&b[3]),
                Keywords::STORM,
                "pp {pp}: the third soldier gets only Storm"
            );
        }
    }
}

// 《文面:11122110》
#[test]
fn floating_scout_brings_a_second_snowman_when_enhanced() {
    let db = card_db();
    for (pp, snowmen) in [(2, 1), (3, 2)] {
        let mut game = evolvable_game(&db, &[11122110], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let board = &game.player(Seat::First).board;
        assert_eq!(board.len(), 1 + snowmen, "pp {pp}");
        assert!(board[1..].iter().all(|u| u.card.raw() == 90001120));
    }
}

// 《文面:11122120》
#[test]
fn lucius_evolves_his_snow_knights_and_draws_for_each() {
    let db = card_db();
    for (pp, knights) in [(5, 1), (7, 2)] {
        let mut game = evolvable_game(&db, &[11122120], pp);
        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let me = game.player(Seat::First);
        assert!(me.board[0].keywords.contains(Keywords::BANE));
        assert_eq!(me.board.len(), 1 + knights, "pp {pp}");
        for u in &me.board[1..] {
            assert_eq!((u.card.raw(), u.atk, u.life), (90001130, 3, 5));
            assert_eq!(u.evolution, Evolution::Evolved);
        }
        assert_eq!(me.hand.len(), knights, "one card per snowman");
    }
}
