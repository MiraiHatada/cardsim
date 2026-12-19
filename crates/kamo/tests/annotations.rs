//! 生成の注釈の照らしと作り直し。

mod common;

use cardsim_core::{CardId, Seat};
use cardsim_kamo::{
    AnnotationPlace, AttackRow, AttackTarget, BodyLine, CardValue, EventKind, EventRow, Generated,
    Position, Record, Row, TurnRow, ValueRow, Via, check_annotations, parse_record,
    refresh_annotations, write_record,
};

fn name(id: CardId) -> Option<&'static str> {
    match id.raw() {
        11111110 => Some("星読みの見習い"),
        11111120 => Some("月影の番人"),
        11111130 => Some("ひなぎくの盾"),
        11111140 => Some("見本の灯"),
        11111150 => Some("見本の灯"),
        11111160 => Some("見本の灯"),
        11112110 => Some("月影の番人"),
        _ => Some("架空のカード"),
    }
}

fn lookup() -> impl Fn(CardId) -> Option<&'static str> {
    name
}

/// 記録の終わりに、先攻・後攻の順で自分のターン `numbers` の `turn` の行を足す。
fn push_turns(record: &mut Record, numbers: core::ops::RangeInclusive<u32>) {
    for number in numbers {
        for seat in [Seat::First, Seat::Second] {
            record
                .body
                .push(BodyLine::new(Row::Turn(TurnRow { number, seat })));
        }
    }
}

fn turn_line(record: &Record, seat: Seat, number: u32) -> &BodyLine {
    record
        .body
        .iter()
        .find(|line| matches!(&line.row, Row::Turn(turn) if turn.seat == seat && turn.number == number))
        .expect("the turn")
}

// 入力の注釈が生成した注釈と異なっても、警告を出すだけで読み込みは続ける [kamo:annotations]。
#[test]
fn a_wrong_name_is_a_notice_not_an_error() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let index = record
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    record.body[index].annotations.generated[0].text = "違う名前".to_string();
    let notices = check_annotations(&record, &lookup());
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].place, AnnotationPlace::Row(index));
    assert_eq!(notices[0].word, 2);
    assert_eq!(notices[0].expected.as_deref(), Some("星読みの見習い"));
    assert_eq!(notices[0].actual.as_deref(), Some("違う名前"));
    assert!(parse_record(common::REPRODUCIBLE).is_ok());
}

#[test]
fn the_example_matches_the_catalogue() {
    let record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    assert!(check_annotations(&record, &lookup()).is_empty());
    let replay = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    assert!(check_annotations(&replay, &lookup()).is_empty());
}

#[test]
fn refresh_keeps_the_free_annotations_and_fixes_the_generated_ones() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body[0]
        .annotations
        .before
        .push("前の自由な注釈".to_string());
    record.body[0].annotations.trailing = Some("行の終わりの自由な注釈".to_string());
    let index = record
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    record.body[index].annotations.generated[0].text = "古い名前".to_string();
    refresh_annotations(&mut record, &lookup());
    assert_eq!(
        record.body[0].annotations.before,
        vec!["前の自由な注釈".to_string()]
    );
    assert_eq!(
        record.body[0].annotations.trailing.as_deref(),
        Some("行の終わりの自由な注釈")
    );
    assert!(check_annotations(&record, &lookup()).is_empty());
}

// `turn` の注釈は席の名前と節目の語から作り、節目の語は解禁される自分のターンにだけ付ける [kamo:annotations]。
#[test]
fn refresh_writes_the_unlock_turns() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    push_turns(&mut record, 2..=7);
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    let read = parse_record(&text).expect("the written record is readable");
    let annotation = |seat: Seat, number: u32| {
        let line = turn_line(&read, seat, number);
        line.annotations.generated[0].text.clone()
    };
    // 進化は先攻5・後攻4、超進化は先攻7・後攻6の自分のターンから [rule:evolve.unlock] [rule:evolve.super-unlock]。
    assert_eq!(annotation(Seat::First, 4), "mokou");
    assert_eq!(annotation(Seat::Second, 3), "apollo");
    assert_eq!(annotation(Seat::Second, 4), "apollo 進化可能");
    assert_eq!(annotation(Seat::First, 5), "mokou 進化可能");
    assert_eq!(annotation(Seat::Second, 5), "apollo");
    assert_eq!(annotation(Seat::Second, 6), "apollo 超進化可能");
    assert_eq!(annotation(Seat::First, 7), "mokou 超進化可能");
    assert!(check_annotations(&read, &lookup()).is_empty());
}

