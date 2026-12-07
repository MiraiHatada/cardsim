//! 【融合】の条件で変わる効果。

use super::*;
use crate::common;
use crate::common::card_db;

// 《文面:10323310》
//
// 【融合】していれば1枚引く。
#[test]
fn returning_sword_flash_damages_and_draws_only_when_fused() {
    let db = card_db();

    // 融合していない：引かない。
    let mut g = evolvable_game(&db, &[RETURNING_SWORD_FLASH], 2);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(hand_ids(&g, Seat::First), vec![GOLDEN_SWORD]);
    assert_eq!(g.player(Seat::Second).board[0].life, 7, "2 damage");

    // 財宝を融合していた：1枚引く。
    let mut g = evolvable_game(&db, &[RETURNING_SWORD_FLASH, GOLDEN_CUP], 4);
    common::player_mut(&mut g, Seat::Second).board = vec![follower(700, QUICKBLADER, 1, 9)];
    g.step(&db, Action::Fuse { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(1))).unwrap();
    if g.legal_actions(&db).contains(&Action::Choose(Pick::Done)) {
        g.step(&db, Action::Choose(Pick::Done)).unwrap();
    }
    let hand_after_fuse = hand_ids(&g, Seat::First);
    assert_eq!(
        hand_after_fuse,
        vec![RETURNING_SWORD_FLASH],
        "one loot card was fused"
    );
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let hand = hand_ids(&g, Seat::First);
    assert_eq!(hand.len(), 2, "a golden sword and one drawn card");
    assert!(hand.contains(&GOLDEN_SWORD));
}
