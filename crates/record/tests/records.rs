//! `.kamo` の記録の書き込み・読み込み・再生。

use cardsim_core::effect::Event;
use cardsim_core::{CardDb, CardDef, CardId, CardKind, Class, Game, TurnSide, Watch, Zone};
use cardsim_kamo::{
    AttackTarget, BodyLine, CardValue, ChoosePick, ChooseRow, Hash, Record, RecordKind,
    ResultValue, Row, SeatClass, TurnRow, ValueRow, parse_record, write_record,
};
use cardsim_loadout::Environment;
use cardsim_record::{
    Format, Recorder, ReplayError, SeatInput, action_count, move_count, move_number, replay,
};

fn db() -> CardDb {
    let mut db = CardDb::new();
    for (id, cost, atk, life) in [(1u32, 1u8, 1i32, 1i32), (2, 2, 2, 2), (3, 3, 3, 3)] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("test card {id}"),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost,
            atk,
            life,
            ..Default::default()
        });
    }
    db
}

fn recorder(game: &Game, decks: [Vec<CardId>; 2]) -> Recorder {
    let [first, second] = decks;
    Recorder::new(
        game,
        [
            SeatInput {
                deck: first,
                name: Some("テストデッキ".to_string()),
                class: Class::Sword,
                agent: "random".to_string(),
            },
            SeatInput {
                deck: second,
                name: None,
                class: Class::Sword,
                agent: "random".to_string(),
            },
        ],
        Format::rotation(Environment::new(9, 1)),
    )
    .expect("the new game is sealed")
}

/// 最初の合法手を選び続ける短い対局を、手ごとに記録したもの。
fn recorded_game() -> (CardDb, Record) {
    let db = db();
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 12]];
    let mut game = Game::new(&db, decks.clone(), 42).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    for _ in 0..40 {
        if game.is_over() {
            break;
        }
        let action = game.legal_actions(&db)[0];
        let before = game.clone();
        game.step(&db, action).expect("legal action");
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    let record = recorder.finish(&game);
    (db, record)
}

/// 指し手の行の添え字。
fn move_rows(record: &Record) -> Vec<usize> {
    record
        .body
        .iter()
        .enumerate()
        .filter(|(_, line)| line.row.is_move())
        .map(|(index, _)| index)
        .collect()
}

/// 指し手の行 `row` の下の値が属する指し手の番号（0から）。`turn` の下の値は、その前の指し手のもの。
fn step_of(record: &Record, row: usize) -> usize {
    let before = record.body[..row]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    if record.body[row].row.is_move() {
        before
    } else {
        before - 1
    }
}

#[test]
fn a_turn_row_carries_the_seat_s_own_turn_count() {
    let (_, record) = recorded_game();
    let turns: Vec<(cardsim_core::Seat, u32)> = record
        .body
        .iter()
        .filter_map(|line| match &line.row {
            Row::Turn(turn) => Some((turn.seat, turn.number)),
            _ => None,
        })
        .collect();
    assert!(turns.len() >= 4, "{turns:?}");
    // 先攻1・後攻1・先攻2・後攻2…と、席ごとに自分の何ターン目かを数える [rule:ougi.own-turns]。
    for (index, &(seat, number)) in turns.iter().enumerate() {
        let expected_seat = if index % 2 == 0 {
            cardsim_core::Seat::First
        } else {
            cardsim_core::Seat::Second
        };
        assert_eq!(seat, expected_seat, "{turns:?}");
        assert_eq!(number as usize, index / 2 + 1, "{turns:?}");
    }
}

#[test]
fn a_move_s_values_include_the_following_turn_row() {
    let (_, record) = recorded_game();
    let (row, turn) = record
        .body
        .iter()
        .enumerate()
        .find_map(|(row, line)| {
            let turn = record.body.get(row + 1)?;
            (line.row.is_move() && matches!(turn.row, Row::Turn(_)) && !turn.children.is_empty())
                .then_some((row, turn))
        })
        .expect("a move whose turn row has values");
    let (values, next) = cardsim_record::move_values(&record.body, row);
    let expected: Vec<_> = record.body[row]
        .children
        .iter()
        .chain(&turn.children)
        .map(|child| match &child.row {
            Row::Value(value) => value.random_value(),
            _ => panic!("a move and a turn row have only value children"),
        })
        .collect();
    assert_eq!(values, expected);
    assert_eq!(next, row + 2, "the turn row is read with the move");
}

#[test]
fn a_writer_output_parses_and_writes_back_to_the_same_text() {
    let (_, record) = recorded_game();
    let text = write_record(&record);
    let read = parse_record(&text).expect("the writer's output parses");
    assert_eq!(read, record);
    assert_eq!(write_record(&read), text, "a second write is the same text");
    // 見出しは対局に使った環境と、席のデッキを持つ。
    assert_eq!(read.kind, RecordKind::Full);
    assert_eq!(read.format.value.environment, Environment::new(9, 1));
    assert!(read.result.value.hash.is_some());
    assert!(
        read.decks[0]
            .deck
            .cards
            .iter()
            .all(|card| card.value.count == 12)
    );
    assert_eq!(read.seats[0].value.class, SeatClass::Class(Class::Sword));
    assert_eq!(read.decks[0].deck.name(), Some("テストデッキ"));
}

