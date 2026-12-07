//! 攻撃力・体力を特定の値にする効果と、+されたときの扱い。

use super::*;
use crate::common;

/// 攻撃力や体力を特定の値にする能力では「+されたとき」は働かない。(card:10113110) の「体力1になる」でも回復しない。
/// 《カードQ&A:10361120》
#[test]
fn saint_paladin_member_ignores_set_stats() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 10361120)];
    common::player_mut(&mut g, Seat::First).life = 15;
    let p2 = common::player_mut(&mut g, Seat::Second);
    p2.max_pp = 10;
    p2.pp = 10;
    p2.hand = vec![
        common::make_hand_card(700, QUICKBLADER),
        common::make_hand_card(701, QUICKBLADER),
        common::make_hand_card(702, QUICKBLADER),
        common::make_hand_card(703, 10113110), // (card:10113110) 【コンボ_3】
    ];
    g.step(&db, Action::EndTurn).unwrap(); // 相手のターンへ
    assert_eq!(g.phase, cardsim_core::Phase::Main(Seat::Second));
    for _ in 0..3 {
        g.step(&db, Action::Play { hand: 0 }).unwrap();
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();
    assert_eq!(g.player(Seat::First).board[0].life, 1, "its life becomes 1");
    assert_eq!(
        g.player(Seat::First).life,
        15,
        "setting stats does not count as being buffed"
    );
}

/// 《文面:11061310》
#[test]
fn solitary_training_buffs_and_gives_barrier() {
    let db = common::card_db();
    let mut g = setup(&db, &[11061310], 3);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];

    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Ally(0))).unwrap();

    let chosen = &g.player(Seat::First).board[0];
    assert_eq!((chosen.atk, chosen.life), (3, 3), "+2/+2");
    assert!(chosen.keywords.contains(Keywords::BARRIER), "and barrier");
}
