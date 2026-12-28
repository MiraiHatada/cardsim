//! 値の行と字下げ、消した行・キーの拒否。

mod common;

use cardsim_core::{CardId, Held, Keywords, ReserveState, Seat, Timed};
use cardsim_kamo::{ErrorKind, RecordKind, Row, ValueRow, parse_record, write_record};

fn error(text: &str) -> cardsim_kamo::ReadError {
    parse_record(text).expect_err("the record is rejected")
}

/// 永続の分と先攻・後攻のターン終了時に切れる分を指定してコストの [`Timed`] を作る。
fn timed_cost(permanent: i32, first: i32, second: i32) -> Timed<i32> {
    Timed::from_parts(permanent, [first, second])
}

/// 本体の行から、値の行を取り出す。
fn values(record: &cardsim_kamo::Record) -> Vec<ValueRow> {
    record
        .body
        .iter()
        .flat_map(|line| &line.children)
        .filter_map(|line| match &line.row {
            Row::Value(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

/// 山札から1枚引く以外で選んだカードの値の行。
fn deck_value(record: &cardsim_kamo::Record) -> ValueRow {
    values(record)
        .into_iter()
        .find(|value| matches!(value, ValueRow::Deck { .. }))
        .expect("a random deck value")
}

/// 例の `state:` の語を `written`（`{…}`）に差し替え、その行の番号も返す。
fn with_state(written: &str) -> (String, u32) {
    common::replace(
        common::REPRODUCIBLE,
        "state:{boost:1}",
        &format!("state:{written}"),
    )
}

#[test]
fn the_eight_value_kinds_are_read() {
    let record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    assert_eq!(record.kind, RecordKind::Full);
    let values = values(&record);
    // 初手・引いたカード・引く以外の山札・デッキ切れ・カード・手札・場・リーダー・選択肢・信仰。
    assert!(matches!(values[0], ValueRow::Dealt { position: 0, .. }));
    assert!(matches!(values[8], ValueRow::Drew { .. }));
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Deck { .. }))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::DeckOut { .. }))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Card(_)))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Hand { .. }))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Unit { .. }))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Leader(_)))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Choice(0)))
    );
    assert!(
        values
            .iter()
            .any(|value| matches!(value, ValueRow::Faith(2)))
    );
    assert_eq!(write_record(&record), common::REPRODUCIBLE);
}

#[test]
fn a_state_block_is_read_as_a_state() {
    let record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let ValueRow::Deck { state, .. } = deck_value(&record) else {
        unreachable!("a random deck value");
    };
    let state = state.expect("the example writes a state");
    assert_eq!(state.spellboosts, 1);
    assert_eq!(write_record(&record), common::REPRODUCIBLE);
}

/// 欄ごとに、既定から変えた状態を `{…}` に手で書いた文字列と、その状態。
fn state_fields() -> Vec<(&'static str, ReserveState)> {
    vec![
        (
            "{atk:+1}",
            ReserveState {
                atk_mod: 1,
                ..Default::default()
            },
        ),
        (
            "{life:-2}",
            ReserveState {
                life_mod: -2,
                ..Default::default()
            },
        ),
        (
            "{deck-atk:+3}",
            ReserveState {
                deck_atk_mod: 3,
                ..Default::default()
            },
        ),
        (
            "{deck-life:-4}",
            ReserveState {
                deck_life_mod: -4,
                ..Default::default()
            },
        ),
        (
            "{cost:-1}",
            ReserveState {
                cost: Timed::settled(-1),
                ..Default::default()
            },
        ),
        (
            "{cost-until-first:-1}",
            ReserveState {
                cost: timed_cost(0, -1, 0),
                ..Default::default()
            },
        ),
        (
            "{cost-until-second:+1}",
            ReserveState {
                cost: timed_cost(0, 0, 1),
                ..Default::default()
            },
        ),
        (
            "{deck-halve:2}",
            ReserveState {
                deck_halvings: 2,
                ..Default::default()
            },
        ),
        (
            "{deck-cost:-2}",
            ReserveState {
                deck_cost_add: -2,
                ..Default::default()
            },
        ),
        (
            "{lost:2}",
            ReserveState {
                held: Held::ALL.without(Held::bit(1)),
                ..Default::default()
            },
        ),
        (
            "{evolves-seen:3}",
            ReserveState {
                evolutions_seen: 3,
                ..Default::default()
            },
        ),
        (
            "{boost:1}",
            ReserveState {
                spellboosts: 1,
                ..Default::default()
            },
        ),
        (
            "{x:1}",
            ReserveState {
                x_raised: 1,
                ..Default::default()
            },
        ),
        (
            "{fused:10111110/10111120,fused-turn:7}",
            ReserveState {
                fused: vec![CardId::new(10111110), CardId::new(10111120)],
                fused_turn: 7,
                ..Default::default()
            },
        ),
        (
            "{granted:10272310.1}",
            ReserveState {
                granted: Some(Box::new(vec![(CardId::new(10272310), 0)])),
                ..Default::default()
            },
        ),
        (
            "{kw:ward/rush}",
            ReserveState {
                keywords: Keywords::RUSH.union(Keywords::WARD),
                ..Default::default()
            },
        ),
        (
            "{fused-turn:7}",
            ReserveState {
                fused_turn: 7,
                ..Default::default()
            },
        ),
    ]
}

