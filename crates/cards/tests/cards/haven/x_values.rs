//! Xを数えて働く効果。

use super::*;
use crate::common;

/// 《文面:10163110》
///
/// Xは破壊したアミュレットの枚数。フォロワーとリーダーにそれぞれXを与える。
#[test]
fn skullfain_destroys_amulets_and_deals_x_to_each() {
    let db = common::card_db();
    let mut g = setup(&db, &[10163110], 6);
    common::player_mut(&mut g, Seat::First).board = vec![
        amulet(600, GENTLE_CHURCH, Some(3)),
        amulet(601, TEMPLE, Some(4)),
    ];
    common::player_mut(&mut g, Seat::Second).board =
        vec![unit(700, QUICKBLADER, 1, 5), unit(701, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert_eq!(me.board.len(), 1, "both amulets were destroyed");
    assert_eq!(me.board[0].card, CardId::new(10163110));
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 2);
    assert_eq!(
        (opp.board[0].life, opp.board[1].life),
        (3, 3),
        "X = 2 to each follower"
    );
    assert_eq!(opp.life, 18, "X = 2 to the leader");
}

/// 《文面:10262310》
///
/// +0/+1した後の体力がX。
#[test]
fn divine_guard_buffs_and_damages_by_the_chosen_life() {
    let db = common::card_db();
    let mut g = setup(&db, &[10262310], 1);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, PALADIN)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, QUICKBLADER, 1, 5)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();
    assert_eq!(g.player(Seat::First).board[0].life, 3, "+0/+1");
    assert_eq!(
        g.player(Seat::Second).board[0].life,
        2,
        "X = the chosen follower's life 3"
    );
}
