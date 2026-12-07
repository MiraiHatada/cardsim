//! 与えられたテキストを使うカード（`Effect::GrantText`）。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, CardId, Pick, Seat};

#[test]
fn reaper_exorcism_grants_last_words_summoning_a_copy() {
    let db = common::card_db();

    let mut g = setup(&db, &[REAPER_EXORCISM], 2);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    // 相手の巨大なフォロワーを攻撃して破壊される。
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();

    // 破壊されると、破壊されたフォロワーと同じカードが1枚だけ場に出る。
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1);
    assert_eq!(me.board[0].card, CardId::new(QUICKBLADER));
}
