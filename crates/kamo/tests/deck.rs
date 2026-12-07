//! デッキの展開と、`.damo` の `format` の行。

mod common;

use cardsim_core::{CardId, Class};
use cardsim_kamo::{
    Annotated, Annotations, DeckBody, DeckFile, ErrorKind, parse_deck, parse_record,
    rewrite_deck_without_annotations, write_deck,
};
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};

fn deck(text: &str) -> DeckBody {
    parse_deck(text).expect("the deck is readable").deck
}

fn deck_error(text: &str) -> cardsim_kamo::ReadError {
    parse_deck(text).expect_err("the deck is rejected")
}

#[test]
fn the_expansion_is_ascending_by_card_id() {
    let deck = deck("damo 1\nclass sword\ncard 300 count:2\ncard 100 count:1\ncard 200 count:3\n");
    assert_eq!(
        deck.to_deck_list(Class::Sword).expand(),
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
fn the_expansion_does_not_depend_on_the_row_order() {
    let forward =
        deck("damo 1\nclass sword\ncard 100 count:1\ncard 200 count:2\ncard 300 count:3\n");
    let reversed =
        deck("damo 1\nclass sword\ncard 300 count:3\ncard 200 count:2\ncard 100 count:1\n");
    assert_eq!(
        forward.to_deck_list(Class::Sword).expand(),
        reversed.to_deck_list(Class::Sword).expand()
    );
}

#[test]
fn rows_of_the_same_card_are_added_together_in_the_deck_list() {
    let deck = deck("damo 1\nclass sword\ncard 100 count:2\ncard 100 count:3\n");
    let list = deck.to_deck_list(Class::Sword);
    assert_eq!(list.total(), 5);
    assert_eq!(
        list.entries().collect::<Vec<_>>(),
        vec![(CardId::new(100), 5)]
    );
}

#[test]
fn a_row_with_no_copies_is_not_in_the_deck_list() {
    let deck = deck("damo 1\nclass sword\ncard 100 count:2\ncard 200 count:0\n");
    let list = deck.to_deck_list(Class::Sword);
    assert_eq!(list.expand(), vec![CardId::new(100), CardId::new(100)]);
}

#[test]
fn the_deck_file_uses_its_own_class() {
    let file = parse_deck("damo 1\nclass forest\ncard 1 count:40\n").expect("the deck is readable");
    assert_eq!(file.deck_list().class(), Class::Forest);
}

#[test]
fn the_format_row_survives_a_write_and_a_read() {
    let file = parse_deck(common::DECK).expect("the example is readable");
    assert_eq!(
        file.format(),
        Some(Format::rotation(Environment::new(10, 3)))
    );
    assert_eq!(write_deck(&file), common::DECK);
}

#[test]
fn the_three_formats_survive_a_write_and_a_read() {
    for (text, format) in [
        (
            "damo 1\nformat unlimited environment:10.1 limits:0\nclass sword\ncard 1 count:40\n",
            Format::new(
                FormatKind::Unlimited {
                    limits: LimitId::new(0),
                },
                Environment::new(10, 1),
            ),
        ),
        (
            "damo 1\nformat unlimited environment:10.1 limits:3\nclass sword\ncard 1 count:40\n",
            Format::new(
                FormatKind::Unlimited {
                    limits: LimitId::new(3),
                },
                Environment::new(10, 1),
            ),
        ),
        (
            "damo 1\nformat infinity environment:10.1\nclass sword\ncard 1 count:40\n",
            Format::new(FormatKind::Infinity, Environment::new(10, 1)),
        ),
    ] {
        let file = parse_deck(text).expect("the deck is readable");
        assert_eq!(file.format(), Some(format));
        assert_eq!(write_deck(&file), text);
    }
}

#[test]
fn a_deck_without_a_format_row_survives_a_write_and_a_read() {
    let text = "damo 1\ndeck-name \"d\"\nclass sword\ncard 1 count:40\n";
    let file = parse_deck(text).expect("the deck is readable");
    assert_eq!(file.format(), None);
    assert_eq!(write_deck(&file), text);
}

#[test]
fn a_written_format_row_follows_the_header() {
    let file = DeckFile {
        header: Annotations::default(),
        format: Some(Annotated::new(Format::rotation(Environment::new(4, 2)))),
        class: Annotated::new(Class::Sword),
        deck: DeckBody::default(),
    };
    assert_eq!(
        write_deck(&file),
        "damo 1\nformat rotation environment:4.2\nclass sword\n"
    );
}

#[test]
fn a_written_unlimited_row_ends_with_the_list_serial() {
    let file = DeckFile {
        header: Annotations::default(),
        format: Some(Annotated::new(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(3),
            },
            Environment::new(4, 2),
        ))),
        class: Annotated::new(Class::Sword),
        deck: DeckBody::default(),
    };
    assert_eq!(
        write_deck(&file),
        "damo 1\nformat unlimited environment:4.2 limits:3\nclass sword\n"
    );
}

#[test]
fn a_format_row_before_the_damo_row_is_rejected() {
    let (text, line) =
        common::insert_before(common::DECK, "damo 1", "format rotation environment:4.2");
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
}

