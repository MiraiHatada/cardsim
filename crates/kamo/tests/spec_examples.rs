//! 言語仕様の例を読み、正規形のまま書き戻せること [kamo:examples]。
//!
//! 言語仕様の `kamo`・`damo` のフェンスで囲んだブロックをすべて読み、読み書きの結果が元の文字列と一致することを確かめる。
//! 文書とパーサーがずれたらここで止まる。

use cardsim_kamo::{
    ErrorKind, parse_deck, parse_guess, parse_record, write_deck, write_guess, write_record,
};

/// 言語仕様の文書。
const SPEC: &str = include_str!("../spec.md");

/// フェンスの言語名が `language` のブロックの中身。最後の改行を含む。
fn examples(language: &str) -> Vec<&'static str> {
    let open = format!("```{language}");
    let mut found = Vec::new();
    let mut offset = 0;
    let mut start = None;
    for line in SPEC.split_inclusive('\n') {
        let text = line.strip_suffix('\n').unwrap_or(line);
        if let Some(begin) = start {
            if text == "```" {
                found.push(&SPEC[begin..offset]);
                start = None;
            }
        } else if text == open {
            start = Some(offset + line.len());
        }
        offset += line.len();
    }
    assert!(start.is_none(), "a {language} block is not closed");
    found
}

#[test]
fn every_example_in_the_language_spec_writes_the_same_text() {
    let kamo = examples("kamo");
    let damo = examples("damo");
    assert!(!kamo.is_empty(), "the spec has no kamo example");
    assert!(!damo.is_empty(), "the spec has no damo example");
    for text in &kamo {
        if text.starts_with("kamo 1 guess") {
            let guess = parse_guess(text).expect("the guess example is readable");
            assert_eq!(write_guess(&guess), *text, "the guess example is canonical");
        } else {
            let record = parse_record(text).expect("the record example is readable");
            assert_eq!(
                write_record(&record),
                *text,
                "the record example is canonical"
            );
        }
    }
    for text in &damo {
        let deck = parse_deck(text).expect("the deck example is readable");
        assert_eq!(write_deck(&deck), *text, "the deck example is canonical");
    }
}

#[test]
fn an_example_with_the_keys_out_of_order_is_rejected() {
    let example = examples("kamo")
        .into_iter()
        .find(|text| text.starts_with("kamo 1 record full"))
        .expect("the spec has a reproducible record");
    let broken = example.replacen(
        "format rotation environment:10.3",
        "format unlimited limits:0 environment:10.3",
        1,
    );
    assert_ne!(broken, example);
    let error = parse_record(&broken).expect_err("the keys are out of order");
    assert_eq!(error.kind, ErrorKind::KeyOrder);
}

#[test]
fn an_example_with_the_old_format_row_is_rejected() {
    let example = examples("kamo")
        .into_iter()
        .find(|text| text.starts_with("kamo 1 record full"))
        .expect("the spec has a reproducible record");
    let broken = example.replacen(
        "format rotation environment:10.3",
        "format rotation environment:10 revision:3",
        1,
    );
    assert_ne!(broken, example);
    let error = parse_record(&broken).expect_err("the old form is not read");
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert!(
        error
            .to_string()
            .contains("environment:<card set>.<revision>"),
        "the error names the new form: {error}"
    );
}
