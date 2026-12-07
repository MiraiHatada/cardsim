//! 手で直した記録の `hash` を、流し直した盤面から書き直す。

use std::path::{Path, PathBuf};

use cardsim_app::{
    CardId, Cards, GameSetup, PlayerRecord, RehashError, RehashStop, Session, rehash_record,
    rehash_record_file, write_file,
};
use cardsim_eumenides::GreedyAgent;
use cardsim_kamo::{
    CardValue, Hash, Position, Record, ResultValue, Row, ValueRow, row_text, write_record,
};
use cardsim_record::replay;

mod common;

fn player(deck: &cardsim_app::DeckFile, agent: &str) -> PlayerRecord {
    cardsim_app::deck_player(deck, agent)
}

/// 数十手進めた対局の記録。
fn played(cards: &Cards) -> Record {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        42,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword, "greedy"), player(&dragon, "human")],
    );
    let mut session = Session::start(cards, setup).expect("the decks are valid");
    let mut greedy = GreedyAgent::new(9);
    for _ in 0..40 {
        if session.is_over() || session.step_agent(cards, &mut greedy).is_none() {
            break;
        }
    }
    session.to_record(cards).expect("the record writes")
}

/// `hash` を持つ区切りの数（`opening`・各 `end`・`result`）。
fn boundaries(record: &Record) -> usize {
    1 + record
        .body
        .iter()
        .filter(|line| matches!(line.row, Row::End(_)))
        .count()
        + 1
}

/// `opening` と `result` の `hash` を間違え、`end` の `hash` を交互に間違えるか消した記録。
/// 値を変えた区切りの数と、足りない区切りの数を返す。
fn tampered(record: &Record) -> (Record, usize, usize) {
    let mut tampered = record.clone();
    let mut changed = 0;
    let mut added = 0;
    let mut ends = 0;
    for line in &mut tampered.body {
        match &mut line.row {
            Row::Opening(opening) => {
                opening.hash = Some(Hash::new(0));
                changed += 1;
            }
            Row::End(end) => {
                if ends % 2 == 0 {
                    end.hash = Some(Hash::new(0));
                    changed += 1;
                } else {
                    end.hash = None;
                    added += 1;
                }
                ends += 1;
            }
            _ => {}
        }
    }
    tampered.result.value.hash = Some(Hash::new(0));
    changed += 1;
    (tampered, changed, added)
}

/// `opening`・`end`・`result` の `hash` をすべて消した記録。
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

/// テストのための空のディレクトリ。
fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// ファイルの並び（一時のファイルが残っていないことの確認に使う）。
fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("the directory reads")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// 観測の記録。`hash` を持てない [kamo:kind]。
fn observed(cards: &Cards) -> String {
    let version = cards.data_environment();
    format!(
        "kamo 1 record observed\n\
         format rotation environment:{}.{}\n\
         seat first player:\"\" agent:human class:?\n\
         seat second player:\"\" agent:human class:?\n\
         viewpoint none\n\
         hand first:hidden second:hidden\n\
         deck first source:unknown\n\
         end-deck\n\
         deck second source:unknown\n\
         end-deck\n\
         opening\n  dealt first count:4\n  dealt second count:4\nresult unknown\n",
        version.card_set.number(),
        version.revision
    )
}

#[test]
fn rewriting_the_hashes_restores_the_record() {
    let cards = common::test_cards();
    let record = played(&cards);
    let (tampered, changed, added) = tampered(&record);

    let rehashed = rehash_record(cards.clone(), &tampered).expect("the hashes are rewritten");
    assert_eq!(rehashed.record, record, "the hashes come back");
    assert_eq!(
        write_record(&rehashed.record),
        write_record(&record),
        "the rewritten text is the same as the original"
    );
    assert_eq!(rehashed.changed, changed);
    assert_eq!(rehashed.added, added);
    assert_eq!(rehashed.unchanged, boundaries(&record) - changed - added);
    assert!(
        replay(cards.db(), &rehashed.record)
            .expect("replay")
            .agrees()
    );
}

#[test]
fn missing_hashes_are_added_to_every_boundary() {
    let cards = common::test_cards();
    let record = played(&cards);
    let missing = without_hashes(&record);

    let rehashed = rehash_record(cards.clone(), &missing).expect("the hashes are added");
    assert_eq!(
        rehashed.record, record,
        "the added hashes are the original ones"
    );
    assert_eq!(rehashed.changed, 0);
    assert_eq!(rehashed.added, boundaries(&record));
    assert_eq!(rehashed.unchanged, 0);
    assert!(
        replay(cards.db(), &rehashed.record)
            .expect("replay")
            .agrees()
    );
}

#[test]
fn a_file_is_replaced_by_the_rewritten_record() {
    let cards = common::test_cards();
    let record = played(&cards);
    let (tampered, _, _) = tampered(&record);
    let dir = temp_dir("rehash-file");
    let path = dir.join("game.kamo");
    write_file(&path, &tampered).expect("the tampered record is written");

    let rehashed = rehash_record_file(cards, &path).expect("the file is rewritten");
    assert_eq!(rehashed.record, record);
    assert_eq!(
        std::fs::read_to_string(&path).expect("the record reads"),
        write_record(&record),
        "the file holds the original text"
    );
    assert_eq!(file_names(&dir), vec!["game.kamo".to_string()]);
}

