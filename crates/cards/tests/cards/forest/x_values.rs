//! Xを使うカード。

use super::*;
use crate::common;
use crate::common::card_db;

/// 《文面:10111130》
///
/// 手札9枚でプレイすると9回復する 《カードQ&A:10111130》。
/// プレイしたカードは手札から抜け、この能力で引いたカードも数える。
#[test]
fn deep_fairy_beast_heals_by_the_hand_count() {
    let db = card_db();
    let mut hand = vec![DEEP_FAIRY_BEAST];
    hand.extend(std::iter::repeat_n(FAIRY, 8));
    let mut g = setup_hand(&db, &hand, 8);
    common::set_deck(&mut g, Seat::First, &[FAIRY; 10]);
    common::player_mut(&mut g, Seat::First).life = 5;
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First).len(),
        9,
        "8 plus the one drawn by this ability (hand limit 9)"
    );
    assert_eq!(g.player(Seat::First).life, 14, "healed by 9");
}

/// 《文面:10113120》
///
/// 体力3・3・2の3枚でXが7なら、古いフォロワーから3・3・1ダメージ 《カードQ&A:10113120》。
#[test]
fn backwood_splits_damage_by_the_hand_count() {
    let db = card_db();
    // 手札6枚でプレイ → 5枚 + ファンファーレの2枚 = 7。
    let mut hand = vec![BACKWOOD];
    hand.extend(std::iter::repeat_n(FAIRY, 5));
    let mut g = setup_hand(&db, &hand, 5);
    common::set_deck(&mut g, Seat::First, &[FAIRY; 10]);
    for (i, life) in [3, 3, 2].into_iter().enumerate() {
        add_follower(&mut g, Seat::Second, 700 + i as u32, QUICKBLADER, 1, life);
    }
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        hand_ids(&g, Seat::First).len(),
        7,
        "two cards are drawn by the fanfare"
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    let foe = stats(&g, Seat::Second);
    assert_eq!(
        foe,
        vec![(1, 1)],
        "3 and 3 damage destroy two, and the last has 1"
    );
}

/// 《文面:10114130》
///
/// 手札の妖精フォロワー2枚で2回読む。
#[test]
fn amatsu_counts_fairies_in_the_hand_twice() {
    let db = card_db();
    let mut g = setup_hand(&db, &[AMATSU, FAIRY, FAIRY], 3);
    add_follower(&mut g, Seat::Second, 700, QUICKBLADER, 1, 3);
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    assert_eq!(
        stats(&g, Seat::First),
        vec![(4, 4)],
        "2/2 plus two fairy followers"
    );
    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    assert_eq!(
        stats(&g, Seat::Second),
        vec![(1, 1)],
        "1 damage twice while two fairy followers stay in the hand"
    );
}

// Xは解決時の攻撃力（3）。この能力の【コンボ】+1はXを増やさず、コンボのカウンターだけを増やす [rule:combo.count]。
#[test]
fn dust_daze_weakens_by_its_own_attack() {
    let db = card_db();
    let mut g = setup_with(&db, &[DUST_DAZE], QUICKBLADER, 42);
    common::player_mut(&mut g, Seat::Second).board = vec![unit(9003, QUICKBLADER, 4, 4)];
    play(&mut g, &db, DUST_DAZE);
    choose(&mut g, &db, Pick::Enemy(0));
    let e = &g.player(Seat::Second).board[0];
    assert_eq!((e.atk, e.life), (4, 1), "-0/-3 (X is its attack, 3)");
    assert_eq!(
        g.player(Seat::First).combo,
        2,
        "1 from the play and 1 from the combo bonus"
    );
}

