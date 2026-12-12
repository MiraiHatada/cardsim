//! 記録の途中から対局を再開するAPIの検査。
//!
//! 記録をシミュレーターで再生し、指定した手までの履歴を復元する。
//! 続きはいつも新しい乱数で指し、書いた記録は値の行だけで最初から再生できる。

use std::path::PathBuf;

use cardsim_app::{
    AgentKind, Cards, DeckFile, GameSetup, HandView, Match, Notice, PlayerRecord, RecordProblem,
    Resume, Session, Visibility,
};
use cardsim_core::{Action, CardId, Phase, Seat};
use cardsim_eumenides::GreedyAgent;
use cardsim_kamo::{CardValue, Hash, Position, Record, Row, parse_record, write_record};
use cardsim_record::{action_count, move_number, replay};

mod common;

fn resume(step: usize, humans: Option<[bool; 2]>, agent: &str) -> Resume {
    Resume {
        source: "games.kamo".to_string(),
        step,
        humans,
        agent: agent.to_string(),
    }
}

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "greedy")
}

fn setup(sword: &DeckFile, dragon: &DeckFile, seed: u64) -> GameSetup {
    GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(sword), player(dragon)],
    )
}

/// `Agent` どうしで数十手進めた対局と、その記録。
fn played(cards: &Cards) -> (Record, usize) {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let mut session =
        Session::start(cards, setup(&sword, &dragon, 42)).expect("the decks are valid");
    let mut greedy = GreedyAgent::new(7);
    for _ in 0..80 {
        if session.is_over() || session.step_agent(cards, &mut greedy).is_none() {
            break;
        }
    }
    let record = session.to_record(cards).expect("the record writes");
    let replayed = replay(cards.db(), &record).expect("the record replays");
    // 先攻・後攻のどちらの手番でもよい。両者の手札が残っているメインフェーズを選ぶ。
    let step = (6..replayed.games.len().saturating_sub(1))
        .find(|&step| {
            matches!(replayed.games[step].phase, Phase::Main(_))
                && [Seat::First, Seat::Second]
                    .iter()
                    .all(|&seat| !replayed.games[step].player(seat).hand.is_empty())
        })
        .expect("a main phase with both hands");
    (record, step)
}

