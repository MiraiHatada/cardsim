//! 席の見出しのクラス。ニュートラルは無く、`?`・`!` は観測の記録だけが使える。

mod common;

use cardsim_core::Class;
use cardsim_kamo::{ErrorKind, ReadError, SeatClass, parse_record, write_record};

fn error(text: &str) -> ReadError {
    parse_record(text).expect_err("the record is rejected")
}

#[test]
fn the_seat_class_round_trips_in_three_forms() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    record.seats[0].value.class = SeatClass::Class(Class::Sword);
    record.seats[1].value.class = SeatClass::Hidden;
    let text = write_record(&record);
    assert!(
        text.contains("seat first player:\"mokou\" agent:human class:sword"),
        "{text}"
    );
    assert!(
        text.contains("seat second player:\"apollo\" agent:unknown class:?"),
        "{text}"
    );
    assert_eq!(
        parse_record(&text).expect("the written record is readable"),
        record
    );

    record.seats[1].value.class = SeatClass::Unread;
    let text = write_record(&record);
    assert!(
        text.contains("seat second player:\"apollo\" agent:unknown class:!"),
        "{text}"
    );
    assert_eq!(
        parse_record(&text).expect("the written record is readable"),
        record
    );
}

#[test]
fn a_full_record_cannot_hide_the_seat_class() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "class:sword", "class:?");
    let found = error(&text);
    assert_eq!(found.kind, ErrorKind::KindMismatch);
    assert_eq!(found.line, line);

    let (text, line) = common::replace(common::REPRODUCIBLE, "class:dragon", "class:!");
    let found = error(&text);
    assert_eq!(found.kind, ErrorKind::KindMismatch);
    assert_eq!(found.line, line);
}

#[test]
fn a_seat_without_a_class_is_rejected() {
    let (text, _) = common::replace(common::REPRODUCIBLE, " class:sword", "");
    assert_eq!(error(&text).kind, ErrorKind::NotCanonical);
}

#[test]
fn a_neutral_seat_class_is_rejected() {
    let (text, _) = common::replace(common::REPRODUCIBLE, "class:sword", "class:neutral");
    assert_eq!(error(&text).kind, ErrorKind::NotCanonical);
}

#[test]
fn an_unknown_seat_class_word_is_rejected() {
    let (text, _) = common::replace(common::REPRODUCIBLE, "class:sword", "class:modern");
    assert_eq!(error(&text).kind, ErrorKind::NotCanonical);
}

// 席の見出しのキーは `player`、`agent`、`class` の順 [kamo:header]。
#[test]
fn the_seat_keys_must_be_in_order() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "agent:human class:sword",
        "class:sword agent:human",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KeyOrder);
    assert_eq!(error.line, line);
}