#[test]
fn the_card_ids_cover_the_decks_the_moves_and_the_values() {
    let (_, record) = recorded_game();
    let ids = cardsim_record::card_ids(&record);
    assert!(ids.contains(&1), "the first deck");
    assert!(ids.contains(&2), "the second deck");
    // 値の行のカードIDをデッキにも手の行にも無いIDに変え、値の行から数えることを確かめる。
    assert!(!ids.contains(&999_999), "the id is not in the record yet");
    let mut tampered = record.clone();
    let value_card = tampered
        .body
        .iter_mut()
        .flat_map(|line| &mut line.children)
        .find_map(|line| match &mut line.row {
            Row::Value(ValueRow::Dealt { card, .. } | ValueRow::Drew { card, .. }) => Some(card),
            _ => None,
        })
        .expect("an opening card");
    *value_card = CardId::new(999_999);
    let ids = cardsim_record::card_ids(&tampered);
    assert_eq!(
        ids.iter().filter(|&&id| id == 999_999).count(),
        1,
        "the card in the value row is counted once"
    );
}

#[test]
fn a_replay_reproduces_the_record() {
    let (db, record) = recorded_game();
    let replayed = replay(&db, &record).expect("replay");
    assert!(replayed.initial_hash_matches);
    assert_eq!(replayed.first_card_mismatch, None);
    assert_eq!(replayed.first_hash_mismatch, None);
    assert_eq!(replayed.stop(), None);
    assert!(replayed.is_complete());
    assert!(replayed.result_matches);
    assert!(replayed.agrees());
    assert_eq!(
        replayed.games.len(),
        cardsim_record::action_count(&record) + 1
    );
}

/// `opening`・`end`・`result` から `hash` を消した記録。
fn without_hashes(record: &Record) -> Record {
    let mut record = record.clone();
    for line in &mut record.body {
        match &mut line.row {
            Row::Opening(opening) => opening.hash = None,
            Row::End(end) => end.hash = None,
            _ => {}
        }
    }
    record.result.value.hash = None;
    record
}

#[test]
fn a_record_without_hashes_round_trips_and_replays_without_disagreement() {
    let (db, record) = recorded_game();
    let record = without_hashes(&record);
    let text = write_record(&record);
    assert!(
        !text.contains("hash:"),
        "the writer omits the missing hashes"
    );
    let read = parse_record(&text).expect("a record without hashes parses");
    assert_eq!(read, record);
    assert_eq!(
        write_record(&read),
        text,
        "the writer writes it back as it is"
    );

    let replayed = replay(&db, &read).expect("replay");
    assert!(
        replayed.initial_hash_matches,
        "a missing hash is not compared"
    );
    assert_eq!(replayed.first_hash_mismatch, None);
    assert_eq!(replayed.stop(), None);
    assert!(replayed.result_matches);
    assert!(replayed.agrees());
}

#[test]
fn a_record_finished_while_choosing_keeps_the_pending_card() {
    use cardsim_core::{
        Ability, Action, ChoiceFilter, Effect, Phase, RandomValue, Seat, Trigger, Values,
    };
    let mut db = db();
    // 手札のカードを1枚選んで山札に戻すスペル。
    db.insert(CardDef {
        id: CardId::new(4),
        name: "return a hand card".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![
            Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                .choose(ChoiceFilter::AllyHandCard, 1),
        ],
        ..Default::default()
    });
    let mut first_deck = vec![CardId::new(1); 7];
    first_deck.push(CardId::new(4));
    let decks = [first_deck, vec![CardId::new(2); 8]];
    // 初手にスペルを引く。
    let mut opening = vec![RandomValue::DeckCard {
        seat: Seat::First,
        card: CardId::new(4),
        state: None,
    }];
    opening.extend((0..3).map(|_| RandomValue::DeckCard {
        seat: Seat::First,
        card: CardId::new(1),
        state: None,
    }));
    opening.extend((0..4).map(|_| RandomValue::DeckCard {
        seat: Seat::Second,
        card: CardId::new(2),
        state: None,
    }));
    let (_, game) = Game::new_with(&db, decks.clone(), Values::new(opening));
    let mut game = game.expect("the opening values are valid");
    let mut recorder = recorder(&game, decks);
    let step =
        |game: &mut Game, recorder: &mut Recorder, action: Action, values: Vec<RandomValue>| {
            let before = game.clone();
            let (answers, result) = game.step_with_values(&db, action, values);
            result.unwrap_or_else(|error| panic!("{action:?}: {error:?} {:?}", answers.failure()));
            recorder
                .record(&before, action, game)
                .expect("the action is recorded");
        };
    for _ in 0..2 {
        let draw = if game.phase == Phase::Mulligan(Seat::Second) {
            vec![RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(1),
                state: None,
            }]
        } else {
            Vec::new()
        };
        step(&mut game, &mut recorder, Action::Mulligan { swap: 0 }, draw);
    }
    let spell = game
        .player(Seat::First)
        .hand
        .iter()
        .position(|card| card.card() == CardId::new(4))
        .expect("the spell is in the hand");
    step(
        &mut game,
        &mut recorder,
        Action::Play { hand: spell },
        Vec::new(),
    );
    assert_eq!(game.phase, Phase::Choosing(Seat::First));
    assert!(game.pending.is_some(), "the played spell is being chosen");

    let record = recorder.finish(&game);
    assert!(record.result.value.hash.is_some());
    let text = write_record(&record);
    let read = parse_record(&text).expect("the record parses");
    assert_eq!(read, record);
    let replayed = replay(&db, &read).expect("replay");
    assert_eq!(replayed.stop(), None);
    assert!(replayed.agrees(), "the pending card is part of the board");
    assert_eq!(replayed.games.len(), 4);
}

