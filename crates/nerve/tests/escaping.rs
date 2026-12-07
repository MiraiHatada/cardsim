//! 文字列のエスケープ。

use cardsim_nerve::{Envelope, ErrorMessage, Event, read_event, write_event};

fn error_line(message: &str) -> String {
    write_event(
        Envelope { seq: 0, time_ms: 0 },
        &Event::Error(ErrorMessage {
            message: message.to_string(),
        }),
    )
}

/// 引用符・バックスラッシュ・改行・制御文字・日本語が往復する。
#[test]
fn every_character_of_a_string_returns_from_the_line() {
    let message = "引用 \"quoted\" \\ back\nnew\ttab\rreturn\u{1}\u{1f}日本";
    let line = error_line(message);
    assert!(
        line.bytes().all(|byte| byte == b'\n' || byte >= 0x20),
        "the line holds a raw control character: {line:?}"
    );
    assert!(line.contains("\\u0001"), "{line:?}");
    assert!(line.contains("\\u001f"), "{line:?}");
    let parsed = read_event(&line).expect("the line is valid");
    assert_eq!(
        parsed.event,
        Event::Error(ErrorMessage {
            message: message.to_string()
        })
    );
}

/// 読み手は、受けるJSONのエスケープ（`\b`・`\f`・サロゲートペアを除く）で書いた文字列を読む。
#[test]
fn the_reader_accepts_json_string_escapes() {
    let line = r#"0 0 error message="a\"b\\c\/d\ne\rf\tg\u0001h\u3042""#;
    let parsed = read_event(&format!("{line}\n")).expect("the line is valid");
    assert_eq!(
        parsed.event,
        Event::Error(ErrorMessage {
            message: "a\"b\\c/d\ne\rf\tg\u{1}hあ".to_string()
        })
    );
}

/// 空の文字列も書いて読める。
#[test]
fn an_empty_string_returns_empty() {
    let line = error_line("");
    assert_eq!(line, "0 0 error message=\"\"\n");
    let parsed = read_event(&line).expect("the line is valid");
    assert_eq!(
        parsed.event,
        Event::Error(ErrorMessage {
            message: String::new()
        })
    );
}