/// 最後まで進めた対局の記録。
fn finished(cards: &Cards) -> Record {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let mut session =
        Session::start(cards, setup(&sword, &dragon, 42)).expect("the decks are valid");
    let mut greedy = GreedyAgent::new(11);
    for _ in 0..4_000 {
        if session.is_over() {
            break;
        }
        session
            .step_agent(cards, &mut greedy)
            .expect("the game is not over");
    }
    assert!(session.is_over(), "the game goes to the end");
    session.to_record(cards).expect("the record writes")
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

/// 最初のプレイの行の添え字と、その指し手の番号（0から）。
fn first_play(record: &Record) -> (usize, usize) {
    let rows = move_rows(record);
    let play = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let step = rows
        .iter()
        .position(|&index| index == play)
        .expect("the play's step");
    (play, step)
}

/// 先頭の合法手を1つ適用する。適用できなければ `false`。
fn step_once(cards: &Cards, session: &mut Session) -> bool {
    let Some(&action) = session.game().legal_actions(cards.db()).first() else {
        return false;
    };
    session.apply(cards, action)
}

/// 記録を再生した盤面が、履歴の各手の盤面と一致するか確かめる。
fn assert_replays_like_the_session(cards: &Cards, session: &Session, record: &Record) {
    // 書き出して読み直した記録で確かめる。
    // 書き手の出力は文法を通り、書き直すと同じ文になる。
    let text = write_record(record);
    let read = parse_record(&text).expect("the written record parses");
    assert_eq!(write_record(&read), text, "the record writes back the same");
    let replayed = replay(cards.db(), &read).expect("the record replays");
    assert!(replayed.agrees(), "the record replays to its own hashes");
    assert_eq!(replayed.games.len(), session.len(), "one board per step");
    for (index, game) in replayed.games.iter().enumerate() {
        assert_eq!(
            game.state_hash(),
            session.step(index).expect("a step").game.state_hash(),
            "the board of step {index}"
        );
    }
}

#[test]
fn resuming_at_a_step_reproduces_the_board_and_drops_the_later_history() {
    let cards = common::test_cards();
    let (record, step) = played(&cards);
    let replayed = replay(cards.db(), &record).expect("the record replays");
    let acting = replayed.games[step]
        .deciding_seat()
        .expect("the chosen step is in play");

    let mut session = Session::default();
    session
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect("the record can be continued");
    assert_eq!(
        session.game().state_hash(),
        replayed.games[step].state_hash(),
        "the board is the record's board at the step"
    );
    assert_eq!(session.len(), step + 1, "the later history is dropped");
    assert_eq!(session.current(), step, "the step is on screen");
    assert_eq!(
        session.human_seats(),
        [acting == Seat::First, acting == Seat::Second],
        "the seat that acts at the step becomes human"
    );
    assert!(
        !session.can_advance(),
        "the continued game waits for a new random seed"
    );
    assert!(
        !session.apply(&cards, Action::EndTurn),
        "no move before the new seed"
    );

    // 新しい乱数を受け取ってから指す。
    assert!(session.resume(7));
    assert!(session.can_advance());
    let action = cards
        .interaction(&session)
        .actions(cardsim_app::Labels::JA)
        .first()
        .expect("a legal action")
        .action;
    assert!(session.apply(&cards, action));
    let continued = session
        .to_record(&cards)
        .expect("the continued game is recordable");
    assert_eq!(action_count(&continued), step + 1);
    assert!(continued.from.is_some(), "the branch keeps its parent");
    assert!(
        !write_record(&continued).contains("reseed"),
        "no reseed row is written"
    );
    assert_replays_like_the_session(&cards, &session, &continued);
}

#[test]
fn the_named_seats_decide_who_is_human() {
    let cards = common::test_cards();
    let (record, step) = played(&cards);
    let mut session = Session::default();
    session
        .resume_from(
            &cards,
            &record,
            &resume(step, Some([false, true]), "greedy"),
        )
        .expect("the record can be continued");
    assert_eq!(session.human_seats(), [false, true]);
    let players = &session.setup().expect("a header").players;
    assert_eq!(players[Seat::First.index()].agent.kind, "greedy");
    assert_eq!(players[Seat::Second.index()].agent.kind, "human");
}

#[test]
fn the_opponent_hand_stays_face_down_after_resuming() {
    let cards = common::test_cards();
    let (record, step) = played(&cards);
    let mut session = Session::default();
    session
        .resume_from(
            &cards,
            &record,
            &resume(step, Some([true, false]), "random"),
        )
        .expect("the record can be continued");
    assert_eq!(
        session.visibility(false),
        Visibility {
            hand_face_up: [true, false]
        }
    );
    let board = cards.board(&session, session.visibility(false));
    assert!(
        board
            .seat(Seat::Second)
            .hand
            .iter()
            .all(|card| matches!(card, HandView::Hidden)),
        "the opponent's hand is face down"
    );
    let open = cards.board(&session, session.visibility(true));
    assert!(
        open.seat(Seat::Second)
            .hand
            .iter()
            .all(|card| matches!(card, HandView::FaceUp(_))),
        "the toggle shows the opponent's hand"
    );
}

#[test]
fn a_step_outside_the_record_is_refused() {
    let cards = common::test_cards();
    let (record, _) = played(&cards);
    let mut session = Session::default();
    let error = session
        .resume_from(
            &cards,
            &record,
            &resume(action_count(&record) + 1, None, "random"),
        )
        .expect_err("the step is outside the record");
    assert!(error.contains("out of range"), "{error}");
}

#[test]
fn a_finished_game_cannot_be_continued() {
    let cards = common::test_cards();
    let record = finished(&cards);
    let mut session = Session::default();
    let error = session
        .resume_from(
            &cards,
            &record,
            &resume(action_count(&record), None, "random"),
        )
        .expect_err("the game is over");
    assert!(error.contains("already over"), "{error}");
}

#[test]
fn an_observed_record_is_refused() {
    let cards = common::test_cards();
    let (mut record, step) = played(&cards);
    record.kind = cardsim_kamo::RecordKind::Observed;
    for line in &mut record.body {
        line.children.clear();
        if let Row::Opening(opening) = &mut line.row {
            opening.hash = None;
        }
        if let Row::End(end) = &mut line.row {
            end.hash = None;
        }
    }
    record.result.value.hash = None;
    let mut session = Session::default();
    let error = session
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect_err("an observed record cannot be replayed");
    assert!(error.contains("observed only"), "{error}");
}

#[test]
fn a_record_with_unknown_cards_is_refused() {
    let cards = common::test_cards();
    let (mut record, step) = played(&cards);
    record.decks[0]
        .deck
        .cards
        .push(cardsim_record::Annotated::new(cardsim_record::CardEntry {
            id: CardId::new(999_999_999),
            count: 1,
        }));
    let mut session = Session::default();
    let error = session
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect_err("the deck has a card that is not in the card data");
    assert!(error.contains("record deck"), "{error}");
}

#[test]
fn a_replay_that_drifts_before_the_step_is_refused() {
    let cards = common::test_cards();
    let (mut record, step) = played(&cards);
    let rows = move_rows(&record);
    let end = rows
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::End(_)))
        .expect("the game has a turn end");
    let Row::End(end_row) = &mut record.body[end].row else {
        unreachable!("the row is an end");
    };
    end_row.hash = Some(Hash::new(0));
    let mut session = Session::default();
    let error = session
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect_err("the replay drifts before the step");
    assert!(error.contains("cannot be trusted"), "{error}");
}

