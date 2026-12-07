//! Xを使う効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Keywords, Seat};

/// 《文面:10253120》
/// 他のフォロワーが2枚いるので、攻撃力が3になる。
#[test]
fn excella_buff_x_counts_other_followers() {
    let db = common::card_db();
    let mut g = setup(&db, &[10253120], 4);
    common::player_mut(&mut g, Seat::First).board =
        vec![unit(600, QUICKBLADER, 1, 1), unit(601, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board[2].atk, 3, "1 plus the other two followers");
    assert_eq!(me.board[2].life, 3);
    assert_eq!(me.life, 18);
    assert!(me.board[2].keywords.contains(Keywords::STORM));
}