#[test]
fn a_record_that_stops_leaves_the_file_alone() {
    let cards = common::test_cards();
    let record = played(&cards);
    let mut broken = record.clone();
    let play = broken
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Play(_)))
        .expect("the game has a play");
    let Row::Play(play) = &mut play.row else {
        unreachable!("the row is a play");
    };
    play.hand = Position::Index(9);
    let dir = temp_dir("rehash-illegal");
    let path = dir.join("game.kamo");
    write_file(&path, &broken).expect("the broken record is written");
    let before = std::fs::read(&path).expect("the record reads");

    let error = rehash_record_file(cards, &path).expect_err("the replay stops");
    match error {
        RehashError::Stopped { reason, line, .. } => {
            assert_eq!(reason, RehashStop::Illegal, "{reason}");
            assert!(
                line.as_deref()
                    .is_some_and(|line| line.starts_with("play hand:10")),
                "the stopped row is named: {line:?}"
            );
        }
        other => panic!("expected a stopped replay, got {other}"),
    }
    assert_eq!(std::fs::read(&path).expect("the record reads"), before);
    assert_eq!(file_names(&dir), vec!["game.kamo".to_string()]);
}

#[test]
fn a_row_whose_card_is_not_on_the_board_is_refused() {
    let cards = common::test_cards();
    let record = played(&cards);
    let mut broken = record.clone();
    let play = broken
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Play(_)))
        .expect("the game has a play");
    let Row::Play(play) = &mut play.row else {
        unreachable!("the row is a play");
    };
    play.card = CardValue::Id(CardId::new(999_999));

    let error = rehash_record(cards, &broken).expect_err("the card is not on the board");
    match error {
        RehashError::Stopped { reason, line, .. } => {
            assert_eq!(reason, RehashStop::Card, "{reason}");
            assert!(
                line.as_deref()
                    .is_some_and(|line| line.starts_with("play ") && line.contains("id:999999")),
                "the row is named with its card: {line:?}"
            );
        }
        other => panic!("expected a card that differs, got {other}"),
    }
}

#[test]
fn a_seat_mark_that_is_not_the_decider_is_refused() {
    let cards = common::test_cards();
    let record = played(&cards);
    let replayed = replay(cards.db(), &record).expect("the record replays");
    let mut broken = record.clone();
    let mut step = 0;
    let mut end = None;
    for line in &mut broken.body {
        if !line.row.is_move() {
            continue;
        }
        if matches!(line.row, Row::End(_)) {
            let deciding = replayed.games[step]
                .deciding_seat()
                .expect("an end is decided on a board in play");
            line.mark = Some(deciding.other());
            end = Some(step);
            break;
        }
        step += 1;
    }
    let step = end.expect("the record has an end");

    let error = rehash_record(cards, &broken).expect_err("the mark is not the decider's");
    match error {
        RehashError::Stopped {
            step: reported,
            reason,
            line,
            ..
        } => {
            assert_eq!(reported, step + 1, "the move number is 1-based");
            assert_eq!(reason, RehashStop::Mark, "{reason}");
            assert!(
                line.as_deref().is_some_and(|line| {
                    line.starts_with("^ end ") || line.starts_with("v end ")
                }),
                "the row is named with its mark: {line:?}"
            );
        }
        other => panic!("expected a mark that differs, got {other}"),
    }
}

#[test]
fn an_opening_value_that_is_not_in_the_deck_is_refused_at_that_row() {
    let cards = common::test_cards();
    let record = played(&cards);
    let mut broken = record.clone();
    let opening = broken
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Opening(_)))
        .expect("the record has an opening");
    let dealt = opening
        .children
        .iter_mut()
        .find(|child| matches!(child.row, Row::Value(ValueRow::Dealt { .. })))
        .expect("the opening has dealt rows");
    let Row::Value(ValueRow::Dealt { card, .. }) = &mut dealt.row else {
        unreachable!("the row is a dealt value");
    };
    *card = CardId::new(999_999);

    let error = rehash_record(cards, &broken).expect_err("the opening card is not in the deck");
    match error {
        RehashError::Stopped {
            step, reason, line, ..
        } => {
            assert_eq!(step, 0, "an opening value is not a move");
            assert_eq!(reason, RehashStop::Value, "{reason}");
            assert!(
                line.as_deref().is_some_and(|line| {
                    line.starts_with("dealt first pos:1") && line.contains("id:999999")
                }),
                "the dealt row is named: {line:?}"
            );
        }
        other => panic!("expected an opening value that differs, got {other}"),
    }
}

/// 記録の `opening` の行。
fn opening_of(record: &mut Record) -> &mut cardsim_kamo::BodyLine {
    record
        .body
        .iter_mut()
        .find(|line| matches!(line.row, Row::Opening(_)))
        .expect("the record has an opening")
}