#[test]
fn a_changed_end_hash_points_at_that_step_and_the_replay_goes_on() {
    let (db, record) = recorded_game();
    let rows = move_rows(&record);
    let end = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::End(_)))
        .expect("the game has a turn end");
    let mut tampered = record.clone();
    let Row::End(end_row) = &mut tampered.body[end].row else {
        unreachable!("the row is an end");
    };
    end_row.hash = Some(Hash::new(0));
    let replayed = replay(&db, &tampered).expect("replay");
    let step = rows
        .iter()
        .position(|&index| index == end)
        .expect("the step");
    assert_eq!(replayed.first_hash_mismatch, Some(step));
    assert_eq!(replayed.stop(), None);
    assert_eq!(replayed.games.len(), rows.len() + 1);
    // ハッシュは対局を進めないので、結果は一致したまま。
    assert!(replayed.result_matches);
    assert!(!replayed.agrees());
}

#[test]
fn a_changed_card_id_points_at_that_step() {
    let (db, record) = recorded_game();
    let rows = move_rows(&record);
    let play = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let mut tampered = record.clone();
    let Row::Play(play_row) = &mut tampered.body[play].row else {
        unreachable!("the row is a play");
    };
    play_row.card = cardsim_kamo::CardValue::Id(CardId::new(3));
    let replayed = replay(&db, &tampered).expect("replay");
    let step = rows
        .iter()
        .position(|&index| index == play)
        .expect("the step");
    assert_eq!(replayed.first_card_mismatch, Some(step));
    assert_eq!(
        replayed.stop(),
        None,
        "the changed id does not change the move"
    );
    assert!(!replayed.agrees());
}

/// 攻撃の相手の `target-id` が盤面と違えば、その指し手で最初の食い違いになる。
#[test]
fn a_changed_target_id_points_at_that_step() {
    use cardsim_core::{Action, Target};
    let mut db = CardDb::new();
    for id in [1u32, 2] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("test card {id}"),
            class: Class::Neutral,
            kind: CardKind::Follower,
            cost: 0,
            atk: 1,
            life: 1,
            ..Default::default()
        });
    }
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 12]];
    let mut game = Game::new(&db, decks.clone(), 42).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    let actions = [
        Action::Mulligan { swap: 0 },
        Action::Mulligan { swap: 0 },
        Action::Play { hand: 0 },
        Action::EndTurn,
        Action::Play { hand: 0 },
        Action::EndTurn,
        Action::Attack {
            attacker: 0,
            target: Target::Follower(0),
        },
    ];
    for action in actions {
        let before = game.clone();
        game.step(&db, action)
            .unwrap_or_else(|error| panic!("{action:?}: {error:?}"));
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    let record = recorder.finish(&game);
    let rows = move_rows(&record);
    let attack = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Attack(_)))
        .expect("the game has an attack");
    let mut tampered = record.clone();
    let Row::Attack(attack_row) = &mut tampered.body[attack].row else {
        unreachable!("the row is an attack");
    };
    let AttackTarget::Follower { card, .. } = &mut attack_row.target else {
        unreachable!("the attack targets a follower");
    };
    *card = CardValue::Id(CardId::new(3));
    let replayed = replay(&db, &tampered).expect("replay");
    let step = rows
        .iter()
        .position(|&index| index == attack)
        .expect("the step");
    assert_eq!(replayed.first_card_mismatch, Some(step));
    assert_eq!(
        replayed.stop(),
        None,
        "the changed target id does not change the move"
    );
    assert!(!replayed.agrees());
}

#[test]
fn an_illegal_action_stops_the_replay_there() {
    let (db, record) = recorded_game();
    let rows = move_rows(&record);
    let attack = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let mut tampered = record.clone();
    let Row::Play(play_row) = &mut tampered.body[attack].row else {
        unreachable!("the row is a play");
    };
    play_row.hand = cardsim_kamo::Position::Index(9);
    let replayed = replay(&db, &tampered).expect("replay");
    let step = rows
        .iter()
        .position(|&index| index == attack)
        .expect("the step");
    assert_eq!(replayed.stop(), Some((step, cardsim_record::Stop::Illegal)));
    assert_eq!(replayed.games.len(), step + 1);
    assert!(!replayed.result_matches);
    assert!(!replayed.agrees());
}

/// 値の行を1つ持つ、opening でない行の添え字と指し手の番号。
fn a_value(record: &Record) -> (usize, usize) {
    for (index, line) in record.body.iter().enumerate() {
        if matches!(line.row, Row::Opening(_)) {
            continue;
        }
        if !line.children.is_empty() {
            return (index, step_of(record, index));
        }
    }
    panic!("the record has no value rows");
}

/// 引いた値の行を1つ持つ、opening でない行と、その子の番号。
fn a_drawn_value(record: &Record) -> (usize, usize) {
    for (index, line) in record.body.iter().enumerate() {
        if matches!(line.row, Row::Opening(_)) {
            continue;
        }
        for (child, line) in line.children.iter().enumerate() {
            if matches!(line.row, Row::Value(ValueRow::Drew { .. })) {
                return (index, child);
            }
        }
    }
    panic!("the record has no drawn value rows");
}

#[test]
fn a_changed_value_stops_the_replay_there() {
    let (db, record) = recorded_game();
    let (row, step) = a_value(&record);
    let mut tampered = record.clone();
    let child = tampered.body[row]
        .children
        .first_mut()
        .expect("a value row");
    let Row::Value(value) = &mut child.row else {
        unreachable!("a value row");
    };
    *value = match *value {
        ValueRow::Drew { seat, card, .. } => ValueRow::Drew {
            seat,
            card: CardId::new(card.raw() + 7),
            state: None,
        },
        _ => ValueRow::Card(CardId::new(999)),
    };
    let replayed = replay(&db, &tampered).expect("replay");
    assert_eq!(
        replayed.stop(),
        Some((step, cardsim_record::Stop::Value)),
        "{:?}",
        replayed.stop()
    );
    assert_eq!(replayed.games.len(), step + 1);
    assert!(!replayed.agrees());
}

