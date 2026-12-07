//! Xの値を決める効果。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10324110》
//
// Xは融合した種類の数。
#[test]
fn usurping_successor_hits_by_the_number_of_fused_kinds() {
    let db = card_db();

    let mut g = evolvable_game(&db, &[USURPING_SUCCESSOR, GOLDEN_CUP], 6);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Fuse { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    if g.legal_actions(&db).contains(&Action::Choose(Pick::Done)) {
        g.step(&db, Action::Choose(Pick::Done)).unwrap();
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 8, "one kind, so 1 damage");
    assert_eq!(opp.life, 19);

    // 融合していない：X = 0でダメージなし。
    let mut g = evolvable_game(&db, &[USURPING_SUCCESSOR], 6);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board[0].life, 9, "X is 0");
    assert_eq!(opp.life, 20);
}
