//! 対局の表示に使うデッキ名。

use std::path::Path;

use cardsim_core::{CardId, Class};
use cardsim_files::deck_display_name;
use cardsim_kamo::{Annotated, Annotations, CardEntry, DeckBody, DeckFile};

fn deck(name: &str) -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(Class::Sword),
        deck: DeckBody {
            name: Some(Annotated::new(name.to_string())),
            cards: vec![Annotated::new(CardEntry {
                id: CardId::new(1),
                count: 40,
            })],
        },
    }
}

/// デッキファイルの名前を表示する。デッキを替えると表示も変わる。
#[test]
fn the_display_name_comes_from_the_deck_file() {
    let first = deck("Sword test deck");
    let second = deck("Dragon test deck");
    assert_eq!(
        deck_display_name(&first, Path::new("fixtures/decks/first.damo")),
        "Sword test deck"
    );
    assert_ne!(
        deck_display_name(&first, Path::new("fixtures/decks/first.damo")),
        deck_display_name(&second, Path::new("fixtures/decks/second.damo"))
    );
}

/// 名前が無ければファイル名を使う。
#[test]
fn an_unnamed_deck_is_named_by_its_file() {
    let deck = deck("");
    assert_eq!(
        deck_display_name(&deck, Path::new("fixtures/decks/unnamed.damo")),
        "unnamed"
    );
}
