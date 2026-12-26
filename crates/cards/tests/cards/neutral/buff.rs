//! フォロワーの攻撃力・体力を変える効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Keywords, OptionProgress, Phase, Pick, Seat};

/// 《文面:10201310》
/// 相手のフォロワーも選べる。
#[test]
fn reverse_change_buffs_and_lowers() {
    let db = common::card_db();
    let mut g = setup(&db, &[10201310], 2);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 2, 6, Keywords::NONE)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].atk, opp.board[0].life), (4, 4), "+2/-2");
}

/// 《文面:10301110》
/// 相手のフォロワーも選べる。
#[test]
fn drying_apostle_gives_another_follower_plus_four_minus_four() {
    let db = common::card_db();
    let mut g = setup(&db, &[10301110], 4);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 2, 6, Keywords::NONE)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].atk, opp.board[0].life), (6, 2), "+4/-4");
}

/// 《文面:10902110》
#[test]
fn blade_angel_buffs_two_followers() {
    let db = card_db();
    let mut game = common::init_game(&db);

    let p1 = common::player_mut(&mut game, Seat::First);
    p1.pp = 7;
    p1.max_pp = 7;
    p1.hand.clear();
    p1.hand.push(common::make_hand_card(1, 10902110));
    p1.board.clear();
    p1.board.push(common::make_unit(
        10,
        10021110,
        CardKind::Follower,
        1,
        1,
        Keywords::NONE,
        1,
    ));
    p1.board.push(common::make_unit(
        20,
        10021110,
        CardKind::Follower,
        2,
        2,
        Keywords::NONE,
        1,
    ));

    game.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    game.step(&db, Action::Choose(Pick::Ally(1))).unwrap();
    assert_eq!(game.phase, Phase::Main(Seat::First));

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 3);
    assert_eq!(p1.board[0].atk, 4); // 1 + 3
    assert_eq!(p1.board[0].life, 4); // 1 + 3
    assert_eq!(p1.board[1].atk, 5); // 2 + 3
    assert_eq!(p1.board[1].life, 5); // 2 + 3
    assert_eq!(p1.board[2].atk, 6);
    assert_eq!(p1.board[2].life, 6);
}

/// 《文面:11101310》
/// スペルは選べない。体力の増加はフォロワーをプレイしても残る。
#[test]
fn escort_duty_raises_the_life_of_a_follower_in_hand() {
    let db = card_db();
    let mut g = setup(&db, &[11101310, 11103310, 10001110], 1);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert!(
        !g.legal_actions(&db)
            .contains(&Action::Choose(Pick::Hand(0)))
    );
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    common::player_mut(&mut g, Seat::First).pp = 2;
    g.step(&db, Action::Play { hand: 1 }).unwrap();
    let fighter = &g.player(Seat::First).board[0];
    assert_eq!((fighter.atk, fighter.life), (2, 4));
}

/// 《文面:11104120》
/// 自身のプレイでは働かず、3つの能力を使い切った後も働かない。
#[test]
fn gabriel_blesses_the_next_three_followers_in_order() {
    let db = card_db();
    let goblin = GOBLIN.raw();
    let mut g = setup(&db, &[11104120, goblin, goblin, goblin, goblin], 10);
    for _ in 0..5 {
        g.step(&db, Action::Play { hand: 0 }).unwrap();
    }
    let board = &g.player(Seat::First).board;
    let seen: Vec<_> = board[1..]
        .iter()
        .map(|u| {
            (
                u.atk,
                u.life,
                u.keywords.contains(Keywords::RUSH),
                u.keywords.contains(Keywords::WARD),
                u.keywords.contains(Keywords::BARRIER),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (1, 2, true, false, false),
            (1, 2, false, true, true),
            (4, 5, false, false, false),
            (1, 2, false, false, false),
        ]
    );
}

/// (card:11104120) の選択肢は順に働き、3つすべてが働くと次の番号は無い [rule:mode.sequential-unused]。
#[test]
fn gabriel_reports_the_next_and_the_used_options() {
    let db = card_db();
    let goblin = GOBLIN.raw();
    let mut g = setup(&db, &[11104120, goblin, goblin, goblin], 10);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let gabriel = g.player(Seat::First).board[0].id;
    let progress = |next, spent| Some(OptionProgress { next, spent });
    assert_eq!(g.option_progress(&db, gabriel), progress(Some(0), 0));

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let first = &g.player(Seat::First).board[1];
    assert!(first.keywords.contains(Keywords::RUSH), "（1）");
    assert_eq!(g.option_progress(&db, gabriel), progress(Some(1), 0b001));

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let second = &g.player(Seat::First).board[2];
    assert!(second.keywords.contains(Keywords::BARRIER), "（2）");
    assert_eq!(g.option_progress(&db, gabriel), progress(Some(2), 0b011));

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let third = &g.player(Seat::First).board[3];
    assert_eq!((third.atk, third.life), (4, 5), "（3）");
    assert_eq!(g.option_progress(&db, gabriel), progress(None, 0b111));
}
