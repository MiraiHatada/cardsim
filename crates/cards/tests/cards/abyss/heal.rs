//! リーダーの回復。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Pick, Seat};

#[test]
fn fatal_taker_heals_when_a_skeleton_is_destroyed() {
    let db = common::card_db();

    let mut g = setup(&db, &[], 0);
    let taker = unit(600, FATAL_TAKER, 7, 7);
    let attacker = unit(601, QUICKBLADER, 1, 1);
    common::player_mut(&mut g, Seat::First).board = vec![taker, attacker];
    common::player_mut(&mut g, Seat::First).life = 15;

    // 相手の場に(card:90051110) を置く。
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, SKELETON, 1, 1)];

    // 相手の(card:90051110) を攻撃して破壊する。
    g.step(
        &db,
        Action::Attack {
            attacker: 1,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    // (card:90051110) が破壊されると、自分のリーダーが1回復する。
    assert_eq!(g.player(Seat::First).life, 16);
}

/// 《文面:10152120》
/// 体力10から3減って7になり、進化で5回復して12になる。
#[test]
fn velly_fanfare_damage_and_evolve_heal() {
    let db = common::card_db();
    let mut g = setup(&db, &[10152120], 2);
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 7);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 12);
}

/// 《文面:10152140》
/// 相手のフォロワーに5ダメージを与え、自分のリーダーを5回復する。
#[test]
fn vlad_damages_a_follower_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &[10152140], 8);
    common::player_mut(&mut g, Seat::First).life = 12;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 8)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 3);
    assert_eq!(g.player(Seat::First).life, 17);
}

/// 《文面:10153110》
/// 進化していなければ2回復で、【バリア】を持たない。
#[test]
fn celes_heals_two_and_has_no_barrier_before_evolution() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, CELES, 1, 4)];
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 12, "heals 2");
    assert!(!has_barrier(&g, 0), "no barrier before super evolution");
}

/// (card:10153110) は通常の進化でも2回復で、【バリア】を持たない。
/// 超進化後だけが4回復。
#[test]
fn celes_heals_two_after_a_normal_evolution() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, CELES, 1, 4)];
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::First).life,
        12,
        "a normal evolution still heals 2"
    );
    assert!(!has_barrier(&g, 0), "barrier only after super evolution");
}

/// (card:10153110) は超進化後なら4回復し、【バリア】を得る。
#[test]
fn celes_heals_four_and_gains_barrier_after_super_evolution() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 10);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, CELES, 1, 4)];
    common::player_mut(&mut g, Seat::First).life = 10;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::First).life, 14, "heals 4");
    assert!(has_barrier(&g, 0), "barrier after super evolution");
}