#[test]
fn a_second_format_row_is_rejected() {
    let (text, line) =
        common::insert_before(common::DECK, "deck-name", "format rotation environment:4.2");
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_format_row_after_the_deck_rows_is_rejected() {
    // カードの行の後ろ（ファイルの最後）に2つ目の `format` を置く。
    let text = format!("{}format rotation environment:4.2\n", common::DECK);
    let line = u32::try_from(common::DECK.lines().count() + 1).expect("the example is short");
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_format_row_inside_a_record_deck_section_is_rejected() {
    let (text, line) = common::insert_before(
        common::REPRODUCIBLE,
        "end-deck",
        "format rotation environment:4.2",
    );
    let error = parse_record(&text).expect_err("the record is rejected");
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_deck_without_a_class_is_rejected() {
    let text = "damo 1\ndeck-name \"d\"\ncard 1 count:40\n";
    assert_eq!(deck_error(text).kind, ErrorKind::NotCanonical);
}

#[test]
fn a_neutral_deck_class_is_rejected() {
    let text = "damo 1\nclass neutral\ncard 1 count:40\n";
    assert_eq!(deck_error(text).kind, ErrorKind::NotCanonical);
}

#[test]
fn a_class_row_after_the_cards_is_rejected() {
    let text = "damo 1\ncard 1 count:40\nclass sword\n";
    assert_eq!(deck_error(text).kind, ErrorKind::NotCanonical);
}

#[test]
fn a_class_row_inside_a_record_deck_section_is_rejected() {
    let (text, line) = common::insert_before(common::REPRODUCIBLE, "end-deck", "class sword");
    let error = parse_record(&text).expect_err("the record is rejected");
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn an_unknown_format_word_is_rejected() {
    let (text, _) = common::replace(common::DECK, "format rotation", "format modern");
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, 2);
}

#[test]
fn unlimited_without_the_list_serial_is_rejected() {
    let (text, _) = common::replace(common::DECK, "format rotation", "format unlimited");
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, 2);
}

#[test]
fn a_list_serial_on_another_format_is_rejected() {
    for word in ["rotation", "infinity"] {
        let (text, _) = common::replace(common::DECK, "format rotation", &format!("format {word}"));
        let text = text.replace("environment:10.3", "environment:10.3 limits:0");
        let error = deck_error(&text);
        assert_eq!(error.kind, ErrorKind::UnknownKey, "{word}");
        assert_eq!(error.line, 2, "{word}");
    }
}

#[test]
fn a_missing_format_key_is_rejected() {
    let (text, _) = common::replace(common::DECK, " environment:10.3", "");
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, 2);
}

#[test]
fn an_unknown_format_key_is_rejected() {
    let (text, _) = common::replace(
        common::DECK,
        "environment:10.3",
        "environment:10.3 serial:3",
    );
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(error.line, 2);
}

#[test]
fn the_format_keys_must_be_in_order() {
    let (text, _) = common::replace(
        common::DECK,
        "format rotation environment:10.3",
        "format unlimited limits:0 environment:10.3",
    );
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::KeyOrder);
    assert_eq!(error.line, 2);
}

#[test]
fn the_old_format_row_is_refused_with_the_new_form() {
    let (text, _) = common::replace(
        common::DECK,
        "format rotation environment:10.3",
        "format rotation environment:10 revision:3",
    );
    let error = deck_error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert!(
        error
            .to_string()
            .contains("environment:<card set>.<revision>"),
        "the error names the new form: {error}"
    );
}

#[test]
fn a_format_number_out_of_range_is_rejected() {
    for value in ["environment:256.3", "environment:100.3"] {
        let (text, _) = common::replace(common::DECK, "environment:10.3", value);
        let error = deck_error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{value}");
        assert_eq!(error.line, 2, "{value}");
    }
}

#[test]
fn every_annotation_is_removed_and_the_deck_is_written_canonically() {
    let text = ";ファイル\ndamo 1 [版] ;ヘッダー\n;形式\nformat rotation environment:4.2 [形式] ;自由\n;名前\ndeck-name \"d\" [名前] ;自由\n;クラス\nclass forest [クラス] ;自由\n;カード\ncard 1 [名前] count:3 ;自由\ncard 2 count:1\n";
    let (out, removed) = rewrite_deck_without_annotations(text).expect("the deck is readable");
    assert_eq!(
        out,
        "damo 1\nformat rotation environment:4.2\ndeck-name \"d\"\nclass forest\ncard 1 count:3\ncard 2 count:1\n"
    );
    assert_eq!(removed, 15);
}

#[test]
fn a_deck_without_annotations_is_returned_unchanged() {
    let text = "damo 1\ndeck-name \"d\"\nclass sword\ncard 1 count:40\n";
    let (out, removed) = rewrite_deck_without_annotations(text).expect("the deck is readable");
    assert_eq!(out, text);
    assert_eq!(removed, 0);
}

#[test]
fn a_deck_that_does_not_parse_returns_the_error() {
    let text = "damo 1\ndeck-name \"d\"\ncard 1 count:40\n";
    let error = rewrite_deck_without_annotations(text).expect_err("the deck is rejected");
    assert_eq!(error, deck_error(text));
    assert_eq!(error.kind, ErrorKind::NotCanonical);
}
