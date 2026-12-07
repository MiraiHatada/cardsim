//! リーダーが持つクレスト。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use crate::common::card_db;
use cardsim_core::{Action, CardKind, Evolution, Keywords, Seat};

/// 《文面:10204122》
#[test]
fn grimnir_crest_needs_a_super_evolved_follower() {
    let db = card_db();
    let mut game = common::init_game(&db);
    hold_crest(
        &mut game,
        Seat::First,
        800 + GRIMNIR_CREST % 100,
        GRIMNIR_CREST,
        None,
    );
    common::player_mut(&mut game, Seat::Second).board = vec![common::make_unit(
        900,
        QUICKBLADER,
        CardKind::Follower,
        1,
        5,
        Keywords::NONE,
        0,
    )];
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 5);
    game.step(&db, Action::EndTurn).unwrap();
    let mut u = board_card(&db, 601, QUICKBLADER);
    u.evolution = Evolution::SuperEvolved;
    common::player_mut(&mut game, Seat::First).board = vec![u];
    game.step(&db, Action::EndTurn).unwrap();
    assert_eq!(game.player(Seat::Second).board[0].life, 3);
}
