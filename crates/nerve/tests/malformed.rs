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
            "0 0 status status=missing_artifacts missing=index,disk\n",
            "unknown artifact",
        ),
        (
            "0 0 status status=window_not_found missing=index\n",
            "only for",
        ),
        ("0 0 reading\n", "green_ring"),
        (
            "0 0 reading turn_button.green_ring=true \
             hand=0,true,0.5,1,50,-\n",
            "hand.count",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=2 \
             hand=0,true,0.5,1,50,-\n",
            "hand.count",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.count=0\n",
            "hand.layout",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=raised\n",
            "hand.count",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=sideways hand.count=0\n",
            "unknown hand layout",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,maybe,0.5,-,-,-\n",
            "true or false",
        ),
        (
            // バッジが見えたかどうかは真偽値で指定し、省略できない。
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,-,0.5,-,-,-\n",
            "true or false",
        ),
        (
            // バッジが見えない位置のカードは同定しない。
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,false,0.5,10122130,50,-\n",
            "true for an identified card",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,false,0.5,-,5,no_match\n",
            "true for an identified card",
        ),
        (
            // 照合した位置には点数があり、カードIDと理由のどちらか一方がある。
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,true,0.5,10122130,-,-\n",
            "with the inliers",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,true,0.5,10122130,30,unclear\n",
            "with the inliers",
        ),
        (
            "0 0 reading turn_button.green_ring=true hand.layout=raised hand.count=1 \
             hand=0,true,0.5,-,30,maybe\n",
            "a reason",
        ),
        (
            "0 0 reading turn_button.green_ring=true board.my_count=0\n",
            "board.cards",
        ),
        (
            "0 0 reading turn_button.green_ring=true crest=me,0,empty,-,-\n",
            "want 10",
        ),
        (
            "0 0 reading turn_button.green_ring=true board.cards=0 board.enemy_count=6\n",
            "more than 5",
        ),
        (
            "0 0 reading turn_button.green_ring=true hud.extra_pp_side=up\n",
            "unknown side",
        ),
        (
            "0 0 reading turn_button.green_ring=true hud.extra_pp_state=spent\n",
            "unknown extra PP state",
        ),
        (
            "0 0 reading turn_button.green_ring=true hud.my_life=minus\n",
            "number",
        ),
        (
            "0 0 reading turn_button.green_ring=true hud.enemy_life=40000\n",
            "number",
        ),
        (
            "0 0 reading turn_button.green_ring=true hud.my_ep_unlock=-1\n",
            "number",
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

/// 盤面の項目を持つ読みの行。`counts` は枚数の欄、`items` は `board.card=…` の欄を空白で並べたもの。
fn board_line(cards: usize, counts: &str, items: &str) -> String {
    let counts = if counts.is_empty() {
        String::new()
    } else {
        format!(" {counts}")
    };
    format!(
        "0 0 reading board.cards={cards}{counts} {items} \
         turn_button.green_ring=false\n"
    )
}

/// 側と番号の後の、盤面の項目の残りの値。
const CARD: &str = "1.5,2.25,3.75,4,follower,false,-,-,-,-,-,-,-,-,-,-,-,-,-,-,-";

/// 項目の値が足りなければ誤り（余分な値の読み飛ばしは unknown.rs）。
#[test]
fn an_item_with_too_few_values_is_an_error() {
    let hand = "0 0 reading hand.layout=raised hand.count=1 \
                hand=0,true,0.5,10122130,50 turn_button.green_ring=false\n";
    let card = board_line(
        1,
        "",
        "board.card=enemy,-,1.5,2.25,3.75,4,follower,false,-,-,-,-,-,-,-,-,-,-,-,-,-,-",
    );
    for (line, want) in [(hand.to_string(), "want 6"), (card, "want 23")] {
        let error = read_event(&line).expect_err("the item is short");
        assert!(
            error.to_string().contains(want),
            "{line:?}: want {want:?} in {error}"
        );
    }
}

/// 手札の項目の番号は手札の中の位置、盤面の番号は枚数の分かる側だけの0からの連番。違えば誤り。
#[test]
fn item_indexes_out_of_order_are_errors() {
    let hand = "0 0 reading hand.layout=raised hand.count=2 hand=1,true,0.5,-,-,- \
                hand=0,true,0.5,-,-,- turn_button.green_ring=false\n"
        .to_string();
    let repeated = board_line(
        2,
        "board.enemy_count=2",
        &format!("board.card=enemy,0,{CARD} board.card=enemy,0,{CARD}"),
    );
    let numbered_without_a_count = board_line(1, "", &format!("board.card=me,0,{CARD}"));
    let count_without_cards = board_line(1, "board.my_count=2", &format!("board.card=me,0,{CARD}"));
    // 枚数が分からない側も、見えているカードは5枚まで。
    let six_cards = board_line(6, "", &vec![format!("board.card=me,-,{CARD}"); 6].join(" "));
    for (line, want) in [
        (hand, "the card's position"),
        (repeated, "the side's next position"),
        (numbered_without_a_count, "the side's next position"),
        (count_without_cards, "does not match"),
        (six_cards, "more than 5"),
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
        "board.my_count=1 board.enemy_count=1",
        &format!("board.card=enemy,0,{CARD} board.card=me,0,{CARD}"),
    );
    assert!(read_event(&both_sides).is_ok(), "{both_sides:?}");
}

/// 値の無い色の別は誤り。
#[test]
fn a_tone_without_a_value_is_an_error() {
    let line = board_line(
        1,
        "",
        "board.card=me,-,1,2,3,4,follower,false,-,-,base,-,-,-,-,-,-,-,-,-,-,-,-",
    );
    let error = read_event(&line).expect_err("a tone without a value");
    assert!(error.to_string().contains("no tone"), "{error}");
}

/// 照合した項目には点とカードIDまたは理由がある。照合していない項目にはいずれも無い。
#[test]
fn a_card_id_a_reason_and_the_score_go_together() {
    let line = |values: &str| {
        board_line(
            1,
            "",
            &format!("board.card=me,-,1,2,3,4,follower,false,-,-,-,-,-,-,-,{values},-,-,-,-,-"),
        )
    };
    for values in ["-,-,-", "10722120,31,-", "-,3,no_match", "-,14,unclear"] {
        let parsed = read_event(&line(values));
        assert!(parsed.is_ok(), "{values}: {parsed:?}");
    }
    for values in [
        "10722120,31,unclear",
        "10722120,-,-",
        "-,31,-",
        "-,-,unclear",
        "-,3,missing",
    ] {
        assert!(read_event(&line(values)).is_err(), "{values}");
    }
}

/// 10枠が揃った行の1枠を差し替えて読む。
fn crest_line_with(position: usize, item: &str) -> String {
    let mut items = Vec::new();
    for side in ["me", "enemy"] {
        for index in 0..5 {
            items.push(format!("crest={side},{index},empty,-,-"));
        }
    }
    items[position] = item.to_string();
    format!(
        "0 0 reading turn_button.green_ring=true {}\n",
        items.join(" ")
    )
}

/// 枠の側と番号の順、状態とカードと数の組が合わない行は誤り。
#[test]
fn a_broken_crest_slot_is_an_error() {
    assert!(read_event(&crest_line_with(0, "crest=me,0,empty,-,-")).is_ok());
    for (position, item, want) in [
        (0, "crest=enemy,0,empty,-,-", "side"),
        (1, "crest=me,0,empty,-,-", "position"),
        (0, "crest=me,0,gone,-,-", "state"),
        (0, "crest=me,0,empty,10664120,-", "state"),
        (0, "crest=me,0,unknown,-,3", "state"),
        (0, "crest=me,0,present,10664120,-", "state"),
        (0, "crest=me,0,present,-,many", "count"),
        (0, "crest=me,0,present,-", "values"),
    ] {
        let error = read_event(&crest_line_with(position, item)).expect_err(item);
        assert!(error.to_string().contains(want), "{item}: {error}");
    }
}
