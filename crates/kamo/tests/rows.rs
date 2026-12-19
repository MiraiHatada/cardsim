//! 行の文法の拒否と、ハッシュと `Action` の対応。

mod common;

use cardsim_core::{Action, CardId, Pick, Seat, Target};
use cardsim_kamo::{
    ActionCard, AttackRow, AttackTarget, BodyLine, CardEvent, CardValue, DealtCards, DealtRow,
    EndRow, ErrorKind, Hash, MulliganCards, MulliganRow, PlayRow, Position, Record, Row,
    action_to_row, parse_deck, parse_guess, parse_record, record_hash, write_record,
};

fn error(text: &str) -> cardsim_kamo::ReadError {
    parse_record(text).expect_err("the record is rejected")
}

#[test]
fn the_three_record_format_lines_are_written() {
    let base = "format rotation environment:10.3";
    for line in [
        "format rotation environment:10.3",
        "format unlimited environment:9.1 limits:0",
        "format infinity environment:8.0",
    ] {
        let text = common::REPRODUCIBLE.replace(base, line);
        let record = parse_record(&text).expect("the record reads");
        let written = write_record(&record);
        assert_eq!(written.lines().nth(1), Some(line), "{written}");
    }
}

#[test]
fn a_record_format_line_needs_the_list_serial_only_for_unlimited() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "format rotation environment",
        "format unlimited environment",
    );
    let missing = error(&text);
    assert_eq!(missing.kind, ErrorKind::NotCanonical);
    assert_eq!(missing.line, 2);

    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "environment:10.3",
        "environment:10.3 limits:0",
    );
    let extra = error(&text);
    assert_eq!(extra.kind, ErrorKind::UnknownKey);
    assert_eq!(extra.line, 2);
}

#[test]
fn an_unknown_record_format_word_is_rejected() {
    let (text, _) = common::replace(common::REPRODUCIBLE, "format rotation", "format modern");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, 2);
}

// 見出しのキーは文書が示す順に置く [kamo:header]。
#[test]
fn a_key_out_of_order_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "format rotation environment:10.3",
        "format unlimited limits:0 environment:10.3",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KeyOrder);
    assert_eq!(error.line, line);
}

#[test]
fn the_old_environment_and_revision_keys_are_refused_with_the_new_form() {
    for line in [
        "format rotation environment:10 revision:3",
        "format rotation revision:3 environment:10",
    ] {
        let (text, line_number) = common::replace(
            common::REPRODUCIBLE,
            "format rotation environment:10.3",
            line,
        );
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{line}");
        assert_eq!(error.line, line_number, "{line}");
        assert!(
            error
                .to_string()
                .contains("environment:<card set>.<revision>"),
            "the error names the new form: {error}"
        );
    }
}

#[test]
fn a_format_row_in_the_body_is_not_canonical() {
    let (text, line) = common::insert_before(
        common::REPRODUCIBLE,
        "result first-wins",
        "format rotation environment:10.3",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn an_unknown_row_is_rejected() {
    let (text, line) = common::insert_before(common::REPRODUCIBLE, "result first-wins", "dance");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
}

#[test]
fn an_unknown_key_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "agent:human",
        "agent:human color:blue",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::UnknownKey);
    assert_eq!(error.line, line);
}

#[test]
fn an_event_row_in_a_reproducible_record_is_rejected() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "choose enemy:3 id:11112110",
        "choose enemy:3 id:11112110\n  gap",
    );
    let line = common::line_of(&text, "  gap");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn an_unknown_id_in_a_reproducible_record_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "play hand:4 id:11111110",
        "play hand:4 id:?",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_hash_in_a_replay_only_record_is_rejected() {
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "play hand:4 id:11111110 [星読みの見習い]",
        "play hand:4 id:11111110 hash:0000000000000012 [星読みの見習い]",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

// 再現できる記録で、`opening` と `end` の `hash` は省いても読める [kamo:rows]。
#[test]
fn an_opening_without_a_hash_in_a_reproducible_record_is_read() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "opening hash:0000000000000001",
        "opening",
    );
    let record = parse_record(&text).expect("the hash may be omitted");
    assert!(record.body.iter().any(|line| matches!(
        &line.row,
        Row::Opening(opening) if opening.hash.is_none()
    )));
}

