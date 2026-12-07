//! 組んだデッキの値：同じIDの枚数を足し、枚数0を落とし、IDの順に並べる。

use cardsim_core::{CardId, Class};
use cardsim_loadout::DeckList;

fn deck(entries: &[(u32, u32)]) -> DeckList {
    DeckList::from_entries(
        Class::Sword,
        entries.iter().map(|&(id, count)| (CardId::new(id), count)),
    )
}

#[test]
fn copies_of_the_same_card_are_added_together() {
    let deck = deck(&[(100, 2), (200, 1), (100, 3)]);
    assert_eq!(
        deck.entries().collect::<Vec<_>>(),
        vec![(CardId::new(100), 5), (CardId::new(200), 1)]
    );
    assert_eq!(deck.total(), 6);
}

#[test]
fn a_card_with_no_copies_is_not_kept() {
    let deck = deck(&[(100, 2), (200, 0)]);
    assert_eq!(
        deck.entries().collect::<Vec<_>>(),
        vec![(CardId::new(100), 2)]
    );
    assert_eq!(deck.expand(), vec![CardId::new(100), CardId::new(100)]);
}

#[test]
fn entries_are_ascending_by_card_id() {
    let deck = deck(&[(300, 1), (100, 2), (200, 3)]);
    assert_eq!(
        deck.entries().map(|(id, _)| id).collect::<Vec<_>>(),
        vec![CardId::new(100), CardId::new(200), CardId::new(300)]
    );
}

#[test]
fn the_expansion_lists_each_copy_in_card_id_order() {
    let deck = deck(&[(300, 2), (100, 1), (200, 3)]);
    assert_eq!(
        deck.expand(),
        vec![
            CardId::new(100),
            CardId::new(200),
            CardId::new(200),
            CardId::new(200),
            CardId::new(300),
            CardId::new(300),
        ]
    );
}

#[test]
fn the_class_is_kept() {
    assert_eq!(deck(&[]).class(), Class::Sword);
    assert_eq!(deck(&[(100, 1)]).class(), Class::Sword);
}

#[test]
fn an_empty_deck_has_no_entries_and_no_cards() {
    let deck = deck(&[]);
    assert_eq!(deck.entries().count(), 0);
    assert_eq!(deck.total(), 0);
    assert!(deck.expand().is_empty());
}
