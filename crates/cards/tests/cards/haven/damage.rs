//! ダメージを与える効果。

use super::*;
use crate::common;

/// 《文面:10161310》
///
/// 3ダメージで1枚だけ残り、(card:90061110) が場に出る。
#[test]
fn feather_rain_damages_and_summons_a_falcon() {
    let db = common::card_db();
    let mut g = setup(&db, &[10161310], 6);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 2, 5), unit(701, QUICKBLADER, 1, 3)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 3-life follower is destroyed");
    assert_eq!(opp.board[0].life, 2);
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(HOLY_FALCON));
}

/// 《文面:10164120》
///
/// 6ダメージと、他のフォロワーへの+2/+4。
#[test]
fn jeanne_damages_enemies_and_buffs_others() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164120], 7);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5), unit(701, QUICKBLADER, 1, 6)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "6 damage destroys both"
    );
    let me = g.player(Seat::First);
    assert_eq!((me.board[0].atk, me.board[0].life), (3, 5), "+2/+4");
    let jeanne = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(10164120))
        .expect("jeanne");
    assert_eq!((jeanne.atk, jeanne.life), (6, 6), "it is not buffed");
    assert!(jeanne.keywords.contains(Keywords::WARD), "ward");
}

/// 《文面:10361310》
///
/// エンハンスでなければ3ダメージだけ。
#[test]
fn saint_flash_damages_all() {
    let db = common::card_db();
    let mut g = setup(&db, &[10361310], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
    assert!(g.player(Seat::First).hand.is_empty(), "does not draw");
}

// (card:11162310) は両方の場の攻撃力最大のフォロワー1枚だけを破壊する [rule:random.highest-attack-both]。
#[test]
fn punishment_from_above_destroys_one_of_the_strongest_followers() {
    let db = common::card_db();
    // 最大が自分の場にしかなければ、自分のフォロワーが破壊される。
    let mut g = setup(&db, &[PUNISHMENT], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 7, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(950, QUICKBLADER, 5, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(g.player(Seat::First).board.is_empty());
    assert_eq!(g.player(Seat::Second).board.len(), 1);

    // 最大が同点なら、どちらか1枚。攻撃力の小さいフォロワーは残る。
    let mut g = setup(&db, &[PUNISHMENT], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 5, 1)];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(950, QUICKBLADER, 5, 1), unit(951, QUICKBLADER, 3, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let first = g.player(Seat::First).board.len();
    let second = g.player(Seat::Second).board.len();
    assert_eq!(first + second, 2);
    assert!(g.player(Seat::Second).board.iter().any(|u| u.atk == 3));
}