/// 止まった区切りが `opening` の値の段で、名指しした行が `starts` で始まることを確かめる。
fn assert_opening_stop(error: RehashError, starts: &str) {
    match error {
        RehashError::Stopped {
            step, reason, line, ..
        } => {
            assert_eq!(step, 0, "an opening value is not a move");
            assert_eq!(reason, RehashStop::Value, "{reason}");
            assert!(
                line.as_deref().is_some_and(|line| line.starts_with(starts)),
                "the row is named: {line:?}"
            );
        }
        other => panic!("expected an opening value that differs, got {other}"),
    }
}

#[test]
fn an_opening_value_for_the_wrong_seat_is_refused_at_that_row() {
    let cards = common::test_cards();
    let mut broken = played(&cards);
    let dealt = opening_of(&mut broken)
        .children
        .iter_mut()
        .find(|child| matches!(child.row, Row::Value(ValueRow::Dealt { .. })))
        .expect("the opening has dealt rows");
    let Row::Value(ValueRow::Dealt { seat, .. }) = &mut dealt.row else {
        unreachable!("the row is a dealt value");
    };
    *seat = cardsim_app::Seat::Second;

    let error = rehash_record(cards, &broken).expect_err("the dealt row names the other seat");
    assert_opening_stop(error, "dealt second pos:1");
}

#[test]
fn an_opening_short_of_values_is_refused_at_the_opening_row() {
    let cards = common::test_cards();
    let mut broken = played(&cards);
    let opening = opening_of(&mut broken);
    let last = opening
        .children
        .iter()
        .rposition(|child| matches!(child.row, Row::Value(ValueRow::Dealt { .. })))
        .expect("the opening has dealt rows");
    opening.children.remove(last);

    let error = rehash_record(cards, &broken).expect_err("the opening lacks a value");
    assert_opening_stop(error, "opening");
}

#[test]
fn an_opening_with_an_extra_value_is_refused_at_that_row() {
    let cards = common::test_cards();
    let mut broken = played(&cards);
    let opening = opening_of(&mut broken);
    let last = opening
        .children
        .iter()
        .rposition(|child| matches!(child.row, Row::Value(ValueRow::Dealt { .. })))
        .expect("the opening has dealt rows");
    // 後攻の5行目。山札にはまだ同じカードがあるので、山札との照らしでは止まらない。
    let mut extra = opening.children[last].clone();
    let Row::Value(ValueRow::Dealt { position, .. }) = &mut extra.row else {
        unreachable!("the row is a dealt value");
    };
    *position += 1;
    opening.children.insert(last + 1, extra);

    let error = rehash_record(cards, &broken).expect_err("the opening has a value too many");
    assert_opening_stop(error, "dealt second pos:5");
}
#[test]
fn a_value_row_that_does_not_fit_is_refused() {
    let cards = common::test_cards();
    let record = played(&cards);
    let mut broken = record.clone();
    let mut step = 0;
    let mut found = None;
    for line in &mut broken.body {
        if !line.row.is_move() {
            continue;
        }
        if let Some(child) = line
            .children
            .iter_mut()
            .find(|child| matches!(child.row, Row::Value(ValueRow::Drew { .. })))
        {
            let Row::Value(ValueRow::Drew { card, .. }) = &mut child.row else {
                unreachable!("the row is a drawn value");
            };
            *card = CardId::new(999_999);
            found = Some((step, row_text(line)));
            break;
        }
        step += 1;
    }
    let (step, expected_line) = found.expect("the record has a drawn value under a move");

    let error = rehash_record(cards, &broken).expect_err("the value row does not fit");
    match error {
        RehashError::Stopped {
            step: reported,
            reason,
            line,
            ..
        } => {
            assert_eq!(reported, step + 1, "the move number is 1-based");
            assert_eq!(reason, RehashStop::Value, "{reason}");
            assert_eq!(line, Some(expected_line), "the move that stops is named");
        }
        other => panic!("expected a value that differs, got {other}"),
    }
}

#[test]
fn an_observed_record_is_refused_and_its_file_stays() {
    let cards = common::test_cards();
    let text = observed(&cards);
    let dir = temp_dir("rehash-observed");
    let path = dir.join("game.kamo");
    std::fs::write(&path, &text).expect("the observed record is written");

    let error = rehash_record_file(cards, &path).expect_err("an observed record has no hash");
    assert!(matches!(error, RehashError::Observed), "{error}");
    assert_eq!(
        std::fs::read_to_string(&path).expect("the record reads"),
        text
    );
    assert_eq!(file_names(&dir), vec!["game.kamo".to_string()]);
}

#[test]
fn a_result_that_does_not_match_is_refused() {
    let cards = common::test_cards();
    let record = played(&cards);
    let mut broken = record.clone();
    broken.result.value.value = match record.result.value.value {
        ResultValue::FirstWins => ResultValue::SecondWins,
        _ => ResultValue::FirstWins,
    };
    let error = rehash_record(cards, &broken).expect_err("the result is not the replay's");
    assert!(matches!(error, RehashError::ResultDiffers), "{error}");
}