#[test]
fn an_illegal_action_before_the_step_is_refused() {
    let cards = common::test_cards();
    let (mut record, step) = played(&cards);
    let rows = move_rows(&record);
    let before = rows[step - 1];
    let card = record.decks[0].deck.cards[0].value.id;
    // 手札の範囲の外を指すプレイにする。行動そのものが合法でなくなる。
    record.body[before].row = Row::Play(cardsim_kamo::PlayRow {
        hand: Position::Index(99),
        card: CardValue::Id(card),
    });
    let mut session = Session::default();
    let error = session
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect_err("the replay stops before the step");
    assert!(error.contains("cannot be trusted"), "{error}");
}

#[test]
fn a_divergence_at_the_step_does_not_block_the_resume() {
    let cards = common::test_cards();
    let (record, _) = played(&cards);
    let moves = move_rows(&record);
    let play = moves
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let step = moves
        .iter()
        .position(|&index| index == play)
        .expect("the play's step");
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

    // その手のカードの値が違っても、その前の盤面は再開できる。
    let mut changed_card = record.clone();
    let Row::Play(play_row) = &mut changed_card.body[play].row else {
        unreachable!("the row is a play");
    };
    play_row.card = other;
    let replayed = replay(cards.db(), &changed_card).expect("the record replays");
    assert_eq!(replayed.first_card_mismatch, Some(step));
    let mut session = Session::default();
    session
        .resume_from(&cards, &changed_card, &resume(step, None, "random"))
        .expect("the board before the changed move is reproducible");
    assert_eq!(
        session.game().state_hash(),
        replayed.games[step].state_hash()
    );

    // その手が合法でなくても、その前の盤面は再開できる。
    let mut stopped = record;
    stopped.body[play].row = Row::Play(cardsim_kamo::PlayRow {
        hand: Position::Index(99),
        card: actual,
    });
    let replayed = replay(cards.db(), &stopped).expect("the record replays");
    assert_eq!(replayed.stop().map(|(step, _)| step), Some(step));
    let mut session = Session::default();
    session
        .resume_from(&cards, &stopped, &resume(step, None, "random"))
        .expect("the board before the illegal move is reproducible");
    assert_eq!(
        session.game().state_hash(),
        replayed.games[step].state_hash()
    );
}

