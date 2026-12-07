//! 【ファンファーレ】で相手のカードを消滅させる効果。

use super::*;
use crate::common;

/// 《文面:10262120》
///
/// 消滅なので墓場に置かれない。
#[test]
fn fastidious_judge_fanfare_banishes() {
    let db = common::card_db();
    let mut g = setup(&db, &[10262120], 5);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 5, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty());
    assert_eq!(opp.cemetery, 0, "banished cards do not go to the cemetery");
}
