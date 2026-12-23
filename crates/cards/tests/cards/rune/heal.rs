//! 回復：リーダーの体力を回復する効果。

use super::*;
use crate::common;

/// 《文面:10331110》
/// コスト2のままなら働かず、コストが変わっていれば働く [rule:cost.own-cost-at-play]。
#[test]
fn truth_affirmer_heals_only_when_its_cost_is_not_two() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_AFFIRMER], 2, 10));
    common::player_mut(&mut g, Seat::First).life = 10;
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).life, 10, "cost 2, so no heal");

    let mut g = setup(&db, &Setup::evolve(vec![TRUTH_AFFIRMER], 3, 10));
    common::player_mut(&mut g, Seat::First).life = 10;
    common::player_mut(&mut g, Seat::First).hand[0]
        .state_mut()
        .cost = cardsim_core::Timed::settled(1); // コスト3
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(g.player(Seat::First).life, 13, "cost is not 2, so heal 3");
}

// (card:90034320) で相手のフォロワーを選ぶと、2ダメージを与え、自分のリーダーの体力を1回復する。
#[test]
fn ars_magna_damages_a_follower_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ARS_MAGNA], 1, 7));
    common::player_mut(&mut g, Seat::First).life = 15;
    let opp = common::player_mut(&mut g, Seat::Second);
    opp.board
        .push(unit(501, QUICKBLADER, 1, 3, Keywords::NONE, 0));

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::Enemy(0)));

    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.life, 16);
    assert_eq!(opp.board[0].life, 1);
}

// (card:90034320) で相手のリーダーを選ぶと、2ダメージを与え、自分のリーダーの体力を1回復する。
#[test]
fn ars_magna_damages_the_leader_and_heals() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolve(vec![ARS_MAGNA], 1, 7));
    common::player_mut(&mut g, Seat::First).life = 15;

    step(&mut g, &db, Action::Play { hand: 0 });
    step(&mut g, &db, Action::Choose(Pick::EnemyLeader));

    let me = g.player(Seat::First);
    let opp = g.player(Seat::Second);
    assert_eq!(me.life, 16);
    assert_eq!(opp.life, 18);
}
