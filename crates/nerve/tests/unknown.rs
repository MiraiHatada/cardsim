//! 知らない種別と知らない欄の読み飛ばし。

use cardsim_nerve::{
    Command, CommandLine, Envelope, Event, EyeLine, Handshake, read_command, read_event,
};

fn envelope(seq: u64, time_ms: u64) -> Envelope {
    Envelope { seq, time_ms }
}

/// 知らない種別の行は、誤りではなく `Unknown` として返る。
#[test]
fn an_unknown_kind_is_returned_and_not_an_error() {
    assert_eq!(
        read_event("5 6 future_kind a=1 b=\"x\",\"y\" c=one,two\n"),
        Ok(EyeLine {
            envelope: envelope(5, 6),
            event: Event::Unknown {
                name: "future_kind".to_string(),
            },
        })
    );
    assert_eq!(
        read_command("7 8 future_command a=1\n"),
        Ok(CommandLine {
            envelope: envelope(7, 8),
            command: Command::Unknown {
                name: "future_command".to_string(),
            },
        })
    );
}

/// 知らない欄は読み飛ばす。既知の欄は、その前後どちらにあっても読む。
#[test]
fn unknown_fields_are_skipped() {
    assert_eq!(
        read_event("1 2 handshake later=\"x\" protocol=1 extra=a,b build=\"0.1.0\" future=9\n"),
        Ok(EyeLine {
            envelope: envelope(1, 2),
            event: Event::Handshake(Handshake {
                protocol: 1,
                build: "0.1.0".to_string(),
            }),
        })
    );
    assert_eq!(
        read_command("3 4 set_interval future=\"y\" ms=500 later=1\n"),
        Ok(CommandLine {
            envelope: envelope(3, 4),
            command: Command::SetInterval { ms: 500 },
        })
    );
}

/// 知らない種別の行でも、欄の字句が壊れていれば誤り。
#[test]
fn an_unknown_kind_still_needs_well_formed_fields() {
    let error = read_event("0 0 future_kind a=\"unterminated\n").expect_err("the escape is broken");
    assert!(error.to_string().contains("closing quote"), "{error}");
}

/// 知らない欄の値も読み飛ばす前に検査する。壊れたエスケープは誤り。
#[test]
fn an_unknown_field_must_still_be_well_formed() {
    let error = read_event("0 0 handshake protocol=1 build=\"x\" later=\"\\q\"\n")
        .expect_err("the escape is broken");
    assert!(error.to_string().contains("unknown escape"), "{error}");
}

/// 項目の後ろに足された知らない値は読み飛ばし、知っている値だけを読む。
#[test]
fn extra_values_at_the_end_of_an_item_are_skipped() {
    let item = "hand=0,true,10122130,\"a\",\"b\",0.5,-,0,0.12,-";
    let line = |extra: &str| {
        format!(
            "0 0 reading hand.layout=raised hand.count=1 {item}{extra} \
             turn_button.green_ring=false\n"
        )
    };
    let plain = read_event(&line("")).expect("ten values read");
    let longer = read_event(&line(",7,\"later\"")).expect("extra values are skipped");
    assert_eq!(longer.event, plain.event);
}
