//! リーダーやフォロワーを回復する効果。

use super::*;
use crate::common;
use cardsim_core::Evolution;

#[test]
fn ordinance_member_evolves_on_zero_heal() {
    let db = common::card_db();
    let mut g = setup(&db, &[HEALING_SISTER], 6);
    let me = common::player_mut(&mut g, Seat::First);
    me.life = 20;
    me.board = vec![unit(600, ORDINANCE_MEMBER, 2, 2)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.life, 20);
    assert_eq!(
        me.board[0].evolution,
        Evolution::Evolved,
        "ordinance member evolved"
    );
}

/// 《文面:10164130》
///
/// 3回復と、進化で3ダメージ。
#[test]
fn sarefa_heals_and_evolve_damages_all() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164130], 5);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5), unit(701, QUICKBLADER, 1, 2)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 18);
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 2-life follower is destroyed");
    assert_eq!(opp.board[0].life, 2);
}

/// 《文面:10361120》
///
/// +された1回につき1回復。
#[test]
fn saint_paladin_member_heals_when_buffed() {
    let db = common::card_db();
    let mut g = setup(&db, &[10361120, 10262310], 4);
    common::player_mut(&mut g, Seat::First).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.life, 16, "heals the leader by 1");
    assert_eq!(me.board[0].life, 3, "divine guard grants +0/+1");
}
