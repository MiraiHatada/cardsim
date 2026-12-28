//! ダメージと破壊の効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Keywords, Phase, Pick, Seat, ViewEvent};

/// 《文面:10552310》
/// 体力が同じなら両方のリーダーが3ダメージを受ける《カードQ&A:10552310#2》 《FAQ:udlluoqbi65s》。
/// 体力が異なれば低いほうだけに3ダメージを与える [rule:damage.lowest-life-leaders]。
#[test]
fn cruel_burst_damages_the_leaders_with_the_lowest_life() {
    let db = common::card_db();

    // 体力が同じなら、両方のリーダーが3ダメージを受ける。
    let mut g = setup(&db, &[CRUEL_BURST], 2);
    common::player_mut(&mut g, Seat::First).life = 20;
    common::player_mut(&mut g, Seat::Second).life = 20;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 17);
    assert_eq!(g.player(Seat::Second).life, 17);

    // 先攻の体力が低ければ先攻だけ3ダメージ。
    let mut g = setup(&db, &[CRUEL_BURST], 2);
    common::player_mut(&mut g, Seat::First).life = 15;
    common::player_mut(&mut g, Seat::Second).life = 20;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 12);
    assert_eq!(g.player(Seat::Second).life, 20);

    // 後攻の体力が低ければ後攻だけ3ダメージ。
    let mut g = setup(&db, &[CRUEL_BURST], 2);
    common::player_mut(&mut g, Seat::First).life = 20;
    common::player_mut(&mut g, Seat::Second).life = 15;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 20);
    assert_eq!(g.player(Seat::Second).life, 12);
}

/// リーダーの体力が自分19・相手20なら、自分のリーダーだけが3ダメージを受ける《カードQ&A:10552310#1》 《FAQ:30z8mmi41f1》。
#[test]
fn cruel_burst_hits_only_the_lower_leader_at_nineteen() {
    let db = common::card_db();
    let mut g = setup(&db, &[CRUEL_BURST], 2);
    common::player_mut(&mut g, Seat::First).life = 19;
    common::player_mut(&mut g, Seat::Second).life = 20;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 16);
    assert_eq!(g.player(Seat::Second).life, 20);
}

/// 《文面:10151150》
/// 2枚引いて2ダメージを受け、進化で6ダメージを与える。
#[test]
fn forbidden_demon_draws_and_damages() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151150], 5);
    common::set_deck(&mut g, Seat::First, &[QUICKBLADER; 10]);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 7)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).hand.len(), 2, "two cards drawn");
    assert_eq!(g.player(Seat::First).life, 18, "the leader takes 2 damage");
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        1,
        "6 damage to the 7-life follower"
    );
}

/// 《文面:10151310》
/// 2つの選択枠で1枚ずつ選ぶと、両方が破壊される。
#[test]
fn death_swing_destroys_one_on_each_side() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151310], 1);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.phase, Phase::Choosing(Seat::First));
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert!(
        g.player(Seat::First).board.is_empty(),
        "the allied follower is destroyed"
    );
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the enemy follower is destroyed"
    );
}

/// 《文面:10154130》
/// 相手のフォロワーに7ダメージを割りふり、進化で両方のリーダーに3ダメージを与える。
#[test]
fn aragavi_split_damage_and_leader_damage() {
    let db = common::card_db();
    let mut g = setup(&db, &[10154130], 5);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1), unit(701, QUICKBLADER, 1, 10)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 1-life follower is destroyed");
    assert_eq!(opp.board[0].life, 4, "the remaining 6 damage");
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, 17);
    assert_eq!(g.player(Seat::Second).life, 17);
}

/// 《文面:10351120》
/// 2枚を破壊し、自分のリーダーが4ダメージを受ける。
#[test]
fn bubble_princess_destroys_two_and_hurts_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[10351120], 8);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1), unit(701, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    assert!(g.player(Seat::Second).board.is_empty());
    assert_eq!(g.player(Seat::First).life, 16);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::STORM)
    );
}

/// 《文面:10351310》
/// 選ばれた2枚にちょうど2ダメージずつ入り、同じ1枚に4ダメージは入らない。相手のリーダーにも2ダメージが入る。
#[test]
fn tyrant_march_damages_two_picked_and_the_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[10351310], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 10),
        unit(701, QUICKBLADER, 1, 10),
        unit(702, QUICKBLADER, 1, 10),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    let lost: i32 = opp.board.iter().map(|u| 10 - u.life).sum();
    assert_eq!(lost, 4, "2 damage to each of two followers");
    assert!(
        opp.board.iter().all(|u| u.life == 8 || u.life == 10),
        "no follower takes 4 damage"
    );
    assert_eq!(opp.life, 18);
}