#[test]
fn every_state_field_reads_and_writes() {
    for (written, expected) in state_fields() {
        let (text, _) = with_state(written);
        let record = parse_record(&text).unwrap_or_else(|error| panic!("{written}: {error}"));
        let ValueRow::Deck { state, .. } = deck_value(&record) else {
            unreachable!("a random deck value");
        };
        assert_eq!(state.as_deref(), Some(&expected), "{written}");
        assert_eq!(write_record(&record), text, "{written} writes back");
    }
}

/// コストの3つの欄は、和が `i32` を超える値でもそのまま読めて、そのまま書き戻せる。
#[test]
fn cost_fields_at_the_bounds_read_back_as_written() {
    let written = "{cost:-2147483648,cost-until-first:-1,cost-until-second:+1}";
    let (text, _) = with_state(written);
    let record = parse_record(&text).expect("each field is in range");
    let ValueRow::Deck { state, .. } = deck_value(&record) else {
        unreachable!("a random deck value");
    };
    let cost = state.expect("the state is read").cost;
    assert_eq!(cost.permanent(), i32::MIN);
    assert_eq!(cost.until(Seat::First), -1);
    assert_eq!(cost.until(Seat::Second), 1);
    assert_eq!(write_record(&record), text);
}
#[test]
fn a_state_with_every_field_reads_and_writes() {
    let (text, _) = with_state(
        "{atk:+1,life:-2,deck-atk:+3,deck-life:-4,cost:-1,cost-until-first:-1,\
         cost-until-second:+1,deck-halve:2,deck-cost:-2,lost:2,evolves-seen:3,boost:1,x:2,\
         fused:10111110/10111120,granted:10272310.1,kw:ward/rush,fused-turn:7}",
    );
    let record = parse_record(&text).expect("the record is readable");
    assert_eq!(
        write_record(&record),
        text,
        "the fields keep the table order"
    );
}

#[test]
fn a_value_position_that_is_not_concrete_is_record_kind() {
    for (old, new) in [
        (
            "random hand second pos:1 id:11112110",
            "random hand second pos:? id:11112110",
        ),
        (
            "random unit second pos:2 id:11112110",
            "random unit second pos:! id:11112110",
        ),
        (
            "dealt first pos:1 id:11111110",
            "dealt first pos:? id:11111110",
        ),
    ] {
        let (text, _) = common::replace(common::REPRODUCIBLE, old, new);
        let line = common::line_of(&text, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::KindMismatch, "{new}");
        assert_eq!(error.line, line, "{new}");
    }
}

#[test]
#[should_panic(expected = "the writer's output is not readable")]
fn a_one_sided_pair_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let opening = record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Opening(_)))
        .expect("an opening row");
    let Row::Value(ValueRow::Dealt { state, .. }) = &mut opening.children[0].row else {
        panic!("the first opening value is dealt");
    };
    // 融合したカードがあれば最後に融合したターンも必要。
    *state = Some(Box::new(ReserveState {
        fused: vec![CardId::new(10111110)],
        ..Default::default()
    }));
    let _ = write_record(&record);
}

#[test]
fn one_space_of_indentation_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "  drew first id:11111140",
        " drew first id:11111140",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn three_spaces_of_indentation_are_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "  drew first id:11111140",
        "   drew first id:11111140",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

// 値の行は、属する行のすぐ後に字下げして置く [kamo:values]。
#[test]
fn a_value_without_a_parent_row_is_rejected() {
    let (text, _) =
        common::insert_before(common::REPRODUCIBLE, "opening hash:", "  drew first id:1");
    let line = common::line_of(&text, "  drew first");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_value_in_the_header_is_rejected() {
    let (text, _) = common::insert_before(common::REPRODUCIBLE, "seat first", "  drew first id:1");
    let line = common::line_of(&text, "  drew first");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_value_under_the_result_of_a_full_record_is_rejected() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "result first-wins hash:0000000000000017",
        "result first-wins hash:0000000000000017\n  drew first id:1",
    );
    let line = text.lines().count() as u32;
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

/// 行 `line`（1から）の `needle` の頭の列（1から）。列は字で数える。
fn column_of(text: &str, line: u32, needle: &str) -> u32 {
    let line = text
        .lines()
        .nth(line as usize - 1)
        .unwrap_or_else(|| panic!("line {line} is not in the record"));
    let at = line
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} is not on line {line}"));
    line[..at].chars().count() as u32 + 1
}