#[test]
fn an_end_without_a_hash_in_a_reproducible_record_is_read() {
    let (text, _) = common::replace(common::REPRODUCIBLE, "end hash:0000000000000015", "end");
    let record = parse_record(&text).expect("the hash may be omitted");
    assert!(record.body.iter().any(|line| matches!(
        &line.row,
        Row::End(end) if end.hash.is_none()
    )));
}

/// 再現できる記録の `result` は `hash` を省いても読める [kamo:result]。
#[test]
fn a_result_without_a_hash_in_a_reproducible_record_is_read() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "result first-wins hash:0000000000000017",
        "result first-wins",
    );
    let record = parse_record(&text).expect("the hash may be omitted");
    assert!(record.result.value.hash.is_none());
}

#[test]
fn a_hash_on_a_play_row_in_a_reproducible_record_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "play hand:4 id:11111110",
        "play hand:4 id:11111110 hash:0000000000000012",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn an_end_with_a_hash_in_a_replay_only_record_is_rejected() {
    let (text, line) =
        common::replace_exact(common::REPLAY_ONLY, "end", "end hash:0000000000000012");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_result_with_a_hash_in_a_replay_only_record_is_rejected() {
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "result unknown",
        "result unknown hash:0000000000000012",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_from_row_without_a_seed_is_rejected() {
    let (text, _) = common::insert_before(
        common::REPLAY_ONLY,
        "opening",
        "from record:0123456789abcdef step:3",
    );
    let line = common::line_of(&text, "from record:");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_visible_hand_with_a_count_is_rejected() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "hand first:visible second:hidden",
        "hand first:visible second:visible",
    );
    let line = common::line_of(&text, "dealt second count:4");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_visible_hand_with_a_count_mulligan_is_rejected() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "hand first:visible second:hidden",
        "hand first:visible second:visible",
    );
    let (text, _) = common::replace(
        &text,
        "dealt second count:4",
        "dealt second pos:1 id:11111120",
    );
    let line = common::line_of(&text, "mulligan second count:1");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_hidden_hand_with_a_pos_is_rejected() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "dealt second count:4",
        "dealt second pos:1 id:11111120",
    );
    let line = common::line_of(&text, "dealt second pos:1");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_hidden_hand_with_a_return_is_rejected() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "mulligan second count:1",
        "mulligan second return:1",
    );
    let line = common::line_of(&text, "mulligan second return:");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_hidden_hand_with_a_returned_card_is_rejected() {
    let (text, _) = common::replace(common::REPLAY_ONLY, "returned first", "returned second");
    let line = common::line_of(&text, "returned second");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_row_with_an_unknown_card_has_no_action() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "play hand:4 id:11111110",
        "play hand:4 id:?",
    );
    let record = parse_record(&text).expect("the record is readable");
    let line = record
        .body
        .iter()
        .find(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    assert_eq!(line.action(), None);
}

#[test]
fn a_mark_on_an_event_row_is_rejected() {
    let (text, _) = common::replace(common::REPLAY_ONLY, "gap", "^ gap");
    let line = common::line_of(&text, "^ gap");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_mark_of_the_turn_owner_is_rejected() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "play hand:4 id:11111110",
        "^ play hand:4 id:11111110",
    );
    let line = common::line_of(&text, "^ play");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_seat_mark_round_trips() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "play hand:4 id:11111110",
        "v play hand:4 id:11111110",
    );
    let record = parse_record(&text).expect("the record is readable");
    let line = record
        .body
        .iter()
        .find(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    assert_eq!(line.mark, Some(Seat::Second));
    assert_eq!(write_record(&record), text);
}

#[test]
fn a_mulligan_return_past_the_opening_hand_is_rejected() {
    for returned in ["5", "9"] {
        let (text, line) = common::replace(
            common::REPRODUCIBLE,
            "mulligan first return:1,3",
            &format!("mulligan first return:{returned}"),
        );
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{returned}");
        assert_eq!(error.line, line, "{returned}");
        assert_eq!(error.column, 16, "{returned}");
    }
}