#[test]
fn the_problem_reported_is_the_first_one_before_the_board() {
    let cards = common::test_cards();
    let record = unfinished(&cards);
    let moves = cardsim_record::move_count(&record);
    let (play, step) = first_play(&record);

    // 食い違いの無い記録：開いても、どの手から再開しても知らせは無い。
    let mut opened = Session::default();
    opened
        .open(&cards, &record, "clean.kamo")
        .expect("the clean record opens");
    assert!(matches!(
        opened.notice(),
        Some(Notice::RecordOpened { problem: None, .. })
    ));
    for resume_step in [None, Some(step)] {
        let mut session = Session::default();
        session
            .resume_record(&cards, &record, "clean.kamo", resume_step, None, "random")
            .expect("the clean record resumes");
        assert!(
            matches!(
                session.notice(),
                Some(Notice::RecordResumed { problem: None, .. })
            ),
            "a clean record reports no problem at step {resume_step:?}: {:?}",
            session.notice()
        );
    }

    // 盤面が分かれた手：その手の前の盤面からは再開でき、その手までの盤面を開くと知らせる。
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
    let mut drifted = record.clone();
    let Row::Play(play_row) = &mut drifted.body[play].row else {
        unreachable!("the row is a play");
    };
    play_row.card = other;
    let mut opened = Session::default();
    opened
        .open(&cards, &drifted, "drifted.kamo")
        .expect("the drifted record opens");
    match opened.notice() {
        Some(Notice::RecordOpened {
            problem: Some(RecordProblem::CardDiffers { step: reported }),
            ..
        }) => assert_eq!(*reported, step + 1),
        other => panic!("expected the card at the play, got {other:?}"),
    }
    // 分かれた手そのものの盤面は信用できる。
    let mut before = Session::default();
    before
        .resume_record(&cards, &drifted, "drifted.kamo", Some(step), None, "random")
        .expect("the board before the drift resumes");
    assert!(matches!(
        before.notice(),
        Some(Notice::RecordResumed { problem: None, .. })
    ));
    let mut after = Session::default();
    let error = after
        .resume_record(
            &cards,
            &drifted,
            "drifted.kamo",
            Some(step + 1),
            None,
            "random",
        )
        .expect_err("the board after the drift cannot be trusted");
    assert!(error.contains("drifts from move"), "{error}");

    // 止まった記録：開くと止まった理由を知らせ、止まった手から再開できる。その先は信用しない。
    let mut stopped = record;
    stopped.body[play].row = Row::Play(cardsim_kamo::PlayRow {
        hand: Position::Index(99),
        card: actual,
    });
    let mut opened = Session::default();
    opened
        .open(&cards, &stopped, "stopped.kamo")
        .expect("the stopped record opens");
    match opened.notice() {
        Some(Notice::RecordOpened {
            problem:
                Some(RecordProblem::Illegal {
                    step: reported,
                    steps: count,
                }),
            ..
        }) => {
            assert_eq!(*reported, step + 1);
            assert_eq!(*count, moves);
        }
        other => panic!("expected the stopped move, got {other:?}"),
    }
    let mut resumed = Session::default();
    resumed
        .resume_record(&cards, &stopped, "stopped.kamo", None, None, "random")
        .expect("the stopped board resumes");
    assert!(matches!(
        resumed.notice(),
        Some(Notice::RecordResumed {
            problem: Some(RecordProblem::Illegal { step: reported, .. }),
            ..
        }) if *reported == step + 1
    ));
    let mut later = Session::default();
    let error = later
        .resume_record(
            &cards,
            &stopped,
            "stopped.kamo",
            Some(step + 1),
            None,
            "random",
        )
        .expect_err("the board after the stop cannot be trusted");
    assert!(error.contains("cannot be trusted"), "{error}");
}

