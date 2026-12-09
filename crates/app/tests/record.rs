//! 対局のセッションを `.kamo` の記録に書く。書き手の不変条件と、デッキの並び・注釈を確かめる。

use cardsim_app::{Cards, Environment, GameSetup, Notice, PlayerRecord, RecordProblem, Session};
use cardsim_eumenides::GreedyAgent;
use cardsim_kamo::{Annotations, CardValue, Row, parse_record, write_record};

mod common;

fn player(deck: &cardsim_app::DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

/// 記録の席 `seat` の組んだデッキの値。再現できる記録の席はいつも具体的なクラスを持つ [kamo:kind]。
fn record_deck(record: &cardsim_kamo::Record, seat: usize) -> cardsim_app::DeckList {
    let seat = [cardsim_app::Seat::First, cardsim_app::Seat::Second][seat];
    record
        .deck_list(seat)
        .expect("a full record has a concrete seat class")
}

/// 数十手進めた対局の記録。
fn played(cards: &Cards) -> (GameSetup, cardsim_kamo::Record) {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword, "greedy"), player(&dragon, "human")],
    );
    let mut session = Session::start(cards, setup.clone()).expect("the decks are valid");
    let mut greedy = GreedyAgent::new(9);
    for _ in 0..40 {
        if session.is_over() || session.step_agent(cards, &mut greedy).is_none() {
            break;
        }
    }
    let record = session.to_record(cards).expect("the record writes");
    (setup, record)
}

/// 席の `agent` は種類の語だけで、人が読む設定と `Agent` の seed は記録に書かない。
#[test]
fn a_seat_writes_only_the_agent_kind() {
    let cards = common::test_cards();
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let agent = |kind: &str| {
        cardsim_app::AgentRecord::new(kind)
            .with_label(Some("iters=200 candidates=8".to_string()))
            .with_seed(7)
    };
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                agent("greedy"),
            ),
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Dragon),
                agent("mcts"),
            ),
        ],
    );
    let mut session = Session::start(&cards, setup).expect("the decks are valid");
    assert!(session.apply(&cards, cardsim_app::Action::Mulligan { swap: 0 }));
    assert!(session.apply(&cards, cardsim_app::Action::Mulligan { swap: 0 }));
    let record = session.to_record(&cards).expect("the record writes");
    let text = write_record(&record);
    assert!(text.contains("agent:greedy"), "{text}");
    assert!(text.contains("agent:mcts"), "{text}");
    assert!(!text.contains("iters=200"), "{text}");
    assert!(!text.contains("seed"), "{text}");
}

/// `.damo` から始めた対局の記録の席に、`.damo` の `class` が写る。
#[test]
fn a_game_started_from_a_damo_writes_its_class_into_the_seat() {
    let cards = common::test_cards();
    let sword = common::test_sword();
    let dragon = common::test_dragon();
    let setup = cards
        .deck_setup(
            7,
            [(&sword, "sword"), (&dragon, "dragon")],
            ["human", "human"],
        )
        .expect("the test decks are valid");
    let mut session = Session::start(&cards, setup).expect("the test decks are valid");
    let mut greedy = GreedyAgent::new(9);
    for _ in 0..10 {
        if session.is_over() || session.step_agent(&cards, &mut greedy).is_none() {
            break;
        }
    }
    let record = session.to_record(&cards).expect("the record writes");
    assert_eq!(
        record.seats[0].value.class,
        cardsim_app::SeatClass::Class(cardsim_app::Class::Sword)
    );
    assert_eq!(
        record.seats[1].value.class,
        cardsim_app::SeatClass::Class(cardsim_app::Class::Dragon)
    );
}

/// 席のクラスが見えない対局は、再現できる記録に書けない。
#[test]
fn a_seat_without_a_visible_class_cannot_be_saved() {
    let cards = common::test_cards();
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let hidden = || {
        PlayerRecord::new(
            None,
            cardsim_app::SeatClass::Hidden,
            cardsim_app::AgentRecord::new("random"),
        )
    };
    let setup = GameSetup::new(
        7,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [hidden(), hidden()],
    );
    let mut session = Session::start(&cards, setup).expect("the test decks are valid");
    let mut greedy = GreedyAgent::new(9);
    session.step_agent(&cards, &mut greedy).expect("a move");
    assert_eq!(
        session.to_record(&cards),
        Err(cardsim_app::RecordError::SeatClassUnknown)
    );
}

/// 指し手の行の添え字。
fn move_rows(record: &cardsim_kamo::Record) -> Vec<usize> {
    record
        .body
        .iter()
        .enumerate()
        .filter(|(_, line)| line.row.is_move())
        .map(|(index, _)| index)
        .collect()
}

