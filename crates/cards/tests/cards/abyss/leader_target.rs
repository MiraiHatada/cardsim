//! 相手のフォロワーかリーダーを選ぶ効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Pick, Seat};

/// 《文面:10153310》
/// どちらを選んでも自分のリーダーは2ダメージを受ける。
#[test]
fn snake_god_wrath_follower_or_leader() {
    let db = common::card_db();

    let mut g = setup(&db, &[10153310], 2);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);
    assert_eq!(g.player(Seat::First).life, 18);

    let mut g = setup(&db, &[10153310], 2);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();
    assert_eq!(g.player(Seat::Second).life, 17);
    assert_eq!(g.player(Seat::First).life, 18);
}
