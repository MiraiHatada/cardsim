//! Xを使う効果。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10371110》
///
/// X＝2で6/6になり、他の2枚は破壊される。
#[test]
fn affirmer_buffs_by_other_cards_then_destroys_them() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[AFFIRMER], 4));
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, common::QUICKBLADER, 1, 1, 0), amulet(601, GUILD)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![AFFIRMER]);
    assert_eq!((me.board[0].atk, me.board[0].life), (6, 6), "+2/+2 on 4/4");
    assert!(me.board[0].keywords.contains(Keywords::WARD), "ward");
}

/// 能力によって破壊されないカードは残る。Xには数える。
#[test]
fn affirmer_cannot_destroy_indestructible() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[AFFIRMER], 4));
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, LISHENA),
        unit(601, common::QUICKBLADER, 1, 1, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![LISHENA, AFFIRMER]);
    assert_eq!(me.board[1].atk, 6, "X counts the one that survives");
}

/// 《文面:10373110》
///
/// Xは破壊する前の枚数。
#[test]
fn unifier_destroys_x_enemy_followers_then_own_others() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[UNIFIER], 6));
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, common::QUICKBLADER, 1, 1, 0), amulet(601, GUILD)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, common::QUICKBLADER, 1, 1, 0),
        unit(701, common::QUICKBLADER, 1, 1, 0),
        unit(702, common::QUICKBLADER, 1, 1, 0),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        board_ids(&g, Seat::First),
        vec![UNIFIER],
        "all other own cards are destroyed"
    );
    assert_eq!(
        g.player(Seat::Second).board.len(),
        1,
        "destroy X=2 at random"
    );
}

/// 《文面:10374110》
///
/// 他のカードが2枚なので、X＝2の2ダメージ。
#[test]
fn axia_super_evolve_damages_by_other_cards() {
    let db = common::card_db();
    let def = db.get(CardId::new(AXIA));
    assert!(def.keywords.contains(Keywords::WARD), "ward");
    assert!(
        def.rewrites.contains(&Rewrite::IndestructibleByAbilities),
        "indestructible"
    );

    let mut g = setup(&db, &Setup::evolvable(&[AXIA], 3));
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, common::QUICKBLADER, 1, 1, 0), amulet(601, GUILD)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::SuperEvolve { unit: 2 }).unwrap();
    assert_eq!(board_ids(&g, Seat::First), vec![AXIA]);
    assert_eq!(g.player(Seat::Second).life, 18, "X=2 damage");
}

/// 《文面:10473110》
///
/// Xは選んだカードの手札での攻撃力。手札での変更も含む [rule:damage.x-chosen-attack]。
#[test]
fn cassius_damages_all_enemy_followers_by_the_chosen_artifacts_attack() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[CASSIUS, MYSTIC_ARTIFACT], common::QUICKBLADER, 42),
    );
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(9003, common::QUICKBLADER, 2, 2, 1),
        unit(9004, common::QUICKBLADER, 5, 5, 1),
    ];
    play(&mut g, &db, CASSIUS);
    let artifact = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(MYSTIC_ARTIFACT))
        .expect("an artifact follower is in hand");
    choose(&mut g, &db, Pick::Hand(artifact));
    assert_eq!(
        board_ids(&g, Seat::Second),
        vec![common::QUICKBLADER],
        "the 2/2 dies and the 5/5 survives"
    );
    let e = &g.player(Seat::Second).board[0];
    assert_eq!(
        (e.atk, e.life),
        (5, 1),
        "4 damage from the chosen follower attack"
    );
}

/// Xは選んだカードの現在の攻撃力。手札での変更も反映する [rule:damage.x-chosen-attack]。
#[test]
fn cassius_counts_the_hand_attack_modification() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[CASSIUS, MYSTIC_ARTIFACT], common::QUICKBLADER, 42),
    );
    common::player_mut(&mut g, Seat::First)
        .hand
        .iter_mut()
        .find(|h| h.card() == CardId::new(MYSTIC_ARTIFACT))
        .expect("the artifact is in hand")
        .state_mut()
        .atk_mod = 2;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(9003, common::QUICKBLADER, 1, 8, 1)];
    play(&mut g, &db, CASSIUS);
    let artifact = g
        .player(Seat::First)
        .hand
        .iter()
        .position(|h| h.card() == CardId::new(MYSTIC_ARTIFACT))
        .expect("an artifact follower is in hand");
    choose(&mut g, &db, Pick::Hand(artifact));
    let e = &g.player(Seat::Second).board[0];
    assert_eq!(e.life, 2, "4 printed attack + 2 in hand = 6 damage");
}

/// 手札に候補が無ければX=0で、0ダメージ。《カードQ&A:10473110》。
#[test]
fn cassius_deals_zero_without_an_artifact_follower() {
    let db = card_db();
    let mut g = setup(&db, &Setup::with_deck(&[CASSIUS], common::QUICKBLADER, 42));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(9003, common::QUICKBLADER, 2, 2, 1)];
    play(&mut g, &db, CASSIUS);
    let e = &g.player(Seat::Second).board[0];
    assert_eq!(e.life, 2, "0 damage");
}

/// 超進化のダメージは場のフォロワーのうち本来のコストが5以上の枚数で決まる。コスト変更は無視する。
#[test]
fn kamishira_super_evolve_counts_big_followers() {
    let db = card_db();
    let mut g = setup(
        &db,
        &Setup::with_deck(&[KAMISHIRA], common::QUICKBLADER, 42),
    );
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.turns_taken = 7;
        me.max_pp = 7;
        me.pp = me.pp.min(7);
        me.sep = 2;
    }
    play(&mut g, &db, KAMISHIRA);
    step(&mut g, &db, Action::SuperEvolve { unit: 0 });
    // 元のコストが5以上のフォロワーは3体。
    assert_eq!(g.player(Seat::Second).life, 17, "X=3 damage");
}

/// 《文面:11171110》
#[test]
fn festival_pup_gains_no_life_before_any_artifact_entered() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[FESTIVAL_PUP], 1));
    play(&mut g, &db, FESTIVAL_PUP);

    let pup = &g.player(Seat::First).board[0];
    assert_eq!((pup.atk, pup.life), (1, 1));
    assert!(pup.keywords.contains(Keywords::WARD));
}

/// 数えるのは種類なので、同じアーティファクトが2回出ても増えない。場を離れた分も数える。
#[test]
fn festival_pup_counts_each_artifact_kind_once() {
    let db = card_db();
    let mut g = setup(&db, &Setup::new(&[EXCAVATION, EXCAVATION, FESTIVAL_PUP], 7));
    play(&mut g, &db, EXCAVATION);
    let me = common::player_mut(&mut g, Seat::First);
    me.board.clear();
    me.pp = 7;
    play(&mut g, &db, EXCAVATION);
    let me = common::player_mut(&mut g, Seat::First);
    me.board.clear();
    me.pp = 1;
    play(&mut g, &db, FESTIVAL_PUP);

    let pup = &g.player(Seat::First).board[0];
    assert_eq!((pup.atk, pup.life), (1, 4));
}
