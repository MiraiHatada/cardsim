//! 【ラストワード】。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10112120》
///
/// 破壊されると手札に(card:90011110) が加わる。
#[test]
fn pure_water_fairy_last_words_adds_a_fairy() {
    let db = card_db();
    let mut g = setup_hand(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, PURE_WATER_FAIRY, 1, 1)];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 5, 5);
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FAIRY]);
}

/// 《文面:10312120》
///
/// 破壊されると2枚が手札に加わる。
#[test]
fn deep_forest_warrior_last_words_adds_two() {
    let db = card_db();
    let mut g = setup_hand(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, DEEP_FOREST_WARRIOR, 4, 4)];
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 6, 6);
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: ActionTarget::Follower(0),
        },
    )
    .unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![FOREST_MYSTERY, FAIRY]);
}

/// 《文面:11111120》
#[test]
fn flashy_trent_hits_the_enemy_leader_for_six_when_it_dies() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11111120], 9);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(cardsim_core::Keywords::RUSH)
    );

    add_follower(&mut g, Seat::Second, 801, QUICKBLADER, 99, 99);
    step(
        &mut g,
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    );
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(g.player(Seat::Second).life, 14);
}
