//! `.damo` のデッキの値の取り出しと、使えないデッキを知らせるときの名前。
//!
//! 検査そのものは `cardsim-deckcheck` のテストが見る。

use cardsim_app::{
    Annotated, Annotations, CardEntry, CardId, Class, DeckBody, DeckFile, DeckProblem, Labels,
    check_deck,
};
use cardsim_testcards::TOKEN;

mod common;

/// 環境で使えないトークン1枚だけの、デッキ名の無い `.damo`。
fn token_deck() -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(Class::Sword),
        deck: DeckBody {
            name: None,
            cards: vec![Annotated::new(CardEntry {
                id: TOKEN,
                count: 1,
            })],
        },
    }
}

/// デッキ名の無い `.damo` の問題は、拡張子を除いたファイル名で知らせる。
#[test]
fn an_unnamed_deck_is_reported_by_its_file_name() {
    let cards = common::test_cards();
    let named = common::test_sword();
    let mut unnamed = named.clone();
    unnamed.deck.name = None;
    unnamed.deck.cards[0].value.id = TOKEN;
    let unnamed_name = cardsim_app::deck_display_name(
        &unnamed,
        std::path::Path::new("fixtures/decks/unnamed.damo"),
    );
    let named_name =
        cardsim_app::deck_display_name(&named, std::path::Path::new("fixtures/decks/named.damo"));
    let rejections = cards.deck_rejections([
        (&unnamed, unnamed_name.as_str()),
        (&named, named_name.as_str()),
    ]);
    assert_eq!(rejections.len(), 1, "{rejections:?}");
    assert_eq!(rejections[0].deck, "unnamed");
}

/// 同名の枚数の問題は定義のIDを持ち、画面が名前を引けるように目録の名前も持つ。
#[test]
fn four_copies_report_the_definition_id_and_the_catalog_name() {
    let cards = common::test_cards();
    let card = CardId::new(101);
    let deck = DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(Class::Sword),
        deck: DeckBody {
            name: None,
            cards: vec![Annotated::new(CardEntry { id: card, count: 4 })],
        },
    };
    let name = cards
        .catalog()
        .get(card)
        .expect("the test card is in the catalog")
        .def
        .name
        .clone();
    let rejections = cards.deck_rejections([(&deck, "four"), (&deck, "second")]);
    let found = rejections
        .iter()
        .find_map(|rejection| match &rejection.problem {
            DeckProblem::TooManyCopies {
                card, count, limit, ..
            } => Some((*card, *count, *limit, rejection.card_name.as_deref())),
            _ => None,
        })
        .expect("four copies of a card");
    assert_eq!(found, (card, 4, 3, Some(name.as_str())));
}

/// 40枚に足りないデッキも対戦には出せず、理由の文が途中と分かる。
#[test]
fn an_incomplete_deck_is_rejected_for_a_game_as_incomplete() {
    let cards = common::test_cards();
    let mut deck = common::test_sword();
    // 40枚のデッキの1種を1枚減らし、39枚にする。
    deck.deck.cards[0].value.count = 2;
    let complete = common::test_sword();
    let rejections = cards.deck_rejections([(&deck, "short"), (&complete, "complete")]);
    assert_eq!(rejections.len(), 1, "{rejections:?}");
    assert_eq!(rejections[0].problem, DeckProblem::Incomplete { cards: 39 });
    let text = Labels::JA.deck_problem(&rejections[0].problem, None);
    assert!(text.contains("途中"), "{text}");
}

/// デッキのファイルの値（組んだデッキと `format` の行）は、そのまま検査に渡せる。
#[test]
fn a_deck_file_is_checked_through_its_values() {
    let cards = common::table_cards(None);
    let file = token_deck();
    assert_eq!(
        check_deck(
            &file.deck_list(),
            file.format(),
            cards.db(),
            cards.table(),
            cards.card_set()
        ),
        Err(vec![
            cardsim_deckcheck::DeckProblem::Incomplete { cards: 1 },
            cardsim_deckcheck::DeckProblem::Unavailable {
                cards: vec![CardId::new(TOKEN.raw())],
            },
        ])
    );
}
