//! デッキのうちスクリプトの無いカードの一覧。

use cardsim_core::{CardId, Class};
use cardsim_deckcheck::unscripted_cards;
use cardsim_loadout::DeckList;

#[test]
fn the_cards_without_scripts_are_reported_in_the_order_of_the_deck() {
    let scripted_ids = cardsim_cards::scripted();
    assert!(!scripted_ids.is_empty(), "expected some scripted cards");
    let scripted_id = scripted_ids[0].raw();
    let unscripted_id = 0;

    let deck = DeckList::from_entries(
        Class::Sword,
        [
            (CardId::new(scripted_id), 3),
            (CardId::new(unscripted_id), 3),
        ],
    );

    let result = unscripted_cards(&deck);
    assert_eq!(result, vec![unscripted_id]);
}