#[test]
fn a_turn_annotation_omits_an_empty_player_name() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    for entry in &mut record.seats {
        entry.value.player = String::new();
    }
    push_turns(&mut record, 2..=7);
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    let read = parse_record(&text).expect("the written record is readable");
    let annotation = |seat: Seat, number: u32| {
        let line = turn_line(&read, seat, number);
        line.annotations.generated.clone()
    };
    assert_eq!(
        annotation(Seat::Second, 4),
        vec![Generated {
            word: 2,
            text: "進化可能".to_string(),
        }]
    );
    assert_eq!(
        annotation(Seat::Second, 6),
        vec![Generated {
            word: 2,
            text: "超進化可能".to_string(),
        }]
    );
    assert!(
        annotation(Seat::First, 3).is_empty(),
        "neither the name nor the milestone word: no annotation"
    );
    assert!(text.contains("turn 4 second [進化可能]"));
    assert!(!text.contains("[ 進化可能]"), "no separator without a name");
    assert!(!text.contains("[]"), "no empty annotation");
    assert!(check_annotations(&read, &lookup()).is_empty());
    // 名前も節目の語も無いターンに空の `[]` を置くと、照らしが食い違いとして知らせる。
    let mut empty = read.clone();
    let line = empty
        .body
        .iter_mut()
        .find(|line| {
            matches!(&line.row, Row::Turn(turn) if turn.seat == Seat::First && turn.number == 3)
        })
        .expect("the turn");
    line.annotations.generated.push(Generated {
        word: 2,
        text: String::new(),
    });
    let notices = check_annotations(&empty, &lookup());
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].expected, None);
    assert_eq!(notices[0].actual.as_deref(), Some(""));
    assert!(check_annotations(&read, &lookup()).is_empty());
}

// 攻撃の行では攻撃側と対象のフォロワーのIDそれぞれの直後に名前を付ける [kamo:annotations]。
#[test]
fn an_attack_names_both_cards() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body.push(BodyLine::new(Row::Attack(AttackRow {
        unit: Position::Index(1),
        card: CardValue::Id(CardId::new(11111110)),
        target: AttackTarget::Follower {
            position: Position::Index(2),
            card: CardValue::Id(CardId::new(11112110)),
        },
    })));
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    assert!(text.contains(
        "attack unit:2 id:11111110 [星読みの見習い] target:3 target-id:11112110 [月影の番人]"
    ));
    let read = parse_record(&text).expect("the written record is readable");
    assert!(check_annotations(&read, &lookup()).is_empty());
}

#[test]
fn an_attack_on_a_leader_names_the_attacker_after_its_id() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body.push(BodyLine::new(Row::Attack(AttackRow {
        unit: Position::Index(2),
        card: CardValue::Id(CardId::new(11112110)),
        target: AttackTarget::Leader,
    })));
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    assert!(text.contains("attack unit:3 id:11112110 [月影の番人] target:leader"));
    let read = parse_record(&text).expect("the written record is readable");
    assert!(check_annotations(&read, &lookup()).is_empty());
}

#[test]
fn a_deck_card_names_the_card_after_its_id() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    for section in &mut record.decks {
        for card in &mut section.deck.cards {
            card.annotations.generated.clear();
        }
    }
    refresh_annotations(&mut record, &lookup());
    assert_eq!(
        record.decks[0].deck.cards[0].annotations.generated[0].word,
        1
    );
    let text = write_record(&record);
    assert!(text.contains("card 11111110 [星読みの見習い] count:3"));
    let read = parse_record(&text).expect("the written record is readable");
    assert!(check_annotations(&read, &lookup()).is_empty());
}

#[test]
fn an_event_with_a_via_names_the_card_after_its_id() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    let end = record
        .body
        .iter_mut()
        .rev()
        .find(|line| matches!(line.row, Row::End(_)))
        .expect("an end row");
    end.children.push(BodyLine::new(Row::Destroyed(EventRow {
        kind: EventKind::Destroyed,
        seat: Seat::Second,
        card: CardValue::Id(CardId::new(11111120)),
        via: Via::Log,
    })));
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    assert!(text.contains("  destroyed second id:11111120 [月影の番人] via:log"));
    let read = parse_record(&text).expect("the written record is readable");
    assert!(check_annotations(&read, &lookup()).is_empty());
}

