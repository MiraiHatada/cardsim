//! 記録の形と、書き換えた記録を黙って再生しないことを、自作のカードで確かめる。

use cardsim_core::{CardDb, Class, Game};
use cardsim_eumenides::{Agent, GreedyAgent, RandomAgent};
use cardsim_files::{read_file, write_file};
use cardsim_kamo::{CardValue, Hash, Record, Row, parse_record, write_record};
use cardsim_loadout::{Environment, Format};
use cardsim_probe::fuzz;
use cardsim_record::{Recorder, SeatInput, move_count, refresh_annotations, replay};

mod common;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Random,
    Greedy,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Random => "random",
            Kind::Greedy => "greedy",
        }
    }

    fn agent(self, seed: u64) -> Box<dyn Agent> {
        match self {
            Kind::Random => Box::new(RandomAgent::new(seed)),
            Kind::Greedy => Box::new(GreedyAgent::new(seed)),
        }
    }
}

/// 自作のカードの準備。デッキはカードIDの昇順にする [arch:record-format.deck-order]。
fn test_setup(seed: u64) -> fuzz::Setup {
    let [sword, dragon] = cardsim_testcards::decks();
    let mut decks = [sword.ids(), dragon.ids()];
    for deck in &mut decks {
        deck.sort_unstable();
    }
    fuzz::Setup {
        seed,
        classes: [Class::Sword, Class::Dragon],
        decks,
        policies: [fuzz::Policy::Random; 2],
    }
}

/// `kinds` の `Agent` で1局プレイし、runner と同じ形で記録する。
fn play_and_record(db: &CardDb, setup: &fuzz::Setup, kinds: [Kind; 2]) -> Record {
    let seed = setup.seed;
    let descs = cardsim_testcards::decks();
    let mut game = Game::new(db, setup.decks.clone(), seed).expect("valid decks");
    let [first, second] = setup.decks.clone();
    let mut recorder = Recorder::new(
        &game,
        [
            SeatInput {
                deck: first,
                name: Some(descs[0].name.to_string()),
                class: setup.classes[0],
                agent: kinds[0].name().to_string(),
            },
            SeatInput {
                deck: second,
                name: None,
                class: setup.classes[1],
                agent: kinds[1].name().to_string(),
            },
        ],
        Format::rotation(Environment::new(9, 1)),
    )
    .expect("the new game is sealed");
    let mut agents = [
        kinds[0].agent(seed.wrapping_mul(2)),
        kinds[1].agent(seed.wrapping_mul(2).wrapping_add(1)),
    ];
    for _ in 0..20_000 {
        if game.is_over() {
            break;
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let action = agents[seat.index()].act(db, &game);
        let note = cardsim_record::note(&game, action);
        game.step(db, action).expect("legal action");
        recorder
            .record_with(&note, action, &game)
            .expect("the game is sealed");
    }
    assert!(game.is_over(), "seed {seed}: the game did not finish");
    recorder.finish(&game)
}

#[test]
fn the_written_record_parses_and_writes_back_to_the_same_text() {
    let db = cardsim_testcards::db();
    let setup = test_setup(7);
    let mut record = play_and_record(&db, &setup, [Kind::Greedy, Kind::Random]);

    let plain = write_record(&record);
    let read = parse_record(&plain).expect("the record parses");
    assert_eq!(read, record);
    assert_eq!(
        write_record(&read),
        plain,
        "a second write is the same text"
    );

    // 目録を持つ書き手は注釈を付けてから書く。注釈を付けても読み書きは同じ。
    refresh_annotations(&mut record, &|id| {
        db.contains(id).then(|| db.get(id).name.as_str())
    });
    let annotated = write_record(&record);
    assert_ne!(annotated, plain, "the names are in the annotations");
    let read = parse_record(&annotated).expect("the annotated record parses");
    assert_eq!(read, record);
    assert_eq!(write_record(&read), annotated);
    let replayed = replay(&db, &read).expect("replay");
    assert!(replayed.agrees(), "the annotations do not change the game");
}

#[test]
fn a_changed_end_hash_and_an_illegal_row_are_reported() {
    let db = cardsim_testcards::db();
    let setup = test_setup(3);
    let record = play_and_record(&db, &setup, [Kind::Greedy, Kind::Greedy]);
    let moves = move_count(&record);
    assert!(moves > 4);

    let mut drifted = record.clone();
    let end = drifted
        .body
        .iter()
        .position(|line| matches!(line.row, Row::End(_)))
        .expect("the game has a turn end");
    let Row::End(end_row) = &mut drifted.body[end].row else {
        unreachable!("the row is an end");
    };
    end_row.hash = Some(Hash::new(0));
    let step = drifted.body[..end]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    let replayed = replay(&db, &drifted).expect("replay");
    assert_eq!(replayed.first_hash_mismatch, Some(step));
    assert_eq!(replayed.stop(), None, "the replay goes on past a drift");
    assert_eq!(replayed.games.len(), moves + 1);

    let mut broken = record.clone();
    let attack = broken
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Attack(_)))
        .expect("the game has an attack");
    let Row::Attack(attack_row) = &mut broken.body[attack].row else {
        unreachable!("the row is an attack");
    };
    attack_row.unit = cardsim_kamo::Position::Index(9);
    let replayed = replay(&db, &broken).expect("replay");
    let step = broken.body[..attack]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    assert_eq!(replayed.stop(), Some((step, cardsim_record::Stop::Illegal)));
    assert_eq!(replayed.games.len(), step + 1);
    assert!(!replayed.result_matches);
    assert!(!replayed.agrees());
}