#[test]
fn a_mark_mismatch_does_not_hide_a_later_drift_or_stop() {
    let cards = common::test_cards();
    let record = unfinished(&cards);
    let rows = move_rows(&record);
    let plays: Vec<usize> = rows
        .iter()
        .copied()
        .filter(|&index| matches!(record.body[index].row, Row::Play(_)))
        .collect();
    assert!(plays.len() >= 2, "the record has two plays");
    let (first, later) = (plays[0], plays[1]);
    let first_step = rows
        .iter()
        .position(|&index| index == first)
        .expect("the first play's step");
    let later_step = rows
        .iter()
        .position(|&index| index == later)
        .expect("the later play's step");
    // 知らせるのは手の番号（選択と有効化を数えない）なので、行の番号とは違うことがある。
    let later_move = move_number(&record, later_step);

    // 先の手の席の印を相手の席にして、後の手のカードを別のカードにする。
    let replayed = replay(cards.db(), &record).expect("the record replays");
    let deciding = replayed.games[first_step]
        .deciding_seat()
        .expect("the first play is in play");
    let actual = match &record.body[later].row {
        Row::Play(play) => play.card,
        _ => unreachable!("the row is a play"),
    };
    let other = record.decks[0]
        .deck
        .cards
        .iter()
        .chain(&record.decks[1].deck.cards)
        .map(|card| CardValue::Id(card.value.id))
        .find(|card| *card != actual)
        .expect("another card in the decks");
    let mut drifted = record.clone();
    drifted.body[first].mark = Some(deciding.other());
    let Row::Play(play_row) = &mut drifted.body[later].row else {
        unreachable!("the row is a play");
    };
    play_row.card = other;

    // 知らせは印より先にカードの食い違いを見る。
    let mut opened = Session::default();
    opened
        .open(&cards, &drifted, "mark-and-card.kamo")
        .expect("the record with a mark and a card mismatch opens");
    match opened.notice() {
        Some(Notice::RecordOpened {
            problem: Some(RecordProblem::CardDiffers { step: reported }),
            ..
        }) => assert_eq!(*reported, later_move),
        other => panic!("expected the card drift, got {other:?}"),
    }
    // 印の食い違いを飛ばして、後のカードの食い違いで再開を断る。
    let mut session = Session::default();
    let error = session
        .resume_record(
            &cards,
            &drifted,
            "mark-and-card.kamo",
            Some(later_step + 1),
            None,
            "random",
        )
        .expect_err("the board after the card drift cannot be trusted");
    assert!(error.contains("drifts from move"), "{error}");

    // 印の食い違いの後で再生が止まる記録でも、止まった手より後から再開しない。
    let mut stopped = record.clone();
    stopped.body[first].mark = Some(deciding.other());
    stopped.body[later].row = Row::Play(cardsim_kamo::PlayRow {
        hand: Position::Index(99),
        card: actual,
    });
    let mut opened = Session::default();
    opened
        .open(&cards, &stopped, "mark-and-stop.kamo")
        .expect("the stopped record with a mark mismatch opens");
    assert!(
        matches!(
            opened.notice(),
            Some(Notice::RecordOpened {
                problem: Some(RecordProblem::Illegal { .. }),
                ..
            })
        ),
        "the stop is reported before the mark: {:?}",
        opened.notice()
    );
    let mut session = Session::default();
    let error = session
        .resume_record(
            &cards,
            &stopped,
            "mark-and-stop.kamo",
            Some(later_step + 1),
            None,
            "random",
        )
        .expect_err("the board after the stop cannot be trusted");
    assert!(error.contains("stops at move"), "{error}");
}