#[test]
fn a_missing_value_stops_the_replay_there() {
    let (db, record) = recorded_game();
    let (row, step) = a_value(&record);
    let mut tampered = record.clone();
    tampered.body[row].children.remove(0);
    let replayed = replay(&db, &tampered).expect("replay");
    assert_eq!(replayed.stop(), Some((step, cardsim_record::Stop::Value)));
}

#[test]
fn an_extra_value_stops_the_replay_there() {
    let (db, record) = recorded_game();
    let (row, step) = a_value(&record);
    let mut tampered = record.clone();
    tampered.body[row]
        .children
        .push(BodyLine::new(Row::Value(ValueRow::Leader(
            cardsim_core::Seat::First,
        ))));
    let replayed = replay(&db, &tampered).expect("replay");
    assert_eq!(replayed.stop(), Some((step, cardsim_record::Stop::Value)));
}

#[test]
fn a_value_word_that_does_not_match_the_draw_mark_stops_the_replay_there() {
    let (db, record) = recorded_game();
    let (row, child) = a_drawn_value(&record);
    let step = step_of(&record, row);
    let mut tampered = record.clone();
    let Row::Value(ValueRow::Drew { seat, card, state }) =
        &mut tampered.body[row].children[child].row
    else {
        unreachable!("a drawn value");
    };
    tampered.body[row].children[child] = BodyLine::new(Row::Value(ValueRow::Deck {
        seat: *seat,
        card: *card,
        state: state.clone(),
    }));
    let replayed = replay(&db, &tampered).expect("replay");
    assert_eq!(replayed.stop(), Some((step, cardsim_record::Stop::Value)));
}

#[test]
fn a_wrong_seat_mark_is_reported_and_a_right_one_is_not() {
    let (db, record) = recorded_game();
    let rows = move_rows(&record);
    let play = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let step = rows
        .iter()
        .position(|&index| index == play)
        .expect("the play's step");
    let replayed = replay(&db, &record).expect("replay");
    let deciding = replayed.games[step]
        .deciding_seat()
        .expect("the play is in play");

    // 判断した席と違う印を付ける。
    let mut wrong = record.clone();
    wrong.body[play].mark = Some(deciding.other());
    let replayed = replay(&db, &wrong).expect("replay");
    assert_eq!(replayed.first_mark_mismatch, Some(step));
    assert_eq!(
        replayed.first_mismatch(),
        None,
        "the mark does not move the board"
    );
    assert!(!replayed.agrees());

    // 判断した席の印なら食い違いにしない。
    let mut right = record.clone();
    right.body[play].mark = Some(deciding);
    let replayed = replay(&db, &right).expect("replay");
    assert_eq!(replayed.first_mark_mismatch, None);
    assert!(replayed.agrees());
}

#[test]
fn the_result_of_the_record_is_compared() {
    let (db, record) = recorded_game();
    let mut tampered = record.clone();
    tampered.result.value.value = match record.result.value.value {
        ResultValue::FirstWins => ResultValue::SecondWins,
        _ => ResultValue::FirstWins,
    };
    assert!(!replay(&db, &tampered).expect("replay").result_matches);

    let mut tampered = record.clone();
    tampered.result.value.hash = Some(Hash::new(0));
    assert!(!replay(&db, &tampered).expect("replay").result_matches);
}

#[test]
fn a_branched_record_carries_the_hash_of_its_parent() {
    let (db, record) = recorded_game();
    let parent = cardsim_kamo::record_hash(&record);
    let decks = [cardsim_core::Seat::First, cardsim_core::Seat::Second].map(|seat| {
        record
            .deck_list(seat)
            .expect("a full record has a concrete seat class")
            .expand()
    });
    let game = Game::new(&db, decks.clone(), 5).expect("the record's decks start a game");
    let mut recorder = recorder(&game, decks);
    recorder.set_origin(parent, 5);
    let branched = recorder.finish(&game);
    let text = write_record(&branched);
    let read = parse_record(&text).expect("a branched record parses");
    let origin = read.from.as_ref().expect("the from row").value;
    assert_eq!(origin.record, parent);
    assert_eq!(origin.step, 5);
    assert_eq!(write_record(&read), text, "the writer round-trips");
}

const OBSERVED: &str = r#"kamo 1 record observed
format rotation environment:9.1
seat first player:"" agent:human class:sword
seat second player:"" agent:human class:dragon
viewpoint none
hand first:visible second:visible
deck first source:observed
card 1 count:12
end-deck
deck second source:observed
card 2 count:12
end-deck

opening
  dealt first pos:1 id:1
  dealt second pos:1 id:2
result unfinished
"#;

#[test]
fn an_observed_record_cannot_be_replayed() {
    let db = db();
    let seen = parse_record(OBSERVED).expect("an observed record parses");
    assert_eq!(seen.kind, RecordKind::Observed);
    match replay(&db, &seen).map(|replayed| replayed.agrees()) {
        Err(ReplayError::ObservedOnly) => {}
        other => panic!("expected an observed-only error, got {other:?}"),
    }
}

/// 欄を手で組んだ再現できる記録の席に具体的なクラスが無ければ、組んだデッキが作れないので再生しない。
#[test]
fn a_full_record_without_a_seat_class_cannot_be_replayed() {
    let (db, mut record) = recorded_game();
    record.seats[1].value.class = SeatClass::Hidden;
    match replay(&db, &record).map(|replayed| replayed.agrees()) {
        Err(ReplayError::SeatClass(cardsim_core::Seat::Second)) => {}
        other => panic!("expected a seat class error, got {other:?}"),
    }
}