/// その行の `state:` の語の列（1から）。
fn state_column(text: &str, line: u32) -> u32 {
    column_of(text, line, "state:")
}

/// その行の `id:` の語の列（1から）。
fn id_column(text: &str, line: u32) -> u32 {
    column_of(text, line, "id:")
}

#[test]
fn a_state_word_outside_a_deck_value_is_an_unknown_key() {
    // 状態を書けるのは `drew`・`dealt`・`random deck` の行だけ。ほかの行では知らないキー。
    for (old, new) in [
        (
            "random card id:11111140",
            "random card id:11111140 state:{boost:1}",
        ),
        (
            "play hand:4 id:11111110",
            "play hand:4 id:11111110 state:{boost:1}",
        ),
    ] {
        let (text, line) = common::replace(common::REPRODUCIBLE, old, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::UnknownKey, "{new}");
        assert_eq!(error.line, line, "{new}");
        assert_eq!(error.column, state_column(&text, line), "{new}");
    }
}

#[test]
fn a_state_word_in_an_observed_record_is_an_unknown_key() {
    // 観測の記録の `drew` は出来事の行で、カードの値の `id` だけを持つ。
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "drew first id:11111140",
        "drew first id:11111140 state:{boost:1}",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(error.line, line);
    assert_eq!(error.column, state_column(&text, line));
}

#[test]
fn a_state_word_whose_value_does_not_start_with_a_block_is_lexical() {
    for written in ["boost", "\"{boost:1}\"", "1"] {
        let (text, line) = common::replace(
            common::REPRODUCIBLE,
            "state:{boost:1}",
            &format!("state:{written}"),
        );
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::Lexical, "{written}");
        assert_eq!(error.line, line, "{written}");
        assert_eq!(error.column, state_column(&text, line), "{written}");
    }
}

#[test]
fn a_state_word_that_is_not_right_after_the_id_is_a_key_order() {
    for new in [
        // `pos` と `id` の間。
        "dealt first pos:1 state:{boost:1} id:11111110",
        // `id` より前。
        "random deck first state:{boost:1} id:11111110",
    ] {
        let old = if new.starts_with("dealt") {
            "dealt first pos:1 id:11111110"
        } else {
            "random deck first id:11111110 [星読みの見習い] state:{boost:1}"
        };
        let (text, line) = common::replace(common::REPRODUCIBLE, old, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::KeyOrder, "{new}");
        assert_eq!(error.line, line, "{new}");
        assert_eq!(error.column, state_column(&text, line), "{new}");
    }
}

#[test]
fn the_old_state_number_is_lexical() {
    // `#n` は文法から消えた。
    for (text, line) in [
        common::replace(
            common::REPRODUCIBLE,
            "random deck first id:11111110 [星読みの見習い] state:{boost:1}",
            "random deck first id:11111110#2",
        ),
        common::replace(
            common::REPRODUCIBLE,
            "random hand second pos:1 id:11112110",
            "random hand second pos:1 id:11112110#2",
        ),
    ] {
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::Lexical);
        assert_eq!(error.line, line);
        assert_eq!(error.column, id_column(&text, line));
    }
}

#[test]
fn a_state_block_inside_the_id_word_is_lexical() {
    // 状態は `id` の後ろの別の語。語の途中の `{…}` は字句でない。
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "id:11111110 [星読みの見習い] state:{boost:1}",
        "id:11111110{boost:1}",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
    // 誤りは語の途中の `{` を指す。
    assert_eq!(error.column, column_of(&text, line, "{"));
}

/// 正規形でない状態を、その行の `state` の語の列から始まる誤りとして返す。
fn state_error(written: &str, kind: ErrorKind) {
    let (text, _) = with_state(written);
    let error = error(&text);
    assert_eq!(error.kind, kind, "{written}");
    let line = common::line_of(&text, "random deck first");
    assert_eq!(error.line, line, "{written}");
    assert_eq!(error.column, state_column(&text, line), "{written}");
}