#[test]
fn resuming_a_stopped_record_starts_at_the_stopped_step() {
    let cards = common::test_cards();
    let (mut record, _) = played(&cards);
    let moves = move_rows(&record);
    let play = moves
        .iter()
        .copied()
        .find(|&index| matches!(record.body[index].row, Row::Play(_)))
        .expect("the game has a play");
    let step = moves
        .iter()
        .position(|&index| index == play)
        .expect("the play's step");
    let card = match &record.body[play].row {
        Row::Play(play) => play.card,
        _ => unreachable!("the row is a play"),
    };
    // その手の位置を範囲の外にして、そこで再生が止まるようにする。
    record.body[play].row = Row::Play(cardsim_kamo::PlayRow {
        hand: Position::Index(99),
        card,
    });
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("resume-stopped");
    std::fs::create_dir_all(&directory).expect("a place to write");
    let path = directory.join("stopped.kamo");
    cardsim_app::write_file(&path, &record).expect("write the stopped record");

    // `--step` を省くと、最後の手ではなく止まった手の盤面から始まる。
    let mut session = Session::default();
    session
        .resume_file(&cards, &path, None, Some([false, false]), "random")
        .expect("the stopped board resumes");
    assert_eq!(session.current(), step, "the stopped board is on screen");
    assert_eq!(session.len(), step + 1);
    // 止まった理由は通知に残り、続ける乱数の作り直しでも消えない。
    let Some(Notice::RecordResumed {
        step: resumed,
        problem: Some(RecordProblem::Illegal { step: stopped, .. }),
        ..
    }) = session.notice()
    else {
        panic!("expected the stop reason, got {:?}", session.notice());
    };
    assert_eq!(*resumed, step);
    assert_eq!(*stopped, step + 1);
    assert!(session.resume(31), "the stopped board continues");
    assert!(
        matches!(
            session.notice(),
            Some(Notice::RecordResumed {
                problem: Some(RecordProblem::Illegal { .. }),
                ..
            })
        ),
        "the stop reason stays on the screen: {:?}",
        session.notice()
    );

    // 止まった手より後を明示したら、今までどおり断る。
    let mut later = Session::default();
    let error = later
        .resume_file(
            &cards,
            &path,
            Some(step + 1),
            Some([false, false]),
            "random",
        )
        .expect_err("the board after the stop cannot be trusted");
    assert!(error.contains("cannot be trusted"), "{error}");
    std::fs::remove_file(&path).ok();
}

#[test]
fn resuming_an_unstopped_record_without_a_step_starts_at_the_last_step() {
    let cards = common::test_cards();
    let record = unfinished(&cards);
    let last = action_count(&record);
    let replayed = replay(cards.db(), &record).expect("the record replays");
    assert_eq!(replayed.stop(), None, "the record does not stop");
    assert_eq!(replayed.games.len(), last + 1, "one board for each step");
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("resume-last");
    std::fs::create_dir_all(&directory).expect("a place to write");
    let path = directory.join("unfinished.kamo");
    cardsim_app::write_file(&path, &record).expect("write the record");

    // `step` を省いても、止まっていない記録は最後の手の盤面から始まる。
    let mut session = Session::default();
    session
        .resume_file(&cards, &path, None, Some([false, false]), "random")
        .expect("the last board resumes");
    assert_eq!(
        session.current(),
        last,
        "the last move's board is on screen"
    );
    assert_eq!(session.len(), last + 1);
    assert_eq!(
        session.game().state_hash(),
        replayed.games[last].state_hash(),
        "the board is the record's last board"
    );
    std::fs::remove_file(&path).ok();
}

