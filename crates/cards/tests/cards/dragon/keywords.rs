//! 印刷されたキーワード。

use super::*;
use crate::common;

// (card:10142120) は【疾走】を持ち、【覚醒】なら【ファンファーレ】で【威圧】を持つ。
#[test]
fn aefa_intimidate_overflow() {
    let db = card_db();

    // 1. PP最大値6: 【威圧】を持たない
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 6;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10142120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::STORM));
        assert!(!p1.board[0].keywords.contains(Keywords::INTIMIDATE));
    }

    // 2. PP最大値7: 【威圧】を持つ
    {
        let mut game = common::init_game(&db);
        let p1 = common::player_mut(&mut game, Seat::First);
        p1.pp = 3;
        p1.max_pp = 7;
        p1.hand.clear();
        p1.hand.push(common::make_hand_card(1, 10142120));

        game.step(&db, Action::Play { hand: 0 }).unwrap();
        let p1 = game.player(Seat::First);
        assert!(p1.board[0].keywords.contains(Keywords::STORM));
        assert!(p1.board[0].keywords.contains(Keywords::INTIMIDATE));
    }
}

// (card:90044110) は【守護】を持つ。
#[test]
fn haidou_gold_dragon_has_ward() {
    let db = common::card_db();
    let def = db.get(CardId::new(HAIDOU_GOLD));
    assert!(def.keywords.contains(Keywords::WARD), "ward");
    assert_eq!((def.atk, def.life), (4, 5));
}

// (card:90044120) は【突進】を持つ。
#[test]
fn haidou_silver_dragon_has_rush() {
    let db = common::card_db();
    let def = db.get(CardId::new(HAIDOU_SILVER));
    assert!(def.keywords.contains(Keywords::RUSH), "rush");
    assert_eq!((def.atk, def.life), (5, 4));
}

#[test]
fn irantsa_evolve_swaps_ward_for_intimidate() {
    let db = card_db();
    let mut game = common::init_game(&db);
    let p1 = common::player_mut(&mut game, Seat::First);
    p1.turns_taken = 5;
    p1.ep = 2;
    p1.board = vec![unit(&db, 1, IRANTSA)];
    assert!(p1.board[0].keywords.contains(Keywords::WARD));
    game.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let k = game.player(Seat::First).board[0].keywords;
    assert!(!k.contains(Keywords::WARD));
    assert!(k.contains(Keywords::INTIMIDATE));
}

// (card:11141310) が出した(card:90041120) は、覚醒していない間は攻撃できない [rule:keyword.cannot-attack-without-overflow]。
#[test]
fn let_sleeping_dragons_lie_grants_the_attack_lock_to_its_dragon_only() {
    let db = card_db();
    let mut g = setup(&db, &[], 3);
    common::player_mut(&mut g, Seat::First).board = vec![unit(&db, 1, WINGED_DRAGON.raw())];
    play(&db, &mut g, Seat::First, SLEEPING_DRAGONS, 3);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    let attackers = |game: &Game| -> Vec<usize> {
        let mut found: Vec<usize> = game
            .legal_actions(&db)
            .into_iter()
            .filter_map(|a| match a {
                Action::Attack { attacker, .. } => Some(attacker),
                _ => None,
            })
            .collect();
        found.dedup();
        found
    };
    assert_eq!(g.player(Seat::First).max_pp, 4);
    assert_eq!(
        attackers(&g),
        vec![0],
        "only the dragon that was already there"
    );
    common::player_mut(&mut g, Seat::First).max_pp = 7;
    assert_eq!(attackers(&g), vec![0, 1]);
}