#[test]
fn a_state_that_is_not_canonical_is_rejected() {
    for written in [
        // 順の違い。
        "{boost:1,cost:-1}",
        // キーの重なり。
        "{cost:-1,cost:-1}",
        // 既定と同じ値。
        "{cost:0}",
        "{cost:+0}",
        "{boost:0}",
        "{fused:-,fused-turn:1}",
        // 空の `{}`。
        "{}",
        // キーワードの語の順。
        "{kw:rush/ward}",
        // 失った能力の番号の順。
        "{lost:2/1}",
        // 組で決まる欄の片方だけ（融合したカードとそのターン）。
        "{fused:10111110}",
    ] {
        state_error(written, ErrorKind::NotCanonical);
    }
}

#[test]
fn a_state_with_a_wrong_shape_is_lexical() {
    for written in [
        // 知らないキー。
        "{foo:1}",
        // 古いコストの語。
        "{turn-cost:-1}",
        "{opp-turn-cost:+1}",
        "{opp-turn-cost-until:12}",
        // `+` の無い正の数。
        "{cost:1}",
        // 回数に符号を付けた。
        "{boost:+1}",
        // 知らないキーワード。
        "{kw:foo}",
        // キーの無い値。
        "{cost}",
        // カードIDの無い融合。
        "{fused:/,fused-turn:1}",
    ] {
        state_error(written, ErrorKind::Lexical);
    }
}