/// 最初の `play` の行の添え字と、その指し手の番号（0から）。
fn first_play(record: &cardsim_kamo::Record) -> (usize, usize) {
    let moves = move_rows(record);
    let play = moves
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let step = moves
        .iter()
        .position(|&index| index == play)
        .expect("the play's step");
    (play, step)
}

/// 記録の行から注釈をすべて外した文字列。
fn without_annotations(record: &cardsim_kamo::Record) -> String {
    let mut record = record.clone();
    record.header = Annotations::empty();
    record.format.annotations = Annotations::empty();
    for seat in &mut record.seats {
        seat.annotations = Annotations::empty();
    }
    record.viewpoint.annotations = Annotations::empty();
    record.hand.annotations = Annotations::empty();
    for section in &mut record.decks {
        section.open = Annotations::empty();
        if let Some(name) = &mut section.deck.name {
            name.annotations = Annotations::empty();
        }
        for card in &mut section.deck.cards {
            card.annotations = Annotations::empty();
        }
        section.close = Annotations::empty();
    }
    record.result.annotations = Annotations::empty();
    for line in &mut record.body {
        clear_annotations(line);
    }
    for line in &mut record.result_events {
        clear_annotations(line);
    }
    write_record(&record)
}

/// 行とその下の行の注釈を外す。
fn clear_annotations(line: &mut cardsim_record::BodyLine) {
    line.annotations = Annotations::empty();
    for child in &mut line.children {
        clear_annotations(child);
    }
}

#[test]
fn a_session_record_parses_and_writes_back_to_the_same_text() {
    let cards = common::test_cards();
    let (_, record) = played(&cards);
    let text = write_record(&record);
    let read = parse_record(&text).expect("the record parses");
    assert_eq!(read, record);
    assert_eq!(write_record(&read), text, "a second write is the same text");

    // 席のプレイヤーの名前は空の文字列。文法は空の文字列を受け付ける。
    assert!(
        text.contains("seat first player:\"\" agent:greedy"),
        "the empty player name is written: {text}"
    );
    assert_eq!(read.seats[0].value.player, "");
}

#[test]
fn the_deck_in_the_record_is_the_sorted_deck_of_the_game() {
    let cards = common::test_cards();
    let (setup, record) = played(&cards);
    for seat in 0..2 {
        let expanded = record_deck(&record, seat).expand();
        assert_eq!(expanded, setup.decks[seat], "the deck is in card-id order");
        assert!(
            expanded.windows(2).all(|pair| pair[0] <= pair[1]),
            "the deck is ascending"
        );
        // 記録のデッキと hash は、`Game::new` に渡した並びから作り直せる。
        let replayed = cardsim_record::replay(cards.db(), &record).expect("the record replays");
        assert!(replayed.initial_hash_matches);
    }
}

#[test]
fn the_setup_sorts_the_decks_before_the_game_starts() {
    let cards = common::test_cards();
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let mut reversed = sword.deck_list().expand();
    reversed.reverse();
    assert!(!reversed.windows(2).all(|pair| pair[0] <= pair[1]));
    let mut dragon_deck = dragon.deck_list().expand();
    dragon_deck.reverse();
    let setup = GameSetup::new(
        7,
        [reversed, dragon_deck],
        [player(&sword, "greedy"), player(&dragon, "greedy")],
    );
    for deck in &setup.decks {
        assert!(
            deck.windows(2).all(|pair| pair[0] <= pair[1]),
            "the setup puts the deck in card-id order"
        );
    }
    let mut session = Session::start(&cards, setup.clone()).expect("the decks are valid");
    let mut greedy = GreedyAgent::new(3);
    for _ in 0..10 {
        if session.is_over() || session.step_agent(&cards, &mut greedy).is_none() {
            break;
        }
    }
    let record = session.to_record(&cards).expect("the record writes");
    assert_eq!(record_deck(&record, 0).expand(), setup.decks[0]);
    assert_eq!(record_deck(&record, 1).expand(), setup.decks[1]);
    let replayed = cardsim_record::replay(cards.db(), &record).expect("the record replays");
    assert!(replayed.agrees());
}