#[test]
fn a_written_file_round_trips_and_a_value_word_that_lies_is_stopped() {
    let db = cardsim_testcards::db();
    let setup = test_setup(11);
    let record = play_and_record(&db, &setup, [Kind::Random, Kind::Random]);

    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runner-records");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("game.kamo");
    write_file(&path, &record).expect("write");
    assert_eq!(read_file(&path).expect("read"), record);

    // 山札から引いた値の語を「引いた」から「引く以外」に変えると、その手で止まる。
    let (row, child) = record
        .body
        .iter()
        .enumerate()
        .find_map(|(row, line)| {
            line.children.iter().enumerate().find_map(|(child, line)| {
                matches!(line.row, Row::Value(cardsim_kamo::ValueRow::Drew { .. }))
                    .then_some((row, child))
            })
        })
        .expect("a drawn value");
    let before = record.body[..row]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    let step = if record.body[row].row.is_move() {
        before
    } else {
        before - 1
    };
    let mut tampered = record.clone();
    let Row::Value(cardsim_kamo::ValueRow::Drew { seat, card, state }) =
        &mut tampered.body[row].children[child].row
    else {
        unreachable!("a drawn value");
    };
    tampered.body[row].children[child] =
        cardsim_record::BodyLine::new(Row::Value(cardsim_kamo::ValueRow::Deck {
            seat: *seat,
            card: *card,
            state: state.clone(),
        }));
    let replayed = replay(&db, &tampered).expect("the record replays");
    assert_eq!(replayed.stop(), Some((step, cardsim_record::Stop::Value)));
    std::fs::remove_file(&path).ok();
}

#[test]
fn a_fuzz_self_play_record_replays_and_writes_back() {
    let db = cardsim_cards::card_db();
    for seed in 0..5 {
        let mut setup = fuzz::Setup::from_seed(&db, seed);
        for deck in &mut setup.decks {
            deck.sort_unstable();
        }
        let record = play_and_record(&db, &setup, [Kind::Random, Kind::Random]);
        let text = write_record(&record);
        let read = parse_record(&text).expect("the written record parses");
        assert_eq!(write_record(&read), text, "seed {seed}: the text is stable");
        let replayed = replay(&db, &read).expect("the record replays");
        assert!(replayed.agrees(), "seed {seed}: the replay drifts");
        // 初手の値と、ターンの始まりのドローはどの局にもある。
        let values: Vec<&cardsim_kamo::ValueRow> = record
            .body
            .iter()
            .flat_map(|line| &line.children)
            .filter_map(|line| match &line.row {
                Row::Value(value) => Some(value),
                _ => None,
            })
            .collect();
        assert!(
            values
                .iter()
                .any(|value| matches!(value, cardsim_kamo::ValueRow::Dealt { .. })),
            "seed {seed}: no dealt value"
        );
        assert!(
            values
                .iter()
                .any(|value| matches!(value, cardsim_kamo::ValueRow::Drew { .. })),
            "seed {seed}: no drawn value"
        );
    }
}

#[test]
fn a_card_value_of_another_card_is_reported() {
    let db = cardsim_testcards::db();
    let setup = test_setup(21);
    let record = play_and_record(&db, &setup, [Kind::Random, Kind::Random]);
    let mut tampered = record.clone();
    let play = tampered
        .body
        .iter()
        .position(|line| matches!(line.row, Row::Play(_)))
        .expect("the game has a play");
    let Row::Play(play_row) = &mut tampered.body[play].row else {
        unreachable!("the row is a play");
    };
    let other = db
        .iter()
        .map(|def| def.id)
        .find(|id| {
            *id != match play_row.card {
                CardValue::Id(id) => id,
                _ => unreachable!("a reproducible record has a card id"),
            }
        })
        .expect("another card");
    play_row.card = CardValue::Id(other);
    let replayed = replay(&db, &tampered).expect("replay");
    let step = tampered.body[..play]
        .iter()
        .filter(|line| line.row.is_move())
        .count();
    assert_eq!(replayed.first_card_mismatch, Some(step));
    assert!(!replayed.agrees());
}