#[test]
fn a_repeated_mulligan_return_position_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "mulligan first return:1,3",
        "mulligan first return:1,1",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
    assert_eq!(error.column, 16);
}

#[test]
fn a_mulligan_return_of_zero_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "mulligan first return:1,3",
        "mulligan first return:0",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
    assert_eq!(error.column, 16);
}

#[test]
fn a_board_position_past_the_board_slots_is_rejected() {
    for (old, new, column) in [
        ("attack unit:2", "attack unit:6", 8),
        (
            "attack unit:2 id:11111110 target:leader",
            "attack unit:2 id:11111110 target:6 target-id:11112110",
            27,
        ),
        ("play hand:4", "evolve unit:6", 8),
        ("choose enemy:3", "choose enemy:6", 8),
        ("choose enemy:3", "choose ally:6", 8),
    ] {
        let (text, line) = common::replace(common::REPRODUCIBLE, old, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{new}");
        assert_eq!(error.line, line, "{new}");
        assert_eq!(error.column, column, "{new}");
    }
}

#[test]
#[should_panic(expected = "the writer's output is not readable")]
fn the_largest_position_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let play = record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    let Row::Play(play) = &mut play.row else {
        unreachable!("a play row");
    };
    play.hand = Position::Index(usize::MAX);
    let _ = write_record(&record);
}

#[test]
fn a_return_with_an_unknown_position_in_a_reproducible_record_is_rejected() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "mulligan first return:1,3",
        "mulligan first return:1,?",
    );
    let line = common::line_of(&text, "mulligan first return:1,?");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn a_return_with_an_unknown_position_round_trips_in_a_replay_only_record() {
    let (text, _) = common::replace(
        common::REPLAY_ONLY,
        "mulligan first return:1,3",
        "mulligan first return:1,?",
    );
    let record = parse_record(&text).expect("the record is readable");
    assert_eq!(write_record(&record), text);
}

#[test]
fn a_count_mulligan_in_a_reproducible_record_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "mulligan second return:-",
        "mulligan second count:1",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::KindMismatch);
    assert_eq!(error.line, line);
}

#[test]
fn an_unknown_deck_row_is_rejected() {
    let (text, line) = common::replace(common::DECK, "class sword", "dance");
    let error = parse_deck(&text).expect_err("the deck is rejected");
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, line);
}