// 《文面:10811110》
//
// Xは解決時の差。自分の場にいるフォロワーの数にはプレイしたこのカード自身も含む [rule:cond.board-difference-at-resolve]。
#[test]
fn marlon_destroys_the_difference() {
    let db = card_db();
    let mut g = setup_with(&db, &[MARLON], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![unit(9001, QUICKBLADER, 1, 1)];
        common::player_mut(&mut g, Seat::Second).board = vec![
            unit(9003, QUICKBLADER, 2, 2),
            unit(9004, QUICKBLADER, 2, 2),
            unit(9005, QUICKBLADER, 2, 2),
        ];
    }
    play(&mut g, &db, MARLON);
    // 自分の場は2体（素のフォロワーとプレイしたこのカード）、相手は3体 → X = 1。
    assert_eq!(
        g.player(Seat::Second).board.len(),
        2,
        "only one is destroyed"
    );
    assert_eq!(
        g.player(Seat::Second).tally.destroyed_followers,
        vec![CardId::new(QUICKBLADER)]
    );
    assert_eq!(g.player(Seat::Second).cemetery, 1);
}

// 相手の場に(card:90011110) が5枚いる状態で、空の自分の場に(card:10811110) を出す。
// 自身も数えるので `X = 5 - 1 = 4` となり、相手のフォロワーは1枚残る《カードQ&A:10811110》 [rule:cond.board-difference-at-resolve]。
#[test]
fn marlon_destroys_four_when_five_fairies_face_an_empty_board() {
    let db = card_db();
    let mut g = setup_with(&db, &[MARLON], QUICKBLADER, 42);
    for i in 0..5 {
        add_follower_with_tribes(
            &mut g,
            Seat::Second,
            700 + i,
            FAIRY,
            1,
            1,
            cardsim_core::Tribes::PIXIE,
        );
    }
    assert!(g.player(Seat::First).board.is_empty());
    play(&mut g, &db, MARLON);
    let opp = g.player(Seat::Second);
    assert_eq!(opp.board.len(), 1, "X = 5 - 1 = 4");
    assert_eq!(opp.board[0].card, CardId::new(FAIRY));
}

// Xが0以下なら何も破壊しない [rule:cond.board-difference-at-resolve]。
#[test]
fn marlon_does_nothing_when_the_difference_is_not_positive() {
    let db = card_db();
    let mut g = setup_with(&db, &[MARLON], QUICKBLADER, 42);
    {
        let me = common::player_mut(&mut g, Seat::First);
        me.board = vec![
            unit(9001, QUICKBLADER, 1, 1),
            unit(9002, QUICKBLADER, 1, 1),
            unit(9003, QUICKBLADER, 1, 1),
            unit(9004, QUICKBLADER, 1, 1),
        ];
        common::player_mut(&mut g, Seat::Second).board = vec![unit(9005, QUICKBLADER, 2, 2)];
    }
    play(&mut g, &db, MARLON);
    // 自分5体（4 + プレイしたこのカード）、相手1体 → X = -4。
    assert_eq!(
        g.player(Seat::Second).board.len(),
        1,
        "nothing is destroyed"
    );
    assert_eq!(g.player(Seat::Second).cemetery, 0);
}

// 《文面:11111110》
// 自身は数えず、アミュレットも数える。
#[test]
fn dress_up_elf_adds_two_fairies_and_grows_by_the_other_cards() {
    let db = card_db();
    let mut g = setup_hand(&db, &[11111110], 2);
    step(&mut g, &db, Action::Play { hand: 0 });
    assert_eq!(hand_ids(&g, Seat::First), [FAIRY, FAIRY]);

    add_follower(&mut g, Seat::First, 701, QUICKBLADER, 1, 1);
    add_unit(
        &mut g,
        Seat::First,
        702,
        10002210,
        CardKind::Amulet,
        0,
        0,
        Keywords::NONE,
        Evolution::None,
    );
    step(&mut g, &db, Action::Evolve { unit: 0 });
    // 進化で3/3になり、場の他のカード2枚で5/5になる。
    assert_eq!(stats(&g, Seat::First)[0], (5, 5));
}
