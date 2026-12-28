//! 与えられたテキストとキーワード。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10412120》
#[test]
fn anthurium_gives_barrier_to_all_followers() {
    let db = card_db();
    let mut game = setup_game(&db);
    add_follower(&mut game, Seat::First, 101, QUICKBLADER, 1, 1);
    give_hand(&mut game, Seat::First, ANTHURIUM);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.board.len(), 2);
    assert!(p1.board[0].keywords.contains(Keywords::BARRIER));
    assert!(p1.board[1].keywords.contains(Keywords::BARRIER));
}

/// 《文面:10214120》
#[test]
fn rimarga_locks_two_followers() {
    let db = card_db();
    let mut g = setup_hand(&db, &[RIMARGA], 7);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 1), unit(701, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    choose_first(&mut g, &db);
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 2, "both can be chosen");
    for u in &opp.board {
        assert!(
            u.keywords.contains(Keywords::CANNOT_ATTACK),
            "the chosen two cannot attack"
        );
    }
}

/// 《文面:10214120》
///
/// 与えたテキストの「自分」は持ち主から読み、自分と相手のターン終了時に働く [rule:text.works-as-holder] 《カードQ&A:10214120》。
#[test]
fn rimarga_grants_the_damage_text_that_works_at_both_turn_ends() {
    let db = card_db();
    let mut g = setup_hand(&db, &[RIMARGA], 10);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5), unit(701, QUICKBLADER, 1, 6)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    choose_first(&mut g, &db);
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    choose_first(&mut g, &db);
    let opp = g.player(Seat::Second);
    for (i, u) in opp.board.iter().enumerate() {
        assert_eq!(
            u.granted.len(),
            1,
            "a text is granted to each of the two ({i})"
        );
    }

    // 自分のターン終了時: 与えた2枚がそれぞれ1ダメージを「自分のリーダー」= 持ち主のリーダーに与え、そのフォロワー自身に2ダメージ。
    // したがってリーダーは2、フォロワーはそれぞれ2。
    let before_leader = g.player(Seat::Second).life;
    let rimarga_life = g.player(Seat::First).board[0].life;
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(
        g.player(Seat::First).board[0].life,
        rimarga_life,
        "the card that gave the text does not damage itself"
    );
    assert_eq!(
        g.player(Seat::Second).life,
        before_leader - 2,
        "1 damage to the own leader from each of the two"
    );
    let opp = g.player(Seat::Second);
    assert_eq!(
        (opp.board[0].life, opp.board[1].life),
        (3, 4),
        "2 damage to this"
    );

    // 相手のターン終了時にも働き、リーダーにさらに2ダメージ。
    g.step(&db, Action::EndTurn).unwrap();
    assert_eq!(g.player(Seat::Second).life, before_leader - 4);
    let opp = g.player(Seat::Second);
    assert_eq!((opp.board[0].life, opp.board[1].life), (1, 2));
}

/// 超進化したフォロワーは持ち主のターン中、付与された能力によるターン終了時のダメージも受けない 《FAQ:0lzxxcjw_l_0》。
#[test]
fn a_super_evolved_follower_takes_no_damage_from_the_granted_turn_end_text() {
    let db = card_db();
    let mut g = setup_hand(&db, &[RIMARGA], 10);
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 10), unit(701, QUICKBLADER, 1, 10)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    choose_first(&mut g, &db);
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    choose_first(&mut g, &db);
    g.step(&db, Action::EndTurn).unwrap();
    common::player_mut(&mut g, Seat::Second).sep = 1;
    g.step(&db, Action::SuperEvolve { unit: 0 }).unwrap();
    let before: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    let leader = g.player(Seat::Second).life;
    g.step(&db, Action::EndTurn).unwrap();
    let after: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(after, vec![before[0], before[1] - 2]);
    assert_eq!(g.player(Seat::Second).life, leader - 2);
}
