//! 記録はカードの名前も文面も持たないことを確かめる。
//!
//! 名前は目録から作る生成の注釈にだけ現れる。
//! 注釈をすべて外した正規形の文字列に、自作のカードの名前が1つも現れないことを確かめる。

use cardsim_core::{CardDb, Class, Game};
use cardsim_eumenides::{Agent, RandomAgent};
use cardsim_kamo::{Annotations, Record, parse_record};
use cardsim_loadout::Environment;
use cardsim_record::{Format, Recorder, SeatInput, refresh_annotations, replay};

/// 自作のカードで1局プレイし、runner と同じ形で記録する。
fn played(db: &CardDb, seed: u64) -> Record {
    let [sword, dragon] = cardsim_testcards::decks();
    let mut decks = [sword.ids(), dragon.ids()];
    for deck in &mut decks {
        deck.sort_unstable();
    }
    let mut game = Game::new(db, decks.clone(), seed).expect("valid decks");
    let [first, second] = decks;
    let mut recorder = Recorder::new(
        &game,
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
                class: Class::Dragon,
                agent: "random".to_string(),
            },
        ],
        Format::rotation(Environment::new(9, 1)),
    )
    .expect("the new game is sealed");
    let mut agents = [RandomAgent::new(seed * 2), RandomAgent::new(seed * 2 + 1)];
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
    recorder.finish(&game)
}

/// 記録の行から注釈をすべて外した文字列。
fn without_annotations(record: &Record) -> String {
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
    cardsim_kamo::write_record(&record)
}

/// 行とその下の行の注釈を外す。
fn clear_annotations(line: &mut cardsim_record::BodyLine) {
    line.annotations = Annotations::empty();
    for child in &mut line.children {
        clear_annotations(child);
    }
}

#[test]
fn a_record_holds_no_card_name_or_text() {
    let db = cardsim_testcards::db();
    let names: Vec<String> = db.iter().map(|def| def.name.clone()).collect();
    assert!(!names.is_empty());

    let mut record = played(&db, 500);
    refresh_annotations(&mut record, &|id| {
        db.contains(id).then(|| db.get(id).name.as_str())
    });
    assert!(
        names
            .iter()
            .any(|name| cardsim_kamo::write_record(&record).contains(name.as_str())),
        "the names are in the annotations"
    );

    let text = without_annotations(&record);
    assert!(!text.is_empty());
    assert!(
        text.is_ascii(),
        "a record without a deck name is pure ASCII (nothing of the Japanese card data)"
    );
    for name in &names {
        assert!(
            !text.contains(name.as_str()),
            "the card name {name:?} leaked out of the annotations"
        );
    }

    // 注釈を外した文字列からも、同じ対局を再生できる。
    let read = parse_record(&text).expect("the canonical form parses");
    let replayed = replay(&db, &read).expect("the record replays");
    assert!(replayed.agrees());
}