#[test]
fn a_spellboosted_card_that_goes_to_the_deck_is_written_with_its_state() {
    use cardsim_core::{
        Ability, Action, ChoiceFilter, Effect, Pick, RandomValue, Seat, Trigger, Values,
    };
    let mut db = db();
    // 手札のカードを1枚山札に戻すスペルと、1枚引くスペル。どちらもコスト0。
    db.insert(CardDef {
        id: CardId::new(6),
        name: "return a hand card".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![
            Ability::new(Trigger::Spell, Effect::HandToDeck(0))
                .choose(ChoiceFilter::AllyHandCard, 1),
        ],
        ..Default::default()
    });
    db.insert(CardDef {
        id: CardId::new(7),
        name: "draw a card".to_string(),
        class: Class::Neutral,
        kind: CardKind::Spell,
        cost: 0,
        abilities: vec![Ability::new(Trigger::Spell, Effect::Draw(1.into()))],
        ..Default::default()
    });
    let mut first_deck = vec![CardId::new(1); 28];
    first_deck.push(CardId::new(6));
    first_deck.push(CardId::new(7));
    let decks = [first_deck, vec![CardId::new(2); 30]];
    // 初手に2枚のスペルを引く。
    let mut opening = vec![
        RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(6),
            state: None,
        },
        RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(7),
            state: None,
        },
        RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        },
        RandomValue::DeckCard {
            seat: Seat::First,
            card: CardId::new(1),
            state: None,
        },
    ];
    opening.extend((0..4).map(|_| RandomValue::DeckCard {
        seat: Seat::Second,
        card: CardId::new(2),
        state: None,
    }));
    let (_, game) = Game::new_with(&db, decks.clone(), Values::new(opening));
    let mut game = game.expect("the opening values are valid");
    let mut recorder = recorder(&game, decks);
    let step =
        |game: &mut Game, recorder: &mut Recorder, action: Action, values: Vec<RandomValue>| {
            let before = game.clone();
            let (answers, result) = game.step_with_values(&db, action, values);
            result.unwrap_or_else(|error| panic!("{action:?}: {error:?} {:?}", answers.failure()));
            recorder
                .record(&before, action, game)
                .expect("the action is recorded");
        };
    for _ in 0..2 {
        // 2人目のマリガンの後に先攻のターンが始まり、1枚引く。
        let draw = if game.phase == cardsim_core::Phase::Mulligan(Seat::Second) {
            vec![RandomValue::DeckCard {
                seat: Seat::First,
                card: CardId::new(1),
                state: None,
            }]
        } else {
            Vec::new()
        };
        step(&mut game, &mut recorder, Action::Mulligan { swap: 0 }, draw);
    }
    assert!(matches!(game.phase, cardsim_core::Phase::Main(Seat::First)));
    let in_hand = |game: &Game, card: CardId| {
        game.player(Seat::First)
            .hand
            .iter()
            .position(|hand| hand.card() == card)
            .expect("the card is in the hand")
    };
    // 山札に戻すスペルをプレイし、手札のカードを1枚選ぶ。
    // プレイしたスペルが手札をスペルブーストするので、戻るカードは1回ブーストされている。
    let play = in_hand(&game, CardId::new(6));
    step(
        &mut game,
        &mut recorder,
        Action::Play { hand: play },
        Vec::new(),
    );
    let chosen = in_hand(&game, CardId::new(1));
    step(
        &mut game,
        &mut recorder,
        Action::Choose(Pick::Hand(chosen)),
        Vec::new(),
    );
    let returned = game
        .player(Seat::First)
        .deck
        .iter()
        .find(|card| card.state().spellboosts == 1)
        .expect("the returned card is boosted once")
        .clone();
    // そのカードを、状態の値で引く。
    let play = in_hand(&game, CardId::new(7));
    let draw = vec![RandomValue::DeckCard {
        seat: Seat::First,
        card: returned.card(),
        state: Some(Box::new(returned.into_parts().2)),
    }];
    step(&mut game, &mut recorder, Action::Play { hand: play }, draw);
    let record = recorder.finish(&game);

    let text = write_record(&record);
    assert!(
        text.contains("drew first id:1 state:{boost:1}"),
        "the drawn card carries its spellboost: {text}"
    );
    let replayed = replay(&db, &record).expect("replay");
    assert!(
        replayed.agrees(),
        "the record replays: {:?}",
        replayed.stop()
    );
}

#[test]
fn a_recorder_refuses_a_game_without_a_record() {
    let db = db();
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 12]];
    let game = Game::new(&db, decks.clone(), 1).expect("valid decks");
    let mut unsealed = game.clone();
    unsealed.detach_with_seed(0);
    let [first, second] = decks;
    let result = Recorder::new(
        &unsealed,
        [
            SeatInput {
                deck: first,
                name: None,
                class: Class::Sword,
                agent: "random".to_string(),
            },
            SeatInput {
                deck: second,
                name: None,
                class: Class::Sword,
                agent: "random".to_string(),
            },
        ],
        Format::rotation(Environment::new(9, 1)),
    );
    assert!(matches!(
        result,
        Err(cardsim_record::RecorderError::Unsealed)
    ));
}

#[test]
fn recording_a_move_from_an_unsealed_board_is_an_error() {
    use cardsim_core::Action;
    let db = db();
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 12]];
    let mut game = Game::new(&db, decks.clone(), 2).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    let action = Action::Mulligan { swap: 0 };
    let before = game.clone();
    game.step(&db, action).expect("legal");
    let note = cardsim_record::note(&before, action);
    // 行動の後の盤面の封を解いても、記録は panic せずに理由を返す。
    game.detach_with_seed(0);
    assert_eq!(
        recorder.record_with(&note, action, &game),
        Err(cardsim_record::RecorderError::Unsealed)
    );
    assert_eq!(recorder.len(), 0, "a refused move adds no line");
}

