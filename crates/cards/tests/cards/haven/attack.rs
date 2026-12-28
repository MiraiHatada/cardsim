//! 攻撃したとき・交戦したときに働く効果。

use super::*;
use crate::common;

/// 《文面:10162120》
///
/// 交戦でリーダーに1ダメージ、超進化で2回攻撃。
#[test]
fn rino_clash_hits_the_leader_and_super_evolve_grants_double_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 10162120)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 10)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    assert_eq!(
        g.player(Seat::Second).life,
        19,
        "clash deals 1 damage to the enemy leader"
    );
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::DOUBLE_ATTACK),
        "can attack twice each turn"
    );
}

/// 《文面:10263110》
///
/// アミュレット2枚で、攻撃相手ではないフォロワーが消える。
#[test]
fn agnes_attack_destroys_a_non_engaged_follower_with_two_amulets() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10263110),
        amulet(601, GENTLE_CHURCH, Some(3)),
        amulet(602, SECRET_HOLY_LAND, Some(0)),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 10), unit(701, QUICKBLADER, 2, 2)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    let opp = g.player(Seat::Second);
    assert_eq!(
        opp.board.len(),
        1,
        "destroys one follower that is not the engaged one"
    );
    assert_eq!(
        opp.board[0].life, 7,
        "the engaged follower takes only 3 damage"
    );
}

/// (card:10263110)。アミュレットが2枚未満なら【攻撃時】は働かない。
#[test]
fn agnes_attack_does_nothing_with_one_amulet() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10263110),
        amulet(601, GENTLE_CHURCH, Some(3)),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 10), unit(701, QUICKBLADER, 2, 2)];
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    assert_eq!(g.player(Seat::Second).board.len(), 2);
}

/// 超進化した(card:10263110) が交戦相手でないフォロワーを能力で破壊しても、相手のリーダーに1ダメージを与える能力は働かない 《カードQ&A:10263110》。
#[test]
fn super_evolved_agnes_destroying_a_bystander_deals_no_knockback() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![
        board_card(&db, 600, 10263110),
        amulet(601, GENTLE_CHURCH, Some(3)),
        amulet(602, SECRET_HOLY_LAND, Some(0)),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 30), unit(701, QUICKBLADER, 2, 2)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    attack(&mut g, &db, 0, cardsim_core::Target::Follower(0));
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.life, 20);
}
