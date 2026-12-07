//! デッキのカードIDはカード定義のIDだけを受け付ける。
//!
//! 印刷ID（自身以外を指す `base_card_id` を持つID）は原書の定義を示してエラーにする。
//! 失敗は値で返し、英語の1行はその `Display` が作る。

use cardsim_core::{CardId, Class};
use cardsim_deckcheck::{CardDefinitionError, card_definition_ids};
use cardsim_loadout::DeckList;

/// 第9弾の再録(card:10831310) と、その原書の(card:10131320)。
const REPRINT: u32 = 10831310;
const ORIGINAL: u32 = 10131320;

#[test]
fn a_deck_with_a_printing_id_is_refused() {
    let table = cardsim_cards::card_id_table();
    let deck = DeckList::from_entries(Class::Sword, [(CardId::new(REPRINT), 1)]);
    let error = card_definition_ids(&deck, &table).expect_err("a printing id in a deck");
    assert_eq!(
        error,
        CardDefinitionError::Printing {
            printed: CardId::new(REPRINT),
            definition: CardId::new(ORIGINAL),
        }
    );
    assert_eq!(
        error.to_string(),
        "card 10831310 is a printing of card 10131320; use the card definition id"
    );
}

#[test]
fn a_card_outside_the_card_id_table_is_refused() {
    let table = cardsim_cards::card_id_table();
    let deck = DeckList::from_entries(Class::Sword, [(CardId::new(1), 1)]);
    let error = card_definition_ids(&deck, &table).expect_err("an id outside the table");
    assert_eq!(
        error,
        CardDefinitionError::Unknown {
            card: CardId::new(1),
        }
    );
    assert_eq!(error.to_string(), "card 1 is not in the card ID table");
}
