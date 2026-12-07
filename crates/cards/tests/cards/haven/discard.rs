//! 手札を捨てる効果。

use super::*;
use crate::common;

/// 《文面:10164110》
///
/// 1枚捨て、低コストのアミュレット3種類を場に出す。コスト4は出ない。
#[test]
fn rodeo_fanfare_discards_and_summons_three_amulets() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164110, 10161310], 7);
    let mut deck = common::deck_cards(&mut g, GENTLE_CHURCH, 1);
    deck.extend(common::deck_cards(&mut g, SECRET_HOLY_LAND, 1));
    deck.extend(common::deck_cards(&mut g, WINGED_LION, 1));
    deck.extend(common::deck_cards(&mut g, RADIANT_DISAPPOINTMENT, 1));
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    g.step(&db, Action::Choose(Pick::Hand(0))).unwrap();
    let me = g.player(Seat::First);
    assert!(me.hand.is_empty(), "discarded the chosen card");
    let mut amulets: Vec<u32> = me
        .board
        .iter()
        .filter(|u| u.kind == CardKind::Amulet)
        .map(|u| u.card.raw())
        .collect();
    amulets.sort_unstable();
    assert_eq!(amulets, vec![GENTLE_CHURCH, SECRET_HOLY_LAND, WINGED_LION]);
    assert_eq!(me.deck.len(), 1, "the cost 4 amulet is not summoned");
}

/// 手札がこのカード1枚だけでも【ファンファーレ】は働き、3種類を出す。《カードQ&A:10164110》
#[test]
fn rodeo_works_with_only_itself_in_hand() {
    let db = common::card_db();
    let mut g = setup(&db, &[10164110], 7);
    let mut deck = common::deck_cards(&mut g, GENTLE_CHURCH, 1);
    deck.extend(common::deck_cards(&mut g, SECRET_HOLY_LAND, 1));
    deck.extend(common::deck_cards(&mut g, WINGED_LION, 1));
    common::player_mut(&mut g, Seat::First).deck = deck.into();
    g.step(&db, Action::Play { hand: 0 }).unwrap();
    let me = g.player(Seat::First);
    assert!(
        me.hand.is_empty(),
        "no card is discarded (the hand is empty)"
    );
    assert_eq!(me.board.len(), 4, "itself plus 3 distinct cards");
}