// 仮定のシートのデッキは `source:assumed` だけ [kamo:guess]。
#[test]
fn an_observed_deck_in_a_guess_is_rejected() {
    let (text, line) = common::replace(common::GUESS, "source:assumed", "source:observed");
    let error = parse_guess(&text).expect_err("the guess is rejected");
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn an_assumed_deck_in_a_record_is_rejected() {
    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "deck first source:observed",
        "deck first source:assumed",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn the_hash_is_fnv_1a_and_sixteen_lowercase_digits() {
    assert_eq!(Hash::of(b"").value(), 14695981039346656037);
    assert_eq!(Hash::of(b"a").value(), 0xaf63dc4c8601ec8c);
    assert_eq!(Hash::of(b"a").to_string(), "af63dc4c8601ec8c");
}

#[test]
fn the_record_hash_ignores_annotations_and_blank_lines() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let before = record_hash(&record);
    record.header.before.push("自由な注釈".to_string());
    record.format.annotations.trailing = Some("; 行の終わり".to_string());
    record
        .body
        .get_mut(0)
        .expect("the opening")
        .annotations
        .generated
        .push(cardsim_kamo::Generated {
            word: 0,
            text: "生成の注釈".to_string(),
        });
    record.seats[0]
        .annotations
        .before
        .push("前の注釈".to_string());
    let text = write_record(&record);
    let read = parse_record(&text).expect("the annotated record is readable");
    assert_eq!(record_hash(&read), before);
}

#[test]
fn the_record_hash_follows_the_canonical_lines() {
    let first = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let second = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    assert_eq!(record_hash(&first), record_hash(&second));
    let mut changed = second;
    changed.result.value.value = cardsim_kamo::ResultValue::SecondWins;
    assert_ne!(record_hash(&first), record_hash(&changed));
}

fn card_of(card: ActionCard) -> CardId {
    let index = match card {
        ActionCard::Hand(index) | ActionCard::Enemy(index) | ActionCard::Ally(index) => index,
    };
    CardId::new(11111110 + index as u32)
}

#[test]
fn an_action_survives_the_row_conversion() {
    let actions = [
        Action::Mulligan { swap: 0b1010 },
        Action::Play { hand: 2 },
        Action::Attack {
            attacker: 1,
            target: Target::Leader,
        },
        Action::Attack {
            attacker: 1,
            target: Target::Follower(3),
        },
        Action::Evolve { unit: 0 },
        Action::SuperEvolve { unit: 4 },
        Action::Engage { unit: 2 },
        Action::Fuse { hand: 3 },
        Action::Choose(Pick::Enemy(1)),
        Action::Choose(Pick::Ally(0)),
        Action::Choose(Pick::Hand(4)),
        Action::Choose(Pick::Mode(2)),
        Action::Choose(Pick::EnemyLeader),
        Action::Choose(Pick::Done),
        Action::ArmExtraPp,
        Action::EndTurn,
    ];
    for action in actions {
        let hash = matches!(action, Action::EndTurn).then(|| Hash::new(7));
        let line = action_to_row(action, Seat::First, hash, &card_of);
        assert_eq!(line.action(), Some(action), "{action:?}");
    }
}

#[test]
fn a_replay_only_row_has_no_action() {
    let record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    for line in &record.body {
        let unknown = match &line.row {
            Row::Play(play) => matches!(play.hand, cardsim_kamo::Position::Unknown),
            Row::Mulligan(mulligan) => {
                matches!(mulligan.cards, cardsim_kamo::MulliganCards::Count(_))
            }
            _ => false,
        };
        if unknown {
            assert_eq!(line.action(), None);
        }
    }
}

/// `Action` から作る行はカードをその時点の値で持つ。席を写すのは `mulligan` の行で、`hash` を持つのは `EndTurn` の行だけ。
#[test]
fn an_action_row_carries_the_card_the_seat_and_only_an_end_hash() {
    let mulligan = action_to_row(
        Action::Mulligan { swap: 0b1010 },
        Seat::Second,
        None,
        &card_of,
    );
    assert_eq!(
        mulligan.row,
        Row::Mulligan(MulliganRow {
            seat: Seat::Second,
            cards: MulliganCards::Returned(vec![Position::Index(1), Position::Index(3)]),
        })
    );

    let play = action_to_row(Action::Play { hand: 2 }, Seat::First, None, &card_of);
    assert_eq!(
        play.row,
        Row::Play(PlayRow {
            hand: Position::Index(2),
            card: CardValue::Id(card_of(ActionCard::Hand(2))),
        })
    );

    let attack = action_to_row(
        Action::Attack {
            attacker: 1,
            target: Target::Follower(3),
        },
        Seat::First,
        None,
        &card_of,
    );
    assert_eq!(
        attack.row,
        Row::Attack(AttackRow {
            unit: Position::Index(1),
            card: CardValue::Id(card_of(ActionCard::Ally(1))),
            target: AttackTarget::Follower {
                position: Position::Index(3),
                card: CardValue::Id(card_of(ActionCard::Enemy(3))),
            },
        })
    );

    let end = action_to_row(Action::EndTurn, Seat::First, Some(Hash::new(7)), &card_of);
    assert_eq!(
        end.row,
        Row::End(EndRow {
            hash: Some(Hash::new(7))
        })
    );
}

/// 位置かカードの値が `?`・`!` の行からは `Action` を作らない。
#[test]
fn a_row_with_an_unreadable_value_has_no_action() {
    for (old, new) in [
        ("play hand:? id:11112110", "play hand:4 id:!"),
        ("play hand:? id:11112110", "play hand:4 id:?"),
        ("play hand:? id:11112110", "play hand:! id:11112110"),
        ("play hand:? id:11112110", "play hand:? id:11112110"),
    ] {
        let (text, _) = common::replace(common::REPLAY_ONLY, old, new);
        let record = parse_record(&text).expect("an observed record with an unreadable value");
        let row = record
            .body
            .iter()
            .find(|line| match &line.row {
                Row::Play(play) => {
                    matches!(play.card, CardValue::Unknown | CardValue::Unreadable)
                        || matches!(play.hand, Position::Unknown | Position::Unreadable)
                }
                _ => false,
            })
            .unwrap_or_else(|| panic!("{new} is not in the body"));
        assert_eq!(row.action(), None, "{new}");
    }
}

#[test]
fn a_record_with_a_body_line_writes_and_reads() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body.push(action_to_row(
        Action::EndTurn,
        Seat::Second,
        Some(Hash::new(0x99)),
        &card_of,
    ));
    let text = write_record(&record);
    let read: Record = parse_record(&text).expect("the written record is readable");
    assert_eq!(read, record);
}

