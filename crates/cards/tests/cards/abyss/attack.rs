//! 【攻撃時】の効果。

use super::*;
use crate::common;
use crate::common::QUICKBLADER;
use cardsim_core::{Action, Keywords, Seat};

/// 《文面:10154120》
/// 攻撃した相手は破壊され、自身は交戦ダメージを受けない。
#[test]
fn medusa_attack_destroys_the_engaged_follower() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let medusa = board_card(&db, 10154120);
    assert!(medusa.keywords.contains(Keywords::TRIPLE_ATTACK));
    common::player_mut(&mut g, Seat::First).board = vec![medusa];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 10, 10)];
    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Follower(0),
        },
    )
    .unwrap();
    let me = g.player(Seat::First);
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the engaged follower is destroyed"
    );
    assert_eq!(me.board[0].life, 7, "no combat damage is taken");
}

/// 《文面:11052120》
#[test]
fn restless_centaur_uses_necromancy_on_attack() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![card_on_board(&db, 600, 11052120)];
    me.cemetery = 4;
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 6), unit(701, QUICKBLADER, 1, 3)];

    g.step(
        &db,
        Action::Attack {
            attacker: 0,
            target: cardsim_core::Target::Leader,
        },
    )
    .unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.cemetery, 0, "4 cemetery spent");
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "the 3-life follower is destroyed");
    assert_eq!(opp.board[0].life, 2, "4 damage to the other");
}
