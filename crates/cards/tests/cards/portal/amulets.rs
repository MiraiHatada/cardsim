//! アミュレット。

use super::*;
use crate::common;
use crate::common::card_db;

// (card:10072210)。
#[test]
fn dolls_theater_fanfare_and_turn_end() {
    let db = card_db();
    let mut game = setup(&db, &Setup::new(&[], 10));

    give_hand(&mut game, DOLLS_THEATER);
    game.step(&db, Action::Play { hand: 0 }).unwrap();

    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 1);
    assert_eq!(p1.hand[0].card(), CardId::new(PUPPET));

    // 自分のターン終了時にもう1枚手札に加わる。
    game.step(&db, Action::EndTurn).unwrap();
    let p1 = game.player(Seat::First);
    assert_eq!(p1.hand.len(), 2);
    assert_eq!(p1.hand[1].card(), CardId::new(PUPPET));
}

/// `WHITE_CHAPTER` と `BLACK_CHAPTER` が入れ替わる。
/// 自分のターン開始ごとに1枚ずつ出て1枚ずつ消え、`WHITE_CHAPTER` → `BLACK_CHAPTER` → `WHITE_CHAPTER` の順になる。
/// 回復と1ダメージが1回ずつ。
#[test]
fn the_two_chapters_replace_each_other() {
    let db = common::card_db();
    let mut g = setup(&db, &Setup::evolvable(&[], 0));
    let me = common::player_mut(&mut g, Seat::First);
    me.board = vec![board_card(&db, 600, WHITE_CHAPTER)];
    me.life = 15;
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap(); // 自分のターン開始: `WHITE_CHAPTER` → `BLACK_CHAPTER`
    assert_eq!(board_ids(&g, Seat::First), vec![BLACK_CHAPTER]);
    g.step(&db, Action::EndTurn).unwrap();
    g.step(&db, Action::EndTurn).unwrap(); // 次の自分のターン開始: `BLACK_CHAPTER` → `WHITE_CHAPTER`
    let me = g.player(Seat::First);
    assert_eq!(board_ids(&g, Seat::First), vec![WHITE_CHAPTER]);
    assert_eq!(me.life, 16, "the white chapter heals only once");
    assert_eq!(
        g.player(Seat::Second).life,
        19,
        "1 damage from the black chapter"
    );
}