/// 値の行の残りの種類をゲームの手から出すためのカード。
fn value_kinds_db() -> CardDb {
    use cardsim_core::effect::{RandomDamagePool, Target};
    use cardsim_core::{Ability, CardFilter, Effect, OptionReveal, Trigger};

    let mut db = db();
    let spells = [
        // 場にフォロワーを2体出す（Unit の候補を作る）。
        (10, Effect::Summon(CardId::new(1), 2.into())),
        // 2枚のうち1枚をランダムに出す（Card）。
        (
            11,
            Effect::SummonOneOf {
                cards: [CardId::new(2), CardId::new(3)],
                enemy: false,
            },
        ),
        // フォロワーかリーダーにランダムに1ダメージ（Leader）。
        (
            12,
            Effect::DamageRandom {
                pool: RandomDamagePool::EnemyFollowersAndLeader,
                amount: 1,
            },
        ),
        // 2つのうち1つをランダムに働かせる（Choice）。
        (
            13,
            Effect::RandomOptions(
                OptionReveal::Owner,
                1,
                vec![
                    Effect::Draw(1.into()),
                    Effect::Damage(Target::EnemyLeader, 1.into()),
                ],
            ),
        ),
        // 信仰値を3つに分ける（Faith）。
        (14, Effect::SplitFaith),
        // 山札から1枚を場に出す（引く以外の DeckCard）。
        (
            15,
            Effect::SummonFromDeck {
                filter: CardFilter::ANY,
                count: 1,
                distinct: false,
            },
        ),
        // 相手のフォロワー2体にランダムに1ダメージ（Unit）。
        (
            16,
            Effect::Damage(Target::RandomEnemyFollowers(2), 1.into()),
        ),
    ];
    for (id, effect) in spells {
        let mut def = CardDef {
            id: CardId::new(id),
            name: format!("test value spell {id}"),
            kind: CardKind::Spell,
            cost: 0,
            abilities: vec![Ability::new(Trigger::Spell, effect)],
            ..Default::default()
        };
        if id == 14 {
            // 信仰は、このカードが指す信仰をリーダーエリアに置いてから分ける。
            def.faith_link = Some(CardId::new(20));
        }
        db.insert(def);
    }
    db
}

/// 手札とPPをその場で与えて、スペルを1枚プレイして記録する。
fn play_spell(db: &CardDb, game: &mut Game, recorder: &mut Recorder, card: u32) {
    use cardsim_core::{Action, InstanceId, ReserveCard};

    let id = InstanceId(game.next_instance_id());
    let seat = game.deciding_seat().expect("the game is not over");
    let player = &mut game.players[seat.index()];
    player.hand = vec![ReserveCard::new(id, CardId::new(card))];
    player.max_pp = 10;
    player.pp = 10;
    let action = Action::Play { hand: 0 };
    let before = game.clone();
    game.step(db, action).expect("the spell is playable");
    recorder
        .record(&before, action, game)
        .expect("the action is recorded");
}

