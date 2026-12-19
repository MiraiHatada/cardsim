//! ダメージと破壊の効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Keywords, Phase, Pick, Seat};

/// 《文面:10552310》
/// 体力が同じなら両方のリーダーが3ダメージを受ける《カードQ&A:10552310#2》。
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

/// リーダーの体力が自分19・相手20なら、自分のリーダーだけが3ダメージを受ける《カードQ&A:10552310#1》。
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
