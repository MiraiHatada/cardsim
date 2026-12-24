//! 【守護】・【バリア】・ダメージを減らすキーワード。

use super::*;
use crate::common;

/// (card:10161120) 3コスト2/1。【守護】と【バリア】だけを持つ。
#[test]
fn saint_shielder_has_ward_and_barrier() {
    let db = common::card_db();
    let mut g = setup(&db, &[10161120], 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let u = &g.player(Seat::First).board[0];
    assert!(u.keywords.contains(Keywords::WARD), "ward");
    assert!(u.keywords.contains(Keywords::BARRIER), "barrier");
}

/// 《文面:10162110》
///
/// 守護が破壊されると+1/+1、進化で【バリア】。
#[test]
fn sarissa_grows_when_a_ward_follower_dies_then_evolves_to_barrier() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, PALADIN),
        board_card(&db, 601, 10162110),
    ];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "the ward paladin was destroyed");
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 3), "+1/+1");
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::BARRIER),
        "evolve grants barrier"
    );
}

#[test]
fn vira_damage_reduction_cap_3() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let vira_keywords = db.get(CardId::new(VIRA)).marks();
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit_with_keywords(700, VIRA, 6, 8, vira_keywords)];
    let mut attacker = unit(600, QUICKBLADER, 5, 10);
    attacker.entered_turn = 0;
    common::player_mut(&mut g, Seat::First).board = vec![attacker];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();

    let vira = &g.player(Seat::Second).board[0];
    assert_eq!(vira.life, 5, "8 - 3 = 5 damage capped at 3");
}

/// 《文面:11061120》
#[test]
fn zealous_monk_grows_and_gains_barrier_on_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[11061120], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let played = &g.player(Seat::First).board[0];
    assert!(played.keywords.contains(Keywords::RUSH), "rush");
    assert!(
        played.keywords.contains(Keywords::DOUBLE_ATTACK),
        "it attacks twice a turn"
    );

    // 【突進】なのでフォロワーへ攻撃する。反撃の1ダメージは【バリア】が受ける。
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 9)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    )
    .unwrap();
    let monk = &g.player(Seat::First).board[0];
    assert_eq!((monk.atk, monk.life), (6, 6), "+2/+2 on attack, 1 blocked");
    assert!(
        !monk.keywords.contains(Keywords::BARRIER),
        "the barrier was used"
    );
    assert!(
        g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "a second attack this turn"
    );
}

/// 《文面:11064120》
///
/// 【威圧】【オーラ】を持ち、攻撃できない。
#[test]
fn false_idol_cannot_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[11064120], 6);
    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let idol = &g.player(Seat::First).board[0];
    assert!(idol.keywords.contains(Keywords::INTIMIDATE), "intimidate");
    assert!(idol.keywords.contains(Keywords::AURA), "aura");
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. })),
        "it cannot attack"
    );
}

// (card:11161120) は【エンハンス_6】のときだけ+2/+2して【疾走】を持つ。
#[test]
fn lightfooted_reindeer_is_buffed_only_when_enhanced() {
    let db = common::card_db();
    for (pp, stats, storm) in [(5, (2, 4), false), (6, (4, 6), true)] {
        let mut g = setup(&db, &[REINDEER], pp);
        g.step(&db, Action::Play { hand: 0 }).unwrap();
        let u = &g.player(Seat::First).board[0];
        assert_eq!((u.atk, u.life), stats, "PP {pp}");
        assert_eq!(u.keywords.contains(Keywords::STORM), storm, "PP {pp}");
        assert!(u.keywords.contains(Keywords::RUSH));
    }
}