/// 引く以外の `DeckCard`・`Card`・`Unit`・`Leader`・`Choice`・`Faith` が1局から出る記録。
fn value_kinds_record() -> Record {
    use cardsim_core::{Action, Faith, Seat};

    let db = value_kinds_db();
    let decks = [vec![CardId::new(1); 30], vec![CardId::new(2); 30]];
    let mut game = Game::new(&db, decks.clone(), 9).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    for action in [Action::Mulligan { swap: 0 }; 2] {
        let before = game.clone();
        game.step(&db, action).expect("legal");
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    play_spell(&db, &mut game, &mut recorder, 10);
    play_spell(&db, &mut game, &mut recorder, 13);
    play_spell(&db, &mut game, &mut recorder, 11);
    play_spell(&db, &mut game, &mut recorder, 12);
    play_spell(&db, &mut game, &mut recorder, 15);
    game.players[Seat::First.index()]
        .leader_area
        .faiths
        .push(Faith {
            source: CardId::new(20),
            value: 2,
            granted: Vec::new(),
        });
    play_spell(&db, &mut game, &mut recorder, 14);
    // 後攻の手番で、先攻の場のフォロワーから2体をランダムに選ばせる。
    let action = Action::EndTurn;
    let before = game.clone();
    game.step(&db, action).expect("legal");
    recorder
        .record(&before, action, &game)
        .expect("the action is recorded");
    play_spell(&db, &mut game, &mut recorder, 16);
    recorder.finish(&game)
}

#[test]
fn a_record_with_one_based_positions_writes_back_and_replays() {
    let (db, record) = recorded_game();
    let text = write_record(&record);
    assert!(
        text.contains("  dealt first pos:1"),
        "the first dealt position is 1"
    );
    for zero in ["pos:0", "hand:0", "unit:0", "target:0"] {
        assert!(!text.contains(zero), "the record writes no {zero}");
    }
    let read = parse_record(&text).expect("the written record parses");
    assert_eq!(write_record(&read), text, "the record writes back the same");
    let replayed = replay(&db, &read).expect("the record replays");
    assert!(replayed.agrees(), "the replay agrees with the record");
}

#[test]
fn a_value_row_that_the_replay_does_not_use_stops_it() {
    let (db, mut record) = recorded_game();
    // 指し手の続きでない `turn` の下に値を置く（読み手はこの形を拒むので、記録を手で組む）。
    let mut turn = BodyLine::new(Row::Turn(TurnRow {
        number: 99,
        seat: cardsim_core::Seat::First,
    }));
    turn.children
        .push(BodyLine::new(Row::Value(ValueRow::Leader(
            cardsim_core::Seat::Second,
        ))));
    // `opening` の直後に置く。指し手の続きではないので、再生はこの値を使わない。
    record.body.insert(1, turn);
    let replayed = replay(&db, &record).expect("the record replays");
    assert_eq!(replayed.stop(), Some((0, cardsim_record::Stop::Value)));
    assert!(!replayed.agrees(), "the unused value row is a mismatch");
}

#[test]
fn the_value_rows_of_a_played_game_cover_the_remaining_random_kinds() {
    // 初手（`dealt`）・ドロー（`drew`）・手札（`random hand`）・山札切れ（`deck-out`）は、ほかのテストがゲームの手から出す。
    // ここでは残りの6つを1局から出し、書き読みでも保つことを確かめる。
    let record = value_kinds_record();
    let values: Vec<&ValueRow> = record
        .body
        .iter()
        .flat_map(|line| &line.children)
        .filter_map(|line| match &line.row {
            Row::Value(value) => Some(value),
            _ => None,
        })
        .collect();
    let checks = [
        (
            "random deck",
            values
                .iter()
                .any(|value| matches!(value, ValueRow::Deck { .. })),
        ),
        (
            "random card",
            values
                .iter()
                .any(|value| matches!(value, ValueRow::Card(_))),
        ),
        (
            "random unit",
            values
                .iter()
                .any(|value| matches!(value, ValueRow::Unit { .. })),
        ),
        (
            "random leader",
            values
                .iter()
                .any(|value| matches!(value, ValueRow::Leader(_))),
        ),
        (
            "random choice",
            values
                .iter()
                .any(|value| matches!(value, ValueRow::Choice(_))),
        ),
        (
            "random faith",
            values
                .iter()
                .any(|value| matches!(value, ValueRow::Faith(_))),
        ),
    ];
    let missing: Vec<&str> = checks
        .iter()
        .filter(|(_, found)| !found)
        .map(|(name, _)| *name)
        .collect();
    assert!(missing.is_empty(), "missing {missing:?} in {values:?}");
    let text = write_record(&record);
    let read = parse_record(&text).expect("the written record parses");
    assert_eq!(write_record(&read), text, "the kinds write back the same");
}

/// 手札で働くターン終了時の能力を持つカードを足したデータ。
fn db_with_hand_turn_end() -> CardDb {
    use cardsim_core::{Ability, Effect};
    let mut db = db();
    db.insert(CardDef {
        id: CardId::new(4),
        name: "turn end in hand".to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        abilities: vec![Ability::new(
            Watch::on(Event::TurnEnd(TurnSide::Own)).at(Zone::HAND),
            Effect::RandomHandToDeck(1),
        )],
        ..Default::default()
    });
    db
}

#[test]
fn a_turn_end_value_goes_under_end_and_the_next_draw_under_turn() {
    use cardsim_core::{Action, InstanceId, ReserveCard, Seat};
    let db = db_with_hand_turn_end();
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 12]];
    let mut game = Game::new(&db, decks.clone(), 7).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    // 初手と2回のマリガンで1ターン目に入る。
    for _ in 0..2 {
        let action = Action::Mulligan { swap: 0 };
        let before = game.clone();
        game.step(&db, action).expect("legal");
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    assert!(matches!(game.phase, cardsim_core::Phase::Main(Seat::First)));
    // 手札で働くターン終了時の能力を持たせる。盤面の外から足すので、記録は再生しない。
    let id = InstanceId(game.next_instance_id());
    game.players[Seat::First.index()]
        .hand
        .push(ReserveCard::new(id, CardId::new(4)));
    let action = Action::EndTurn;
    let before = game.clone();
    game.step(&db, action).expect("legal");
    recorder
        .record(&before, action, &game)
        .expect("the action is recorded");
    let record = recorder.finish(&game);

    // ターンの終わりの誘発の値は `end` の下。
    let end = record
        .body
        .iter()
        .rev()
        .find(|line| matches!(line.row, Row::End(_)))
        .expect("an end row");
    assert!(
        end.children.iter().any(|child| matches!(
            child.row,
            Row::Value(ValueRow::Hand {
                seat: Seat::First,
                ..
            })
        )),
        "the turn-end value is under the end row: {:?}",
        end.children
    );
    // 次のターンの始まりのドローは、次の `turn` の下。
    let turn = record
        .body
        .iter()
        .rev()
        .find(|line| matches!(line.row, Row::Turn(_)))
        .expect("the next turn");
    assert!(
        turn.children.iter().any(|child| matches!(
            child.row,
            Row::Value(ValueRow::Drew {
                seat: Seat::Second,
                ..
            })
        )),
        "the turn-start draw is under the next turn: {:?}",
        turn.children
    );
}

#[test]
fn a_deck_out_at_the_turn_start_ends_with_the_turn_and_the_draw() {
    use cardsim_core::{Action, Outcome, Phase, Seat};
    let db = db();
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 12]];
    let mut game = Game::new(&db, decks.clone(), 3).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    for _ in 0..2 {
        let action = Action::Mulligan { swap: 0 };
        let before = game.clone();
        game.step(&db, action).expect("legal");
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    // 後攻の山札を空にし、先攻がターンを終えると、次のターンの始まりのドローで決着する。
    game.players[Seat::Second.index()].deck.clear();
    let action = Action::EndTurn;
    let before = game.clone();
    game.step(&db, action).expect("legal");
    recorder
        .record(&before, action, &game)
        .expect("the action is recorded");
    assert_eq!(
        game.phase,
        Phase::Over(Outcome::Win(Seat::First)),
        "the draw with no deck ends the game"
    );
    let record = recorder.finish(&game);

    let last = record.body.last().expect("a body line");
    let Row::Turn(turn) = &last.row else {
        panic!("the last row is the next turn: {:?}", last.row);
    };
    assert_eq!(turn.seat, Seat::Second);
    assert!(
        last.children.iter().any(|child| matches!(
            child.row,
            Row::Value(ValueRow::DeckOut {
                seat: Seat::Second,
                bottom: cardsim_core::DeckBottom::Reaper,
            })
        )),
        "the deck-out value is under the turn: {:?}",
        last.children
    );
    assert_eq!(record.result.value.value, ResultValue::FirstWins);
    assert_eq!(
        record
            .body
            .iter()
            .filter(|line| matches!(line.row, Row::End(_)))
            .count(),
        1,
        "only the first player's end row is in the record"
    );
    assert_eq!(
        record.result.value.hash,
        Some(cardsim_kamo::board_hash(&game))
    );
}

