//! `match` の `--env`・`--format` の解釈と、2つのデッキから対局する形式を選ぶ所。
//!
//! 形式の選び方そのものは `cardsim-deckcheck` のテストが見る。

use cardsim_cards::check_environment;
use cardsim_kamo::{Annotated, Annotations, DeckBody, DeckFile};
use cardsim_loadout::{Environment, Format, FormatKind, FormatWord};
use cardsim_probe::{
    choose_game_format, describe_format_mismatch, parse_environment, parse_format,
};

#[test]
fn an_environment_without_a_revision_takes_the_newest_one() {
    assert_eq!(parse_environment("6"), Ok(Environment::new(6, 2)));
    assert_eq!(parse_environment("6.2"), Ok(Environment::new(6, 2)));
    assert_eq!(parse_environment("6.0"), Ok(Environment::new(6, 0)));
    // パッチの無い環境の連番は0。
    assert_eq!(parse_environment("8"), Ok(Environment::new(8, 0)));
}

#[test]
fn a_value_that_is_not_an_environment_is_refused() {
    for text in ["", "x", "6.", ".2", "6.2.1", "-1", "256", " 6"] {
        assert!(parse_environment(text).is_err(), "{text:?} is refused");
    }
}

/// `--format` は形式の語だけを読む。一覧の連番は持たない（`choose_format` がビルドの最新にする）。
#[test]
fn the_three_format_words_are_read() {
    assert_eq!(parse_format("rotation"), Ok(FormatWord::Rotation));
    assert_eq!(parse_format("unlimited"), Ok(FormatWord::Unlimited));
    assert_eq!(parse_format("infinity"), Ok(FormatWord::Infinity));
    for text in ["", "modern", "Rotation"] {
        assert!(parse_format(text).is_err(), "{text:?} is refused");
    }
}

/// `format` の行を持つデッキ。
fn deck(format: Option<Format>) -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: format.map(Annotated::new),
        class: Annotated::new(cardsim_core::Class::Sword),
        deck: DeckBody::default(),
    }
}

/// 形式の語が違えば、どちらを使うか決められない。文は英語で作る。
#[test]
fn different_format_words_are_reported_in_english() {
    let first = deck(Some(Format::rotation(Environment::new(4, 2))));
    let second = deck(Some(Format::new(
        FormatKind::Infinity,
        Environment::new(10, 1),
    )));
    let error = choose_game_format(
        None,
        None,
        [&first, &second],
        &cardsim_cards::card_id_table(),
    )
    .expect_err("the format words are ambiguous");
    assert_eq!(
        describe_format_mismatch(error),
        "the decks name different format words (rotation, infinity); pass --format to choose the format"
    );
}

/// カードIDテーブルに無い弾と、弾が持たなかったリビジョンは断る。
#[test]
fn an_environment_or_a_revision_outside_the_card_id_table_is_refused() {
    let table = cardsim_cards::card_id_table();
    let latest = table.latest_card_set();
    // カードIDテーブルに無い弾と、弾が持たなかったリビジョン。
    for text in ["0", "11", "6.3"] {
        let environment = parse_environment(text).expect("the value is an environment");
        assert!(
            check_environment(environment, &table).is_err(),
            "{text} is refused"
        );
    }
    for text in ["6", "6.0", "6.2", &latest.to_string(), "1"] {
        let environment = parse_environment(text).expect("the value is an environment");
        assert!(
            check_environment(environment, &table).is_ok(),
            "{text} is accepted"
        );
    }
}

/// `--env` が無ければ、前の環境で組んだデッキを形式の語の最新で対局する。
#[test]
fn the_newest_form_of_the_word_is_played_without_an_environment() {
    let table = cardsim_cards::card_id_table();
    let old = Format::rotation(Environment::new(9, 1));
    let first = deck(Some(Format::rotation(Environment::new(9, 1))));
    let second = deck(Some(Format::rotation(Environment::new(9, 1))));
    let chosen =
        choose_game_format(None, None, [&first, &second], &table).expect("the format words agree");
    assert_eq!(
        chosen,
        cardsim_cards::newest_format(FormatWord::Rotation, &table)
    );
    assert_ne!(chosen, old);
}

/// `--env` があれば、その環境で対局する。
#[test]
fn the_environment_flag_chooses_the_environment() {
    let table = cardsim_cards::card_id_table();
    let old = Format::rotation(Environment::new(9, 1));
    let first = deck(Some(Format::rotation(Environment::new(9, 1))));
    let second = deck(Some(Format::rotation(Environment::new(9, 1))));
    let chosen = choose_game_format(
        Some(Environment::new(9, 1)),
        None,
        [&first, &second],
        &table,
    )
    .expect("the format words agree");
    assert_eq!(chosen, old);
}