#[test]
fn resuming_reports_the_annotation_mismatches() {
    let cards = common::test_cards();
    let (mut record, step) = played(&cards);
    let line = record
        .body
        .iter_mut()
        .find(|line| {
            matches!(line.row, Row::Play(_))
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
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect("the record resumes");
    match session.notice() {
        Some(Notice::RecordResumed { annotations, .. }) => {
            assert_eq!(*annotations, 1, "the wrong annotation is a notice");
        }
        other => panic!("expected a resumed notice, got {other:?}"),
    }
    // 知らせるのは手の番号（選択と有効化を数えない）なので、行の番号とは違うことがある。
    let moves = move_number(&record, step - 1);
    assert_eq!(
        cardsim_app::Labels::JA.notice(session.notice().expect("a notice")),
        format!("記録の{moves}手目から再開した（注釈が目録と違う所が1か所）（games.kamo）")
    );
}

/// 終局前に止めた対局の記録。最後の盤面から続けられる。
fn unfinished(cards: &Cards) -> Record {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    for seed in 0..40 {
        let mut session =
            Session::start(cards, setup(&sword, &dragon, seed)).expect("the decks are valid");
        let mut greedy = GreedyAgent::new(seed);
        let mut stopped = true;
        for _ in 0..30 {
            if session.is_over() || session.step_agent(cards, &mut greedy).is_none() {
                stopped = false;
                break;
            }
        }
        if stopped && !session.is_over() {
            return session.to_record(cards).expect("the record writes");
        }
    }
    panic!("no game stops before the end after 30 steps");
}

#[test]
fn continuing_at_the_last_board_needs_a_new_seed() {
    let cards = common::test_cards();
    let record = unfinished(&cards);
    let last = action_count(&record);
    let mut session = Session::default();
    session
        .resume_from(
            &cards,
            &record,
            &resume(last, Some([false, false]), "random"),
        )
        .expect("the last board can be continued");
    assert!(!session.can_advance(), "the last board waits for a seed");
    assert!(session.resume(123));
    assert!(session.can_advance());
    for _ in 0..3 {
        if session.is_over() || !step_once(&cards, &mut session) {
            break;
        }
    }
    let continued = session.to_record(&cards).expect("the record writes");
    assert_replays_like_the_session(&cards, &session, &continued);
}

#[test]
fn the_new_seed_changes_the_random_state_of_the_continuation() {
    let cards = std::sync::Arc::new(common::test_cards());
    let (record, step) = played(&cards);
    let mut first = Match::resume_record(
        cards.clone(),
        &record,
        "games.kamo",
        Some(step),
        Some([false, false]),
        AgentKind::Random,
        1,
    )
    .expect("the record resumes");
    let mut second = Match::resume_record(
        cards,
        &record,
        "games.kamo",
        Some(step),
        Some([false, false]),
        AgentKind::Random,
        2,
    )
    .expect("the record resumes");
    assert_eq!(
        first.session().game().state_hash(),
        second.session().game().state_hash()
    );
    assert_ne!(
        first
            .start_agent()
            .expect("the agent's board")
            .game()
            .state_hash_with_internals(),
        second
            .start_agent()
            .expect("the agent's board")
            .game()
            .state_hash_with_internals(),
        "a different seed makes a different random state"
    );
}

#[test]
fn going_back_in_a_played_game_starts_a_new_random_stream() {
    let cards = common::test_cards();
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let mut session =
        Session::start(&cards, setup(&sword, &dragon, 42)).expect("the decks are valid");
    let mut greedy = GreedyAgent::new(3);
    for _ in 0..30 {
        if session.is_over() || session.step_agent(&cards, &mut greedy).is_none() {
            break;
        }
    }
    let last = session.len() - 1;
    assert!(session.goto(last / 2));
    let before = session.len();
    assert!(session.resume(99));
    assert_eq!(session.len(), last / 2 + 1);
    assert!(session.len() < before);
    assert_eq!(
        session.step(last / 2).expect("the step").next_seed,
        Some(99)
    );
    while !session.is_over() && session.len() < last + 1 {
        if !step_once(&cards, &mut session) {
            break;
        }
    }
    let record = session.to_record(&cards).expect("the record writes");
    assert_replays_like_the_session(&cards, &session, &record);
    assert!(record.from.is_none(), "a game in the screen has no parent");
}

#[test]
fn the_game_seed_of_a_record_is_not_restored() {
    let cards = common::test_cards();
    let (record, step) = played(&cards);
    let mut session = Session::default();
    session
        .resume_from(&cards, &record, &resume(step, None, "random"))
        .expect("the record resumes");
    assert_eq!(
        session.setup().expect("a header").seed,
        None,
        "the record has no game seed"
    );
    assert!(session.resume(12), "the record continues");
    assert_eq!(
        session.seed(),
        Some(12),
        "the seed shown is the one the continued game draws from"
    );
    assert_eq!(
        session.setup().expect("a header").seed,
        None,
        "the starting seed is not rewritten by the branch"
    );
    if step > 0 {
        session.goto(step - 1);
        assert_eq!(
            session.seed(),
            None,
            "a board before the branch has no seed in a record"
        );
        session.goto(step);
        assert_eq!(session.seed(), Some(12), "the branch board has its seed");
    }
}