#[test]
fn a_wrong_annotation_is_a_notice() {
    let cards = common::test_cards();
    let (_, mut record) = played(&cards);
    let line = record
        .body
        .iter_mut()
        .find(|line| {
            matches!(line.row, cardsim_kamo::Row::Play(_))
                && line
                    .annotations
                    .generated
                    .iter()
                    .any(|generated| generated.word == 2)
        })
        .expect("a play with a card name annotation");
    line.annotations
        .generated
        .iter_mut()
        .find(|generated| generated.word == 2)
        .expect("the card name annotation")
        .text = "違う名前".to_string();

    let mut session = Session::default();
    session
        .open(&cards, &record, "test.kamo")
        .expect("the record opens");
    match session.notice() {
        Some(Notice::RecordOpened { annotations, .. }) => {
            assert_eq!(*annotations, 1, "the wrong annotation is a notice");
        }
        other => panic!("expected an opened notice, got {other:?}"),
    }
    assert_eq!(
        cardsim_app::Labels::JA.notice(session.notice().expect("a notice")),
        "記録を開いた（注釈が目録と違う所が1か所）（test.kamo）"
    );

    // 記録の環境が手元のカードIDテーブルと違えば、再生しない。
    let mut another = record;
    let revision = another.format.value.environment.revision;
    another.format.value.environment = Environment::new(99, revision);
    let mut session = Session::default();
    let error = session
        .open(&cards, &another, "test.kamo")
        .expect_err("the environment differs");
    assert!(error.contains("environment"), "{error}");
}

#[test]
fn the_generated_annotations_hold_the_card_names() {
    let cards = common::test_cards();
    let (_, record) = played(&cards);
    let text = write_record(&record);
    let names: Vec<String> = cards.db().iter().map(|def| def.name.clone()).collect();
    assert!(
        names.iter().any(|name| text.contains(name.as_str())),
        "the card names are in the annotations"
    );
    let canonical = without_annotations(&record);
    for name in &names {
        assert!(
            !canonical.contains(name.as_str()),
            "the card name {name:?} leaked out of the annotations"
        );
    }
    // 注釈を外した正規形からも再生できる。
    let read = parse_record(&canonical).expect("the canonical form parses");
    assert!(
        cardsim_record::replay(cards.db(), &read)
            .expect("replay")
            .agrees()
    );
}

#[test]
fn a_changed_card_id_is_a_notice_at_that_move() {
    let cards = common::test_cards();
    let (_, record) = played(&cards);
    let (play, step) = first_play(&record);
    let actual = match &record.body[play].row {
        Row::Play(play) => play.card,
        _ => unreachable!("the row is a play"),
    };
    let other = record.decks[0]
        .deck
        .cards
        .iter()
        .map(|card| CardValue::Id(card.value.id))
        .find(|card| *card != actual)
        .expect("another card in the deck");
    let mut changed = record.clone();
    let Row::Play(play_row) = &mut changed.body[play].row else {
        unreachable!("the row is a play");
    };
    play_row.card = other;

    let mut session = Session::default();
    session
        .open(&cards, &changed, "test.kamo")
        .expect("the record opens");
    match session.notice() {
        Some(Notice::RecordOpened {
            problem: Some(RecordProblem::CardDiffers { step: reported }),
            ..
        }) => assert_eq!(*reported, step + 1),
        other => panic!("expected a card notice, got {other:?}"),
    }
    // 名前の注釈は変えていないので、目録との食い違いも1か所になる。
    assert_eq!(
        cardsim_app::Labels::JA.notice(session.notice().expect("a notice")),
        format!(
            "{}手目のカードが記録と違う（記録のカードIDが違う）（注釈が目録と違う所が1か所）（test.kamo）",
            step + 1
        )
    );
}

#[test]
fn a_wrong_seat_mark_is_a_notice_at_that_move() {
    let cards = common::test_cards();
    let (_, record) = played(&cards);
    let (play, step) = first_play(&record);
    let replayed = cardsim_record::replay(cards.db(), &record).expect("the record replays");
    let deciding = replayed.games[step]
        .deciding_seat()
        .expect("the play is in play");
    let mut changed = record.clone();
    changed.body[play].mark = Some(deciding.other());

    let mut session = Session::default();
    session
        .open(&cards, &changed, "test.kamo")
        .expect("the record opens");
    match session.notice() {
        Some(Notice::RecordOpened {
            problem: Some(RecordProblem::MarkDiffers { step: reported }),
            ..
        }) => assert_eq!(*reported, step + 1),
        other => panic!("expected a mark notice, got {other:?}"),
    }

    // 判断した席の印なら食い違いにしない。
    changed.body[play].mark = Some(deciding);
    let mut session = Session::default();
    session
        .open(&cards, &changed, "test.kamo")
        .expect("the record opens");
    assert!(matches!(
        session.notice(),
        Some(Notice::RecordOpened { problem: None, .. })
    ));
}
