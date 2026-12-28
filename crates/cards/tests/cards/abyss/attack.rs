//! 【攻撃時】の効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Keywords, Seat};

/// 《文面:10154120》
/// 攻撃した相手は破壊され、自身は交戦ダメージを受けない。
#[test]
fn medusa_attack_destroys_the_engaged_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let medusa = board_card(&db, 10154120);
    assert!(medusa.keywords.contains(Keywords::TRIPLE_ATTACK));
    common::player_mut(&mut g, Seat::First).board = vec![medusa];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the engaged follower is destroyed"
    );
    assert_eq!(me.board[0].life, 7, "no combat damage is taken");
}

/// 手札からプレイした(card:10154120) はそのターンに3回攻撃できる。
#[test]
fn medusa_played_from_hand_attacks_three_times() {
    let db = common::card_db();
    let mut g = setup(&db, &[10154120], 7);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(me.board[0].keywords.contains(Keywords::TRIPLE_ATTACK));
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 5, 10),
        unit(701, QUICKBLADER, 5, 10),
        unit(702, QUICKBLADER, 5, 10),
    ];
    for _ in 0..3 {
        g.step(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .unwrap();
    }
    assert!(g.player(Seat::Second).board.is_empty());
    assert!(g.player(Seat::First).board[0].out_of_attacks());
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { attacker: 0, .. }))
    );
}

/// 《文面:11052120》
#[test]
fn restless_centaur_uses_necromancy_on_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![card_on_board(&db, 600, 11052120)];
    me.cemetery = 4;
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 6), unit(701, QUICKBLADER, 1, 3)];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Leader,
        },
    )
    .unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 0, "4 cemetery spent");
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 3-life follower is destroyed");
    assert_eq!(opp.board[0].life, 2, "4 damage to the other");
}

// (card:11153110) はリーダーへの攻撃では自分のリーダーに1ダメージを与えるだけで、続けて攻撃できない。
#[test]
fn wishful_twins_attack_on_the_leader_grants_no_second_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[WISHFUL_TWINS], 4);
    let own = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Leader,
        },
    )
    .unwrap();
    assert_eq!(g.player(Seat::First).life, own - 1);
    assert!(
        !g.legal_actions(&db)
            .iter()
            .any(|a| matches!(a, Action::Attack { .. }))
    );
}

// フォロワーを攻撃したターンはもう1回攻撃できる。
#[test]
fn wishful_twins_attack_on_a_follower_grants_a_second_attack_until_end_of_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[WISHFUL_TWINS], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 1, 20)];
    let own = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let attack = Action::Attack {
        attacker: 0,
        target: cardsim_core::Target::Follower(0),
    };
    g.step(&db, attack).unwrap();
    assert!(g.legal_actions(&db).contains(&attack));
    g.step(&db, attack).unwrap();
    assert!(!g.legal_actions(&db).contains(&attack), "only twice");
    assert_eq!(g.player(Seat::First).life, own - 2);
    g.step(&db, Action::EndTurn).unwrap();
    assert!(
        !g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::DOUBLE_ATTACK)
    );
}

// 実機：(card:11103312) を持って(card:11153110) でフォロワーを攻撃する。
// 自分のリーダーへの1ダメージ、2回攻撃の付与、クレストの1回復の順 [rule:crest.attack-order]。
#[test]
fn wishful_twins_strike_finishes_before_the_snack_crest_heals() {
    const SNACK_CREST: u32 = 11103312; // (card:11103312)
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 15;
    me.board = vec![card_on_board(&db, 600, WISHFUL_TWINS)];
    me.leader_area.crests = vec![cardsim_core::Crest {
        id: common::test_id(800),
        card: cardsim_core::CardId::new(SNACK_CREST),
        countdown: Some(4),
        once_used: false,
        options_used: 0,
        seq_step: 0,
    }];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 9)];
    let moments = g
        .step_recording(
            &db,
            Action::Attack {
                attacker: 0,
                target: cardsim_core::Target::Follower(0),
            },
        )
        .expect("the twins attack");
    let trace = common::event_trace(&moments);
    assert_eq!(
        trace[..6],
        [
            format!("attacked {WISHFUL_TWINS}"),
            format!("fired First {WISHFUL_TWINS}"),
            "leader damaged First 1".to_string(),
            format!("keywords changed {WISHFUL_TWINS}"),
            format!("fired First {SNACK_CREST}"),
            "healed First 1".to_string(),
        ],
        "the whole strike ability works, then the crest: {trace:?}"
    );
    assert_eq!(g.player(Seat::First).life, 15);
}

/// 超進化した(card:10154120) が能力で交戦相手を破壊しても、攻撃での破壊として相手のリーダーに1ダメージ 《カードQ&A:10154120》。
#[test]
fn super_evolved_medusa_still_deals_the_knockback_damage() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 10154120)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 20)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(g.player(Seat::Second).life, 19);
}
