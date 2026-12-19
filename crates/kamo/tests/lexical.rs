//! 字句の拒否。

mod common;

use cardsim_kamo::{ErrorKind, parse_record, write_record};

fn error(text: &str) -> cardsim_kamo::ReadError {
    parse_record(text).expect_err("the record is rejected")
}

// 数は頭に0を置かない [kamo:lexical]。
#[test]
fn a_leading_zero_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "environment:10.3",
        "environment:10.03",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn extra_whitespace_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "viewpoint none", "viewpoint  none");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_grammar_version_that_is_not_one_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "kamo 1 record", "kamo 2 record");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::GrammarVersion);
    assert_eq!(error.line, line);
}

// 文字列の中で使えるエスケープは \" と \\ だけ [kamo:lexical]。
#[test]
fn a_disallowed_escape_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "player:\"mokou\"",
        "player:\"mok\\qou\"",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn an_unclosed_annotation_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "turn 1 first [mokou]",
        "turn 1 first [mokou",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn an_uppercase_hash_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "hash:0000000000000001",
        "hash:000000000000000A",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_short_hash_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "hash:0000000000000001",
        "hash:000000000000001",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_quoted_hash_is_not_canonical() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "hash:0000000000000001",
        "hash:\"0000000000000001\"",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn an_unclosed_state_block_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "state:{boost:1}", "state:{boost:1");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_state_block_with_another_block_inside_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "state:{boost:1}",
        "state:{boost:{cost:-1}}",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_state_block_that_does_not_end_the_word_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "state:{boost:1}", "state:{boost:1}x");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_stray_closing_brace_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "state:{boost:1}", "state:}");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_quoted_state_value_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "state:{boost:1}",
        "state:\"{boost:1}\"",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

/// 状態は `id` の後ろの別の語。語の途中から始まる `{…}`（`id:1{boost:1}`）は字句でない。
#[test]
fn a_state_block_inside_the_id_word_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "id:11111110 [星読みの見習い] state:{boost:1}",
        "id:11111110{boost:1}",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_missing_final_newline_is_rejected() {
    let text = common::REPRODUCIBLE.trim_end_matches('\n');
    let error = error(text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, common::REPRODUCIBLE.lines().count() as u32);
}

// 改行はLF [kamo:lexical]。
#[test]
fn a_crlf_is_rejected() {
    let text = common::REPRODUCIBLE.replace('\n', "\r\n");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, 1);
}

#[test]
fn a_semicolon_without_a_space_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "viewpoint none", "viewpoint none;hi");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_free_annotation_ending_with_a_space_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "viewpoint none",
        "viewpoint none ; hi ",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn an_annotation_only_line_ending_with_a_space_is_rejected() {
    let (text, line) = common::insert_before(common::REPRODUCIBLE, "opening", "; 前の注釈 ");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
#[should_panic(expected = "a free annotation ends with a space")]
fn a_free_annotation_ending_with_a_space_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.header.before.push("前の注釈 ".to_string());
    let _ = write_record(&record);
}