#[test]
fn the_largest_mode_number_reads_and_writes() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "choose enemy:3 id:11112110",
        "choose mode:4294967296",
    );
    let record = parse_record(&text).expect("mode 4294967296 is readable");
    assert!(
        record.body.iter().any(|line| matches!(
            line.row,
            Row::Choose(cardsim_kamo::ChooseRow {
                pick: cardsim_kamo::ChoosePick::Mode(u32::MAX),
            })
        )),
        "the record stores the 0-based mode u32::MAX"
    );
    assert_eq!(write_record(&record), text, "mode 4294967296 writes back");

    let (text, line) = common::replace(
        common::REPRODUCIBLE,
        "choose enemy:3 id:11112110",
        "choose mode:4294967297",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_move_position_or_number_of_zero_is_not_canonical() {
    for (old, new) in [
        ("play hand:4", "play hand:0"),
        ("attack unit:2", "attack unit:0"),
        (
            "attack unit:2 id:11111110 target:leader",
            "attack unit:2 id:11111110 target:0 target-id:11112110",
        ),
        ("choose enemy:3", "choose enemy:0"),
        ("choose enemy:3 id:11112110", "choose mode:0"),
        ("mulligan first return:1,3", "mulligan first return:0,3"),
    ] {
        let (text, line) = common::replace(common::REPRODUCIBLE, old, new);
        let error = error(&text);
        assert_eq!(error.kind, ErrorKind::NotCanonical, "{new}");
        assert_eq!(error.line, line, "{new}");
    }
}

#[test]
fn a_mark_in_a_deck_section_is_rejected() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "card 11111110 [星読みの見習い] count:3",
        "^ card 11111110 [星読みの見習い] count:3",
    );
    let line = common::line_of(&text, "^ card");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_mark_on_a_header_line_is_rejected() {
    let (text, _) = common::replace(
        common::REPRODUCIBLE,
        "format rotation environment",
        "v format rotation environment",
    );
    let line = common::line_of(&text, "v format");
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_deck_file_read_as_a_record_is_rejected() {
    let error = parse_record(common::DECK).expect_err("the deck is not a record");
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, 1);
}

#[test]
fn a_record_read_as_a_deck_is_rejected() {
    let error = parse_deck(common::REPRODUCIBLE).expect_err("the record is not a deck");
    assert_eq!(error.kind, ErrorKind::UnknownRow);
    assert_eq!(error.line, 1);
}

#[test]
fn a_guess_without_a_deck_section_is_rejected() {
    let mut text = String::new();
    for line in common::GUESS.lines() {
        if !line.starts_with("deck ") && !line.starts_with("card ") && line != "end-deck" {
            text.push_str(line);
            text.push('\n');
        }
    }
    let line = common::line_of(&text, "record ");
    let error = parse_guess(&text).expect_err("the guess is rejected");
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 52, column 1: not canonical")]
fn an_event_row_in_a_reproducible_record_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body.push(BodyLine::new(Row::Gap));
    let _ = write_record(&record);
}