#[test]
fn a_dealt_position_that_skips_the_order_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "dealt first pos:2 id:11111120",
        "dealt first pos:3 id:11111120",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_second_opening_is_rejected() {
    let (text, line) = common::insert_before(
        common::REPRODUCIBLE,
        "result first-wins",
        "opening hash:0000000000000001",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

/// `opening` の無い記録は、再現できる記録も観測の記録も、本体の最初の行で `not canonical`。
#[test]
fn a_record_without_an_opening_is_rejected() {
    for record in [common::REPRODUCIBLE, common::REPLAY_ONLY] {
        let mut text = String::new();
        for line in record
            .lines()
            .filter(|line| !line.starts_with("opening") && !line.starts_with("  dealt"))
        {
            text.push_str(line);
            text.push('\n');
        }
        let index = text
            .lines()
            .position(|line| line.starts_with("mulligan first"))
            .expect("the first mulligan");
        let line = u32::try_from(index + 1).expect("a small line number");
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical);
        assert_eq!(error.line, line);
    }
}

#[test]
fn a_turn_that_does_not_follow_a_move_is_rejected() {
    let (text, line) =
        common::insert_before(common::REPRODUCIBLE, "mulligan first", "turn 1 first");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

/// 字下げの無い値の行は、`drew`・`dealt` も `random` で始まる行も `not canonical`。
#[test]
fn a_value_row_without_indent_is_not_canonical() {
    for row in ["random leader second", "drew first id:11111110"] {
        let (text, line) = common::insert_before(common::REPRODUCIBLE, "end hash:", row);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{row}");
        assert_eq!(error.line, line, "{row}");
    }
}

/// 観測の記録は見逃した指し手を書かないので、続く `turn` も、`opening` の直後の `turn` も読める。
#[test]
fn an_observed_record_reads_turns_without_moves_between_them() {
    let consecutive =
        common::REPLAY_ONLY.replace("play hand:4 id:11111110 [星読みの見習い]\nend\n", "");
    assert_ne!(consecutive, common::REPLAY_ONLY);
    parse_record(&consecutive).expect("consecutive turns in an observed record");

    let start = common::REPLAY_ONLY
        .find("mulligan first")
        .expect("the mulligan");
    let end = common::REPLAY_ONLY
        .find("\nturn 1 first")
        .expect("the first turn");
    let mut no_mulligan = common::REPLAY_ONLY.to_string();
    no_mulligan.replace_range(start..end, "");
    parse_record(&no_mulligan).expect("a turn right after the opening in an observed record");
}

// 初手の値の行は席ごとに続けて置き、席の間で交互にしない [kamo:values]。
#[test]
fn the_opening_dealt_values_are_not_interleaved_between_the_seats() {
    let mut text = String::new();
    for line in common::REPRODUCIBLE.lines() {
        if line.starts_with("  dealt ") {
            continue;
        }
        if line.starts_with("mulligan first") {
            text.push_str("  dealt first pos:1 id:11111110\n");
            text.push_str("  dealt second pos:1 id:11112110\n");
            text.push_str("  dealt first pos:2 id:11111120\n");
            text.push_str("  dealt first pos:3 id:11111130\n");
            text.push_str("  dealt first pos:4 id:11111110\n");
            text.push_str("  dealt second pos:2 id:11112110\n");
            text.push_str("  dealt second pos:3 id:11112110\n");
            text.push_str("  dealt second pos:4 id:11112110\n");
        }
        text.push_str(line);
        text.push('\n');
    }
    let line = common::line_of(&text, "  dealt first pos:2");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_known_body_row_under_a_value_row_is_not_canonical() {
    let (text, line) = common::insert_before(
        common::REPRODUCIBLE,
        "play hand:4",
        "  play hand:1 id:11111110",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_count_dealt_value_in_a_reproducible_record_is_record_kind() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "dealt first pos:1 id:11111110",
        "dealt first count:2",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_deck_out_drew_in_an_observed_record_is_record_kind() {
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "  drew first id:11111140",
        "  drew first deck-out:reaper",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_dealt_position_past_the_opening_hand_is_rejected() {
    // 初手の `pos` は最初の手札の枚数まで。先攻の5枚目は `not canonical`。
    let (text, line) = common::insert_before(
        common::REPRODUCIBLE,
        "  dealt second pos:1",
        "  dealt first pos:5 id:11111140",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
    assert_eq!(error.column, 15);
}

#[test]
fn a_dealt_event_position_past_the_opening_hand_is_rejected() {
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "dealt first pos:1 id:11111110",
        "dealt first pos:5 id:11111110",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
    assert_eq!(error.column, 15);
}

#[test]
fn a_unit_value_position_past_the_board_slots_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "random unit second pos:2 id:11112110",
        "random unit second pos:6 id:11112110",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
    assert_eq!(error.column, 22);
}

#[test]
fn the_largest_choice_and_faith_numbers_read_and_write() {
    let (text, _) = common::replace(common::REPRODUCIBLE, "random choice 1", "random choice 256");
    let record = parse_record(&text).expect("choice 256 is readable");
    assert!(
        record
            .body
            .iter()
            .flat_map(|line| &line.children)
            .any(|line| { matches!(line.row, Row::Value(ValueRow::Choice(255))) }),
        "the record stores the 0-based index 255"
    );
    assert_eq!(write_record(&record), text, "choice 256 writes back");

    let (text, _) = common::replace(common::REPRODUCIBLE, "random faith 3", "random faith 256");
    let record = parse_record(&text).expect("faith 256 is readable");
    assert!(
        record
            .body
            .iter()
            .flat_map(|line| &line.children)
            .any(|line| { matches!(line.row, Row::Value(ValueRow::Faith(255))) }),
        "the record stores the 0-based part 255"
    );
    assert_eq!(write_record(&record), text, "faith 256 writes back");

    for (old, new) in [
        ("random choice 1", "random choice 257"),
        ("random faith 3", "random faith 257"),
    ] {
        let (text, line) = common::replace(common::REPRODUCIBLE, old, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{new}");
        assert_eq!(error.line, line, "{new}");
    }
}

#[test]
fn a_position_or_number_of_zero_is_not_canonical() {
    for (old, new) in [
        ("dealt first pos:1", "dealt first pos:0"),
        ("random hand second pos:1", "random hand second pos:0"),
        ("random unit second pos:2", "random unit second pos:0"),
        ("random choice 1", "random choice 0"),
        ("random faith 3", "random faith 0"),
    ] {
        let (text, line) = common::replace(common::REPRODUCIBLE, old, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{new}");
        assert_eq!(error.line, line, "{new}");
    }
}

#[test]
fn the_old_viewpoint_row_is_an_unknown_row() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "viewpoint none", "observer none");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
}

#[test]
fn the_old_seed_row_is_an_unknown_row_with_a_note() {
    let (text, _) = common::insert_before(
        common::REPRODUCIBLE,
        "opening hash:",
        "seed 12345 hash:0000000000000001",
    );
    let line = common::line_of(&text, "seed 12345");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
    assert!(
        error.to_string().contains("before value rows"),
        "the error names the old form: {error}"
    );
}

#[test]
fn the_old_reseed_row_is_an_unknown_row_with_a_note() {
    let (text, _) = common::insert_before(
        common::REPRODUCIBLE,
        "result first-wins",
        "reseed 5 deck:keep",
    );
    let line = common::line_of(&text, "reseed 5");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
    assert!(
        error.to_string().contains("before value rows"),
        "the error names the old form: {error}"
    );
}

#[test]
fn the_old_version_row_is_an_unknown_row() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "format rotation environment:10.3",
        "version environment:10 revision:3",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
}

#[test]
fn a_record_line_without_a_kind_is_rejected() {
    let (text, line) = common::replace(common::REPRODUCIBLE, "kamo 1 record full", "kamo 1 record");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_record_line_with_an_unknown_kind_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "kamo 1 record full",
        "kamo 1 record dance",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}