/// 《文面:10953110》
///
/// フォロワーの破壊より先に両方のリーダーがダメージを受ける [rule:damage.followers-and-all-leaders]。
#[test]
fn fierce_vice_captain_damages_the_followers_and_the_leaders_in_one_step() {
    let db = common::card_db();
    let mut g = setup(&db, &[10953110], 6);
    common::player_mut(&mut g, Seat::First).life = 20;
    common::player_mut(&mut g, Seat::Second).life = 20;
    let follower = unit(700, QUICKBLADER, 1, 1);
    let follower_id = follower.id;
    common::player_mut(&mut g, Seat::Second).board = vec![follower];

    let moments = g
        .step_recording(&db, Action::Play { hand: 0 })
        .expect("the card is playable");
    let events: Vec<ViewEvent> = moments.iter().map(|moment| moment.event).collect();
    let index = |predicate: &dyn Fn(&ViewEvent) -> bool| {
        events
            .iter()
            .position(predicate)
            .expect("the event is recorded")
    };
    let destroyed =
        index(&|event| matches!(*event, ViewEvent::Destroyed { unit, .. } if unit == follower_id));
    for seat in [Seat::First, Seat::Second] {
        let leader = index(
            &|event| matches!(*event, ViewEvent::LeaderDamaged { seat: damaged, amount: 3 } if damaged == seat),
        );
        assert!(
            leader < destroyed,
            "{seat:?}: the leader takes damage before the follower is destroyed"
        );
    }
    assert_eq!(g.player(Seat::First).life, 17);
    assert_eq!(g.player(Seat::Second).life, 17);
}

// (card:11151110) は出すと自分のリーダーに1ダメージ。【突進】で攻撃して破壊されると、相手のリーダーに5ダメージ。
#[test]
fn snowball_scamps_hurts_its_leader_and_then_the_enemy_leader() {
    let db = common::card_db();
    let mut g = setup(&db, &[SNOWBALL_SCAMPS], 7);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 3, 20)];
    let own = g.player(Seat::First).life;
    let enemy = g.player(Seat::Second).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::First).life, own - 1);
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(g.player(Seat::Second).life, enemy - 5);
}

// (card:11151120) は相手のフォロワー1枚を破壊し、【守護】を持つ。
#[test]
fn frozen_depths_fiend_destroys_the_chosen_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[FROZEN_FIEND], 6);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(950, QUICKBLADER, 1, 20), unit(951, QUICKBLADER, 1, 30)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(1))).unwrap();
    let lives: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(lives, vec![20]);
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::WARD)
    );
}

// (card:11151310) は相手のフォロワー1枚に4ダメージ、自分のリーダーに1ダメージ。
// 選べる相手がいなければプレイできない [rule:choose.not-enough]。
#[test]
fn bladebound_deals_4_and_1_and_needs_a_target() {
    let db = common::card_db();
    let mut g = setup(&db, &[BLADEBOUND], 1);
    assert!(!g.legal_actions(&db).contains(&Action::Play { hand: 0 }));
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 1, 5)];
    let own = g.player(Seat::First).life;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 1);
    assert_eq!(g.player(Seat::First).life, own - 1);
}

/// 7ダメージを割りふるときは、相手の場に出た順に右端から各フォロワーの体力を上限に与える。
/// 体力3・3・2なら3・3・1 《カードQ&A:10154130#1》 [rule:order.board]。
#[test]
fn aragavi_splits_the_damage_from_the_oldest_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[10154130], 5);
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(700, QUICKBLADER, 1, 3),
        unit(701, QUICKBLADER, 1, 3),
        unit(702, QUICKBLADER, 1, 2),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1);
    assert_eq!(opp.board[0].id, common::test_id(702), "the newest survives");
    assert_eq!(opp.board[0].life, 1);
}

/// 両方のリーダーの体力が3のときに【進化時】が働くと、相手の勝ち 《カードQ&A:10154130#2》。
#[test]
fn aragavi_evolve_at_three_life_each_gives_the_opponent_the_win() {
    let db = common::card_db();
    let mut g = setup(&db, &[10154130], 5);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    common::player_mut(&mut g, Seat::First).life = 3;
    common::player_mut(&mut g, Seat::Second).life = 3;
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        g.phase,
        cardsim_core::Phase::Over(cardsim_core::Outcome::Win(Seat::Second))
    );
}

/// 超進化したフォロワーは持ち主のターン中は能力で破壊されないので、(card:10151310) で選んでも残る 《FAQ:t-hyxlu2sx9》。
#[test]
fn death_swing_does_not_destroy_the_own_super_evolved_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[10151310], 1);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 1)];
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(cardsim_core::Pick::Ally(0)))
        .unwrap();
    g.step(&db, Action::Choose(cardsim_core::Pick::Enemy(0)))
        .unwrap();
    assert_eq!(g.player(Seat::First).board.len(), 1);
    assert!(g.player(Seat::Second).board.is_empty());
}