#[test]
fn a_value_with_a_state_keeps_the_card_name_on_the_id() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let line = record
        .body
        .iter_mut()
        .flat_map(|line| line.children.iter_mut())
        .find(|line| matches!(line.row, Row::Value(ValueRow::Deck { .. })))
        .expect("a random deck value");
    line.annotations.generated.clear();
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    assert!(
        text.contains("random deck first id:11111110 [星読みの見習い] state:{boost:1}"),
        "the name goes on the id, before the state: {text}"
    );
}

#[test]
fn a_card_annotation_on_another_word_is_a_notice_not_an_error() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body.push(BodyLine::new(Row::Attack(AttackRow {
        unit: Position::Index(1),
        card: CardValue::Id(CardId::new(11111110)),
        target: AttackTarget::Leader,
    })));
    let index = record.body.len() - 1;
    record.body[index].annotations.generated.push(Generated {
        word: 3,
        text: "星読みの見習い".to_string(),
    });
    let notices = check_annotations(&record, &lookup());
    assert!(notices.iter().any(|notice| {
        notice.place == AnnotationPlace::Row(index) && notice.word == 3 && notice.expected.is_none()
    }));
    let text = write_record(&record);
    let read = parse_record(&text).expect("the misdirected annotation is readable");
    assert!(
        check_annotations(&read, &lookup())
            .iter()
            .any(|notice| notice.place == AnnotationPlace::Row(index) && notice.word == 3)
    );
}

#[test]
fn a_name_with_the_annotation_escapes_round_trips() {
    let special = |_: CardId| Some("名]前\\後");
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    refresh_annotations(&mut record, &special);
    let text = write_record(&record);
    assert!(text.contains("名\\]前\\\\後"));
    let read = parse_record(&text).expect("the written record is readable");
    assert!(check_annotations(&read, &special).is_empty());
}

#[test]
fn an_annotation_on_an_unreadable_card_is_an_extra() {
    let mut record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    let line = record
        .body
        .iter_mut()
        .flat_map(|line| line.children.iter_mut())
        .find(|line| {
            matches!(
                &line.row,
                Row::Dealt(dealt)
                    if matches!(
                        dealt.cards,
                        cardsim_kamo::DealtCards::Visible {
                            card: CardValue::Unknown,
                            ..
                        }
                    )
            )
        })
        .expect("a dealt card that could not be read");
    line.annotations.generated.push(cardsim_kamo::Generated {
        word: 3,
        text: "月影の番人".to_string(),
    });
    let notices = check_annotations(&record, &lookup());
    assert!(notices.iter().any(|notice| notice.expected.is_none()));
    refresh_annotations(&mut record, &lookup());
    assert!(check_annotations(&record, &lookup()).is_empty());
}

#[test]
#[should_panic(expected = "the writer's output is not readable: line 33, column 3: lexical")]
fn a_seat_mark_on_a_value_row_stops_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let turn = record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, cardsim_kamo::Row::Turn(_)))
        .expect("a turn row");
    turn.children[0].mark = Some(Seat::Second);
    let _ = write_record(&record);
}

#[test]
#[should_panic(expected = "two annotations on one word")]
fn two_annotations_on_one_word_stop_the_writer() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    record.body[0].annotations.generated.push(Generated {
        word: 0,
        text: "一つ目".to_string(),
    });
    record.body[0].annotations.generated.push(Generated {
        word: 0,
        text: "二つ目".to_string(),
    });
    let _ = write_record(&record);
}

#[test]
fn a_marked_line_names_its_card_after_the_mark() {
    let mut record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    let index = record
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Play(_)))
        .expect("a play row");
    record.body[index].mark = Some(Seat::Second);
    refresh_annotations(&mut record, &lookup());
    let text = write_record(&record);
    assert!(text.contains("v play hand:4 id:11111110 [星読みの見習い]"));
    let read = parse_record(&text).expect("the written record is readable");
    assert_eq!(read.body[index].mark, Some(Seat::Second));
}