// `dealt` は `opening` の下だけに置ける [kamo:events]。
#[test]
fn a_dealt_event_under_a_turn_row_is_rejected() {
    let (text, line) = common::insert_before(
        common::REPLAY_ONLY,
        "  drew first id:11111160",
        "  dealt first pos:1 id:11111110",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_returned_event_under_a_turn_row_is_rejected() {
    let (text, line) = common::insert_before(
        common::REPLAY_ONLY,
        "  drew first id:11111160",
        "  returned first id:11111110",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

#[test]
fn a_dealt_event_under_a_mulligan_row_is_rejected() {
    let (text, line) = common::insert_before(
        common::REPLAY_ONLY,
        "  returned first id:11111110",
        "  dealt first pos:4 id:11111140",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line);
}

// `dealt` は `result` の下に置けない [kamo:events]。
#[test]
fn a_dealt_event_under_the_result_is_rejected() {
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "result unknown",
        "result unknown\n  dealt first pos:4 id:11111140",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line + 1);
}

#[test]
fn a_returned_event_under_the_result_is_rejected() {
    let (text, line) = common::replace(
        common::REPLAY_ONLY,
        "result unknown",
        "result unknown\n  returned first id:11111110",
    );
    let error = error(&text);
    assert_eq!(error.kind, ErrorKind::NotCanonical);
    assert_eq!(error.line, line + 1);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 41, column 3: not canonical")]
fn a_dealt_result_event_stops_the_writer() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    record
        .result_events
        .push(BodyLine::new(Row::Dealt(DealtRow {
            seat: Seat::First,
            cards: DealtCards::Visible {
                position: Position::Index(0),
                card: CardValue::Id(CardId::new(11111140)),
            },
        })));
    let _ = write_record(&record);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 40, column 3: not canonical")]
fn a_returned_result_event_stops_the_writer() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    record.result_events.insert(
        0,
        BodyLine::new(Row::Returned(CardEvent {
            seat: Seat::First,
            card: CardValue::Id(CardId::new(11111140)),
        })),
    );
    let _ = write_record(&record);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 30, column 3: not canonical")]
fn a_dealt_event_outside_the_opening_stops_the_writer() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    let turn = record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Turn(_)))
        .expect("a turn row");
    turn.children.push(BodyLine::new(Row::Dealt(DealtRow {
        seat: Seat::First,
        cards: DealtCards::Visible {
            position: Position::Index(0),
            card: CardValue::Id(CardId::new(11111140)),
        },
    })));
    let _ = write_record(&record);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 29, column 3: not canonical")]
fn a_returned_event_outside_the_mulligan_stops_the_writer() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    let turn = record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Turn(_)))
        .expect("a turn row");
    turn.children.insert(
        0,
        BodyLine::new(Row::Returned(CardEvent {
            seat: Seat::First,
            card: CardValue::Id(CardId::new(11111140)),
        })),
    );
    let _ = write_record(&record);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 37, column 3: not canonical")]
fn a_dealt_value_outside_the_opening_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let play = record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    play.children
        .push(BodyLine::new(Row::Value(cardsim_kamo::ValueRow::Dealt {
            seat: Seat::First,
            position: 0,
            card: CardId::new(11111140),
            state: None,
        })));
    let _ = write_record(&record);
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 27, column 16: record kind")]
fn a_count_mulligan_in_a_reproducible_record_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let mulligan = record
        .body
        .iter_mut()
        .find_map(|line| match &mut line.row {
            Row::Mulligan(mulligan) => Some(mulligan),
            _ => None,
        })
        .expect("a mulligan row");
    mulligan.cards = MulliganCards::Count(2);
    let _ = write_record(&record);
}

#[test]
fn a_mark_in_a_deck_file_is_rejected() {
    let (text, _) = common::replace(
        common::DECK,
        "card 11111110 [星読みの見習い] count:3",
        "^ card 11111110 [星読みの見習い] count:3",
    );
    let line = common::line_of(&text, "^ card");
    let error = parse_deck(&text).expect_err("the deck is rejected");
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}

#[test]
fn a_mark_on_a_guess_deck_row_is_rejected() {
    let (text, _) = common::replace(
        common::GUESS,
        "deck second source:assumed",
        "^ deck second source:assumed",
    );
    let line = common::line_of(&text, "^ deck");
    let error = parse_guess(&text).expect_err("the guess is rejected");
    assert_eq!(error.kind, ErrorKind::Lexical);
    assert_eq!(error.line, line);
}
