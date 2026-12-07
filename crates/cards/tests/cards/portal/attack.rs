//! 攻撃と交戦。

use super::*;
use crate::common;

/// 《文面:90074130》
///
/// 交戦の前に6ダメージを与えるので、相手の反撃を受けない。
#[test]
fn victoria_attack_deals_its_attack_before_combat() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, VICTORIA)];
    common::player_mut(&mut g, Seat::Second).board = vec![unit(700, common::QUICKBLADER, 3, 5, 0)];
    assert!(
        g.player(Seat::First).board[0]
            .keywords
            .contains(Keywords::RUSH),
        "rush"
    );
    attack_follower(&mut g, &db, 0, 0);
    assert!(
        g.player(Seat::Second).board.is_empty(),
        "6 damage to 5 life"
    );
    assert_eq!(
        g.player(Seat::First).board[0].life,
        1,
        "no counterattack because it died before combat"
    );
}
