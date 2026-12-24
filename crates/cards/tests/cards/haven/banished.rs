//! 相手のフォロワーの消滅と、消滅したカードのコピー。

use super::*;
use crate::common;

/// 手札のカードのIDの並び。
fn hand_ids(game: &Game, seat: Seat) -> Vec<u32> {
    game.player(seat)
        .hand
        .iter()
        .map(|h| h.card().raw())
        .collect()
}

/// 《文面:11064120》
///
/// 消滅する直前のダメージとステータスの変化と付与されたキーワードを写したコピーが出る [rule:copy.banished]。
#[test]
fn false_idol_copies_the_enemy_follower_it_banishes() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 11064120)];
    let mut enemy = unit(700, QUICKBLADER, 3, 5);
    enemy.max_life = 7;
    enemy.life = 4;
    enemy.keyword_parts = cardsim_core::Timed::settled(Keywords::WARD);
    enemy.refresh_keywords();
    common::player_mut(&mut g, Seat::Second).board = vec![enemy];

    g.step(&db, Action::Evolve { unit: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Enemy(0))).unwrap();

    let opp = g.player(Seat::Second);
    assert!(opp.board.is_empty(), "the chosen follower is banished");
    assert_eq!(opp.banished, vec![CardId::new(QUICKBLADER)]);
    let me = g.player(Seat::First);
    let copy = me
        .board
        .iter()
        .find(|u| u.card == CardId::new(QUICKBLADER))
        .expect("the copy is on my board");
    assert_eq!((copy.atk, copy.life), (3, 4), "damage is copied");
    assert_eq!(copy.max_life, 7, "the maximum life is copied");
    assert!(copy.keywords.contains(Keywords::WARD), "keywords too");
}

/// 《文面:11064120》
///
/// 自分のターンでなければコピーを出さない。
#[test]
fn false_idol_does_not_copy_outside_my_turn() {
    let db = common::card_db();
    let mut g = setup(&db, &[], 0);
    common::player_mut(&mut g, Seat::First).board = vec![board_card(&db, 600, 11064120)];
    // 相手の(card:90051130) は相手のターン終了時に消滅する。
    common::player_mut(&mut g, Seat::Second).board = vec![board_card(&db, 700, 90051130)];

    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap();

    assert!(
        g.player(Seat::Second).board.is_empty(),
        "the ghost is banished at the opponent's turn end"
    );
    assert_eq!(
        g.player(Seat::First).board.len(),
        1,
        "no copy outside my turn"
    );
}

/// 《文面:90061140》
///
/// コストが最小のカードの中から1枚だけが消滅し、コスト2のカードは残る。兎は進化する。
#[test]
fn earth_bane_rabbit_banishes_one_of_the_cheapest_cards_and_evolves() {
    let db = common::card_db();
    // 手札: 兎（2コスト）、コスト2の(card:11061110)、コスト1の(card:10561120) と(card:10962310)。
    let mut g = setup(&db, &[90061140, 11061110, 10561120, 10962310], 2);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert_eq!(me.banished.len(), 1, "one card is banished");
    assert!(
        matches!(me.banished[0].raw(), 10561120 | 10962310),
        "one of the cost 1 cards, not the cost 2 card: {:?}",
        me.banished
    );
    let hand = hand_ids(&g, Seat::First);
    assert!(hand.contains(&11061110), "the cost 2 card stays: {hand:?}");
    assert_eq!(
        hand.iter()
            .filter(|&&card| card == 10561120 || card == 10962310)
            .count(),
        1,
        "the other cost 1 card stays: {hand:?}"
    );
    let rabbit = &me.board[0];
    assert_eq!(rabbit.card, CardId::new(90061140));
    assert_eq!(rabbit.evolution, cardsim_core::Evolution::Evolved);
    assert_eq!((rabbit.atk, rabbit.life), (3, 3), "1/1 plus +2/+2");
}

/// 《文面:90061140》
///
/// 手札が無ければ消滅させず、それでも進化する。
#[test]
fn earth_bane_rabbit_without_hand_still_evolves() {
    let db = common::card_db();
    let mut g = setup(&db, &[90061140], 2);

    g.step(&db, Action::Play { hand: 0 }).unwrap();

    let me = g.player(Seat::First);
    assert!(me.banished.is_empty());
    assert_eq!(me.board[0].evolution, cardsim_core::Evolution::Evolved);
}

// (card:11162120) は相手の体力3以下のフォロワーすべてを消滅させる。体力4と自分のフォロワーは残る。
#[test]
fn holy_cudgel_priest_banishes_followers_with_3_or_less_life() {
    let db = common::card_db();
    let mut g = setup(&db, &[CUDGEL_PRIEST], 6);
    common::player_mut(&mut g, Seat::First).board = vec![unit(600, QUICKBLADER, 1, 1)];
    common::player_mut(&mut g, Seat::Second).board = vec![
        unit(950, QUICKBLADER, 1, 3),
        unit(951, QUICKBLADER, 1, 4),
        unit(952, QUICKBLADER, 1, 1),
    ];
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let lives: Vec<i32> = g
        .player(Seat::Second)
        .board
        .iter()
        .map(|u| u.life)
        .collect();
    assert_eq!(lives, vec![4]);
    assert_eq!(g.player(Seat::Second).banished.len(), 2);
    assert_eq!(g.player(Seat::First).board.len(), 2);
}
