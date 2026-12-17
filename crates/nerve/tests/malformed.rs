//! 壊れた行は、行を捨てる誤りとして返る。

use cardsim_nerve::{read_command, read_event};

/// 壊れた行と、誤りの文に要る語。
fn broken_event_lines() -> Vec<(&'static str, &'static str)> {
    vec![
        ("", "empty"),
        ("\n", "empty"),
        ("0 0 handshake protocol=1 build=\"x\"", "LF"),
        ("0\n", "space"),
        ("0 0\n", "kind"),
        ("0 0 handshake protocol=1\n", "build"),
        ("0 0 handshake protocol=1 build=\"x\"\r\n", "control"),
        (
            "18446744073709551616 0 handshake protocol=1 build=\"x\"\n",
            "too large",
        ),
        ("0 0 handshake protocol=99999999999 build=\"x\"\n", "number"),
        ("0 0 handshake protocol=1 build=\"\\q\"\n", "unknown escape"),
        // JSONのエスケープのうち、受けないもの。
        (
            "0 0 handshake protocol=1 build=\"a\\bb\"\n",
            "unknown escape",
        ),
        ("0 0 handshake protocol=1 build=\"\\f\"\n", "unknown escape"),
        (
            "0 0 handshake protocol=1 build=\"\\ud83d\\ude00\"\n",
            "not a character",
        ),
        ("0 0 handshake protocol=1 build=\"x\n", "closing quote"),
        ("0 0 handshake protocol=1 build=x\n", "quoted string"),
        ("-1 0 start\n", "sequence number"),
        ("0  0 start\n", "time"),
        ("0 0 start \n", "field name"),
        ("0 0 scene scene=unknown\n", "unknown scene"),
        ("0 0 scene scene=battle turn=me\n", "turn_clue"),
        ("0 0 scene scene=battle turn_clue=button\n", "turn_clue"),
        (
            "0 0 scene scene=battle overlays=fuse,battle_log\n",
            "fixed order",
        ),
        (
            "0 0 scene scene=battle overlays=battle_log,battle_log\n",
            "twice",
        ),
        (
            "0 0 scene scene=battle overlays=unknown\n",
            "unknown overlay",
        ),
        ("0 0 scene\n", "scene"),
        ("0 0 heartbeat last_frame_ms=abc\n", "number"),
        (
            "0 0 status status=missing_artifacts missing=catalog,disk\n",
            "unknown artifact",
        ),
        (
            "0 0 status status=window_not_found missing=catalog\n",
            "only for",
        ),
        ("0 0 reading\n", "green_ring"),
        (
            "0 0 reading turn_button.green_ring=true \
             hand=0,1,\"x\",\"y\",0.5,-,0,-,-\n",
            "hand.count",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.count=2 \
             hand=0,1,\"x\",\"y\",0.5,-,0,-,-\n",
            "hand.count",
        ),
        (
            "0 0 reading turn_button.green_ring=true board.slots=0\n",
            "together",
        ),
        (
            "0 0 reading turn_button.green_ring=true turn_button.side=up\n",
            "unknown side",
        ),
    ]
}

/// 壊れた行はどれも誤りになる。この crate は panic しない。
#[test]
fn broken_lines_are_errors() {
    for (line, want) in broken_event_lines() {
        let error = match read_event(line) {
            Ok(parsed) => panic!("{:?} was read as {:?}", line, parsed.event),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains(want),
            "{line:?}: want {want:?} in {error}"
        );
    }
}

/// 末尾のLFが無い行は、途中で切れた行として誤り。
#[test]
fn a_line_without_the_trailing_lf_is_cut() {
    let error = read_event("0 0 handshake protocol=1 build=\"x\"").expect_err("the line is cut");
    assert!(error.to_string().contains("LF"), "{error}");
    assert!(read_event("0 0 handshake protocol=1 build=\"x\"\n").is_ok());
}

/// 命令の壊れた行も誤りになる。
#[test]
fn broken_commands_are_errors() {
    for (line, want) in [
        ("0 0 set_interval\n", "ms"),
        ("0 0 start_session mode=some\n", "session mode"),
        ("0 0 select_window title=window\n", "quoted string"),
        ("0 0 quit", "LF"),
    ] {
        let error = match read_command(line) {
            Ok(parsed) => panic!("{:?} was read as {:?}", line, parsed.command),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains(want),
            "{line:?}: want {want:?} in {error}"
        );
    }
}

/// 盤面の項目を持つ読みの行。`items` は `board.slot=…` などの欄を空白で並べたもの。
fn board_line(slots: usize, amulets: usize, items: &str) -> String {
    format!(
        "0 0 reading board.slots={slots} board.amulets={amulets} board.gate=23 \
         {items} turn_button.green_ring=false\n"
    )
}

const SLOT: &str = "1.5,2.25,3.75,4,10721120,25.5,false,index,-,gold,-,green,last_words";

/// 項目の値が足りなければ誤り（余分な値の読み飛ばしは unknown.rs）。
#[test]
fn an_item_with_too_few_values_is_an_error() {
    let hand = "0 0 reading hand.count=1 hand=0,10122130,\"a\",\"b\",0.5,-,0,0.12 \
                turn_button.green_ring=false\n";
    let slot = board_line(
        1,
        0,
        "board.slot=enemy,0,1.5,2.25,3.75,4,10721120,25.5,false,index,-,gold,-,green",
    );
    let amulet = board_line(0, 1, "board.amulet=me,0,0,1,2,3");
    for (line, want) in [
        (hand.to_string(), "want 9"),
        (slot, "want 15"),
        (amulet, "want 7"),
    ] {
        let error = read_event(&line).expect_err("the item is short");
        assert!(
            error.to_string().contains(want),
            "{line:?}: want {want:?} in {error}"
        );
    }
}

/// 手札の項目の番号は手札の中の位置、盤面の番号は側ごとに0からの連番。並びが違えば誤り。
#[test]
fn item_indexes_out_of_order_are_errors() {
    let hand = "0 0 reading hand.count=2 hand=1,-,-,\"a\",0.5,-,0,-,- \
                hand=0,-,-,\"b\",0.5,-,0,-,- turn_button.green_ring=false\n"
        .to_string();
    let slots = board_line(
        2,
        0,
        &format!("board.slot=enemy,0,{SLOT} board.slot=enemy,0,{SLOT}"),
    );
    let amulets = board_line(0, 1, "board.amulet=me,1,0,1,2,3,-");
    for (line, want) in [
        (hand, "the card's position"),
        (slots, "the side's next position"),
        (amulets, "the side's next position"),
    ] {
        let error = read_event(&line).expect_err("the indexes are out of order");
        assert!(
            error.to_string().contains(want),
            "{line:?}: want {want:?} in {error}"
        );
    }
    // 側が違えば、どちらも0から数える。
    let both_sides = board_line(
        2,
        0,
        &format!("board.slot=enemy,0,{SLOT} board.slot=me,0,{SLOT}"),
    );
    assert!(read_event(&both_sides).is_ok(), "{both_sides:?}");
}