/// 山札切れの記録がデッキの下のカードと食い違えば、再生を止める。改変していない記録は最後まで再生できる。
#[test]
fn a_deck_out_value_of_another_kind_stops_the_replay() {
    use cardsim_core::{Action, Phase};
    let db = db();
    // 後攻のデッキを小さくして、ターンを終えるだけで後攻が引ききる。
    let decks = [vec![CardId::new(1); 12], vec![CardId::new(2); 6]];
    let mut game = Game::new(&db, decks.clone(), 3).expect("valid decks");
    let mut recorder = recorder(&game, decks);
    for _ in 0..2 {
        let action = Action::Mulligan { swap: 0 };
        let before = game.clone();
        game.step(&db, action).expect("legal");
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    while !matches!(game.phase, Phase::Over(_)) {
        let action = Action::EndTurn;
        let before = game.clone();
        game.step(&db, action).expect("legal");
        recorder
            .record(&before, action, &game)
            .expect("the action is recorded");
    }
    let record = recorder.finish(&game);
    assert_eq!(
        replay(&db, &record).expect("replay").stop(),
        None,
        "the untampered record replays to the end"
    );
    // 後攻が引ききるのは、最後の先攻のターン終了の後のドロー。
    let end = record
        .body
        .iter()
        .rposition(|line| matches!(line.row, Row::End(_)))
        .expect("the turn end");
    let step = step_of(&record, end);
    let mut tampered = record.clone();
    let mut flipped = false;
    for line in &mut tampered.body {
        for child in &mut line.children {
            if let Row::Value(ValueRow::DeckOut { bottom, .. }) = &mut child.row {
                *bottom = cardsim_core::DeckBottom::Victory;
                flipped = true;
            }
        }
    }
    assert!(flipped, "the record has a deck-out value");
    let replayed = replay(&db, &tampered).expect("replay");
    assert_eq!(
        replayed.stop(),
        Some((step, cardsim_record::Stop::Value)),
        "the recorded deck-out kind differs from the deck bottom"
    );
}

/// 手数はプレイとそれに続く選択を1手と数える。選択の行は、直前の手の番号になる。
#[test]
fn a_choice_is_not_counted_as_a_move() {
    let (_, mut record) = recorded_game();
    // このテストは選択の数え方だけを確かめるので、記録に残った有効化の行は外す。
    record
        .body
        .retain(|line| !matches!(line.row, Row::ArmExtraPp));
    let play = record
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Play(_)))
        .expect("the game has a play");
    // 手で数える：この記録にはまだ選択の行が無い。`play` の行の指し手の番号（0から）は、それより前の指し手の行の数。
    let action_index = record.body[..play]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    let before = action_count(&record);
    assert_eq!(move_count(&record), before, "the game has no choice row");

    // 最初のプレイの直後に、そのプレイに続く選択の行を入れる。
    let choice = BodyLine::new(Row::Choose(ChooseRow {
        pick: ChoosePick::Mode(0),
    }));
    record.body.insert(play + 1, choice);

    assert_eq!(action_count(&record), before + 1);
    assert_eq!(
        move_count(&record),
        before,
        "the choice joins the play before it"
    );
    assert_eq!(
        move_number(&record, action_index),
        action_index + 1,
        "the play's own move"
    );
    assert_eq!(
        move_number(&record, action_index + 1),
        action_index + 1,
        "the choice is in the same move as the play"
    );
    assert_eq!(
        move_number(&record, action_index + 2),
        action_index + 2,
        "the next action is the next move"
    );
    assert_eq!(move_number(&record, 0), 1, "the first action");
    assert_eq!(
        move_number(&record, usize::MAX),
        before,
        "past the end is the last move"
    );
}

/// エクストラPPの有効化は手に数えない。番号も直前の手と同じになる。
#[test]
fn the_extra_pp_arm_is_not_counted_as_a_move() {
    let (_, mut record) = recorded_game();
    let play = record
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Play(_)))
        .expect("the game has a play");
    // 手で数える：有効化を入れる所より前の、手として数える行動の数。
    let moves_before = record.body[..play]
        .iter()
        .filter(|line| {
            matches!(
                line.row,
                Row::Mulligan(_)
                    | Row::Play(_)
                    | Row::Attack(_)
                    | Row::Evolve(_)
                    | Row::SuperEvolve(_)
                    | Row::Engage(_)
                    | Row::Fuse(_)
                    | Row::End(_)
            )
        })
        .count();
    let arm_action = record.body[..play]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    let actions_before = action_count(&record);
    let before = move_count(&record);

    record.body.insert(play, BodyLine::new(Row::ArmExtraPp));

    assert_eq!(
        action_count(&record),
        actions_before + 1,
        "the arm is an action row"
    );
    assert_eq!(move_count(&record), before, "the arm is not a move");
    assert_eq!(
        move_number(&record, arm_action),
        moves_before,
        "the arm has the number of the move before it"
    );
    assert_eq!(
        move_number(&record, arm_action + 1),
        moves_before + 1,
        "the play after the arm is the next move"
    );
}
