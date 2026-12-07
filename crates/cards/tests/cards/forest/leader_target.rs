//! フォロワーとリーダーのどちらを対象にするか。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:90014310》
///
/// フォロワーにもリーダーにも選べる。
#[test]
fn rose_flash_hits_a_follower_or_the_leader() {
    let db = card_db();
    let mut g = setup_hand(&db, &[ROSE_FLASH], 1);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::Second).board[0].life, 2);

    let mut g = setup_hand(&db, &[ROSE_FLASH], 1);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::EnemyLeader)).unwrap();
    assert_eq!(
        g.player(Seat::Second).life,
        17,
        "the enemy leader takes 3 damage"
    );
}
