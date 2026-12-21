//! リーダーの回復。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Pick, Seat};

/// (card:90051110) が破壊されるたびに自分のリーダーを1回復する能力は、相手の場の(card:90051110) が破壊されたときに働く [rule:transform.named-token-trigger]。
#[test]
fn fatal_taker_heals_when_a_skeleton_is_destroyed() {
    let db = common::card_db();

    let mut g = setup(&db, &[], 0);
    let taker = unit(600, FATAL_TAKER, 7, 7);
    let attacker = unit(601, QUICKBLADER, 1, 1);
    common::player_mut(&mut g, Seat::First).board = vec![taker, attacker];
    common::player_mut(&mut g, Seat::First).life = 15;

    // 相手の場に(card:90051110) を置く。
    common::player_mut(&mut g, Seat::Second).board = vec![unit_with_tribes(
        700,
        SKELETON,
        1,
        1,
        cardsim_core::Tribes::DEPARTED,
    )];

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

/// (card:10553110) の【ファンファーレ】で生まれた(card:90051110) が破壊されても回復する [rule:transform.named-token-trigger]。
#[test]
fn fatal_taker_heals_when_its_transformed_skeleton_is_destroyed() {
    let db = common::card_db();
    let mut g = setup(&db, &[FATAL_TAKER], 9);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 2, 2)];
    g.step(&db, Action::Play { hand: 0 })
        .expect("play the taker");
    assert_eq!(
        g.player(Seat::Second).board[0].card,
        CardId::new(SKELETON),
        "the fanfare transforms the opponent's follower"
    );
    g.step(&db, Action::Evolve { unit: 0 }).expect("evolve");
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(
        g.player(Seat::First).life,
        16,
        "the transformed Skeleton triggers the heal"
    );
}

/// (card:10162110) は味方の【守護】フォロワーの破壊を見張る。
const SARISSA: u32 = 10162110;

/// 破壊の見張りはターンプレイヤーの側（先攻）が先 [rule:lastword.destroyed-order] [rule:resolve.side-order]。
/// 同じ側ではカードが場に出た順に働く [rule:resolve.same-trigger-order]。
#[test]
fn skeleton_destruction_runs_watchers_from_the_turn_player_in_board_order() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::Second).life = 10;
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, QUICKBLADER, 5, 5), unit(601, FATAL_TAKER, 7, 7)];
    let mut skeleton = unit_with_tribes(700, SKELETON, 1, 1, cardsim_core::Tribes::DEPARTED);
    skeleton.keyword_parts = cardsim_core::Timed::settled(Keywords::WARD);
    skeleton.refresh_keywords();
    common::player_mut(&mut g, Seat::Second).board = vec![
        skeleton,
        unit(701, FATAL_TAKER, 7, 7),
        unit(702, SARISSA, 1, 3),
    ];
    let moments = g
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .expect("the skeleton is destroyed");
    let fired: Vec<(Seat, u32)> = moments
        .iter()
        .filter_map(|m| match m.event {
            cardsim_core::ViewEvent::AbilityFired { seat, card, .. } => Some((seat, card.raw())),
            _ => None,
        })
        .collect();
    assert_eq!(
        fired,
        vec![
            (Seat::First, FATAL_TAKER),
            (Seat::Second, FATAL_TAKER),
            (Seat::Second, SARISSA),
        ],
        "the turn player's side, then the owner's side in board order"
    );
    assert_eq!(
        g.player(Seat::First).life,
        11,
        "the opponent's watcher heals 1"
    );
    assert_eq!(
        g.player(Seat::Second).life,
        11,
        "the owner's watcher heals 1"
    );
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 2);
    assert_eq!(
        (opp.board[1].atk, opp.board[1].life),
        (2, 4),
        "the keyword watcher grew by +1/+1"
    );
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

/// 相手の場にフォロワーがいなくても【ファンファーレ】の5回復は働く《カードQ&A:10152140》。
#[test]
fn vlad_heals_without_an_enemy_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[10152140], 8);
    common::player_mut(&mut g, Seat::First).life = 12;
    assert!(g.player(Seat::Second).board.is_empty());
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 17, "heals 5 without a target");
    assert_eq!(g.player(Seat::First).board.len(), 1);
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
