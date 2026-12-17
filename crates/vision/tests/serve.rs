//! `serve` の流れ。文字列の入力と合成した小さなフレームで回す（撮影は読まない）。
//!
//! 時計と偽物はテストが進める。テストは合図と、書き出しに行が出ることだけを待つ。

mod common;

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cardsim_nerve::{Artifact, Event, Scene, SceneState, Status};
use cardsim_vision::serve::{
    Capture, CaptureError, Captured, Clock, EyeStage, Frame, Reader, ServeConfig, SessionSource,
    Stage, StageObservation, serve,
};

use common::*;

/// 読み始める前に、成果物の確認で panic する読み手。
struct PanickingArtifactsReader;

impl Reader for PanickingArtifactsReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        panic!("the artifact list panicked");
    }

    fn read(&mut self, _frame: &Frame) -> Result<cardsim_nerve::Reading, String> {
        Ok(reading(1))
    }
}

/// 1枚目の読みで panic し、2枚目からは読める読み手。
struct PanickingReader {
    reads: usize,
    signals: Arc<Signals>,
}

impl Reader for PanickingReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        Vec::new()
    }

    fn read(&mut self, _frame: &Frame) -> Result<cardsim_nerve::Reading, String> {
        self.reads += 1;
        assert!(self.reads != 1, "the reader panicked on the first frame");
        self.signals.push(Signal::ReadFinished(self.reads));
        Ok(reading(self.reads))
    }
}

/// 最初の1枚で panic する撮影の元。呼ばれた回数を数える。
struct PanickingCapture {
    calls: Arc<AtomicUsize>,
}

impl Capture for PanickingCapture {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        self.calls.fetch_add(1, Ordering::AcqRel);
        panic!("the capture panicked on the first frame");
    }
}

/// 命令を記録する撮影の元。1枚も撮らずに元が尽きる。
struct RecordingCapture {
    selected: Arc<Mutex<Vec<String>>>,
    intervals: Arc<Mutex<Vec<u64>>>,
}

impl Capture for RecordingCapture {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        Err(CaptureError::End)
    }

    fn set_interval(&mut self, ms: u64) {
        self.intervals.lock().expect("the interval lock").push(ms);
    }

    fn select_window(&mut self, title: &str) {
        self.selected
            .lock()
            .expect("the title lock")
            .push(title.to_string());
    }
}

/// 撮り方をテストが切り替えられる撮影の元。`screen_copied` の状態の出し方を見る。
struct ToggleCopied {
    inner: ScriptedCapture,
    copied: Arc<AtomicBool>,
}

impl Capture for ToggleCopied {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        let mut captured = self.inner.next()?;
        captured.screen_copied = self.copied.load(Ordering::Acquire);
        Ok(captured)
    }

    fn one_by_one(&self) -> bool {
        self.inner.one_by_one()
    }

    fn set_halt(&mut self, halt: Arc<AtomicBool>) {
        self.inner.set_halt(halt);
    }
}

/// 決めた順に結果を返す撮影の元。撮れなかった後の撮り直しを見る。
struct RecoveringCapture {
    results: std::vec::IntoIter<Result<Frame, CaptureError>>,
    signals: Arc<Signals>,
}

impl Capture for RecoveringCapture {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        self.signals.push(Signal::CaptureIdle);
        match self.results.next() {
            Some(Ok(frame)) => {
                self.signals.push(Signal::Captured(frame.time_ms));
                Ok(Captured {
                    frame,
                    screen_copied: false,
                })
            }
            Some(Err(error)) => Err(error),
            None => Err(CaptureError::End),
        }
    }
}

/// 撮る間隔・生きている印の間隔・セッションの容量の既定。
#[test]
fn the_default_intervals_and_the_session_capacity_are_the_promised_values() {
    let config = ServeConfig::default();
    assert_eq!(config.interval_ms, 250);
    assert_eq!(config.heartbeat_ms, 1_000);
    assert_eq!(config.session_capacity, 10 * 1024 * 1024 * 1024);
}

/// 最初の1行は、命令を読む前の握手。
#[test]
fn the_first_line_is_the_handshake() {
    let (tx, input) = pipe();
    drop(tx);
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, _steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        reader_factory(signals),
        clock,
        ServeConfig::default(),
    );
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    assert!(!lines.is_empty());
    assert_eq!(lines[0].envelope.seq, 0);
    let Event::Handshake(handshake) = &lines[0].event else {
        panic!("the first line is {:?}", lines[0].event);
    };
    assert_eq!(handshake.protocol, cardsim_nerve::PROTOCOL_VERSION);
    assert!(!handshake.build.is_empty());
}

/// 書き出しを止めたまま `quit` でも標準入力の終わりでも、待っている読みを書き切る。
#[test]
fn quit_and_the_end_of_the_input_write_the_waiting_reading() {
    for quit in [true, false] {
        let (tx, input) = pipe();
        let output = Buffer::new();
        let log = Buffer::new();
        let signals = Signals::new();
        let clock = ManualClock::new();
        let gate = gate();
        // 1枚ずつ読む元にして、4枚とも読み終えさせる（選ばれたフレームを落とさない）。
        let (capture, steps) = ScriptedCapture::new(true, signals.clone());
        let output_sink = Sink::gated(output.clone(), gate.clone());
        let log_sink = Sink::new(log.clone(), None);
        let reader_signals = signals.clone();
        let served = std::thread::spawn(move || {
            let config = base_config();
            let stage = test_stage(&config);
            serve(
                Box::new(BufReader::new(input)),
                Box::new(output_sink),
                Box::new(log_sink),
                Box::new(capture),
                stage,
                reader_factory(reader_signals),
                clock,
                config,
            );
        });
        tx.send(b"0 0 start\n".to_vec()).expect("the start command");
        for i in 0..4 {
            let value = u8::try_from(i).expect("a small index") * 50 + 10;
            let time_ms = u64::try_from(i).expect("a small index") * 100;
            steps
                .send(CaptureStep::Frame(frame(value, time_ms)))
                .expect("the frame step");
            assert!(
                signals.wait_for(GUARD, |seen| {
                    seen.iter()
                        .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                        .count()
                        > i
                }),
                "the frame {i} is read"
            );
        }
        // 4枚目の読みがキューに入る（前の読みが3回捨てられる）まで待ってから終わりを送る。
        assert!(
            log.wait_text(GUARD, |text| {
                text.matches("dropped a waiting reading").count() == 3
            }),
            "the readings are replaced while the writer is stopped: {}",
            log.text()
        );
        drop(steps);
        if quit {
            tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
        }
        drop(tx);
        // 書き出しを許す。待っていた読みが終わりに書かれる。
        open_gate(&gate);
        served.join().expect("serve returns without a panic");
        let lines = output.lines();
        let readings = readings(&lines);
        assert_eq!(
            readings.len(),
            1,
            "the waiting reading is written at the end (quit={quit})"
        );
        assert_eq!(
            readings[0].hud.my_life,
            Some(4),
            "the latest reading is the one that was written"
        );
    }
}

/// 書き出しが閉じた後は、待っているフレームを読み始めない。
#[test]
fn a_closed_output_does_not_start_a_waiting_reading() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let fail_gate = gate();
    // 画面コピーの状態を、読みの前の2回目の書き込みとして出す。
    let (mut capture, steps) = ScriptedCapture::new(false, signals.clone());
    capture.copied = true;
    // 握手だけを書かせ、2回目の書き込み（画面コピーの状態）を fail_gate の解放まで待たせる。
    let output_sink = Sink::failing_after_gate(output.clone(), 1, fail_gate.clone());
    let log_sink = Sink::new(log.clone(), None);
    let reader_signals = signals.clone();
    let reader_gate_for = reader_gate.clone();
    let served = std::thread::spawn(move || {
        let config = base_config();
        let stage = test_stage(&config);
        serve(
            Box::new(BufReader::new(input)),
            Box::new(output_sink),
            Box::new(log_sink),
            Box::new(capture),
            stage,
            gated_reader_factory(reader_signals, reader_gate_for),
            clock,
            config,
        );
    });
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the first frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the reader starts the first frame"
    );
    // 読み手が詰まっている間に、次のフレームを撮って元を尽きさせる。
    steps
        .send(CaptureStep::Frame(frame(60, 100)))
        .expect("the second frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 2
        }),
        "the source is captured while the reader is stopped"
    );
    steps.send(CaptureStep::End).expect("the end step");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::SourceEnded))
        }),
        "the source ends while the reader is stopped"
    );
    // 書き出しを閉じる（2回目の書き込みを失敗させる）。
    open_gate(&fail_gate);
    assert!(
        log.wait_text(GUARD, |text| text.contains("the output closed")),
        "the output closed"
    );
    // 読み手を解放する。読み終えた1枚は書き出せないので捨て、待っているフレームは読み始めない。
    open_gate(&reader_gate);
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let started = signals_seen(&signals, |signal| matches!(signal, Signal::ReadStarted(_)));
    assert_eq!(started, 1, "no reading starts after the output closed");
}

/// 読み手が詰まっている間は印の時刻が進まず、読み終えて空いたら進む。時刻は戻らない。
#[test]
fn the_processed_time_waits_for_the_reader() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        gated_reader_factory(signals.clone(), reader_gate.clone()),
        clock.clone(),
        ServeConfig {
            heartbeat_ms: 10,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    // 1枚目だけが変わり、残りは同じ絵（変化なし）。フレームの時刻は0・1000・3000ミリ秒にする。
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the first frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the reader starts the first frame"
    );
    // 読み手が詰まっている間の印は、処理したフレームの時刻を持たない。
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| { !heartbeat_values(lines).is_empty() }),
        "a beat is written while the reader is stopped"
    );
    assert_eq!(
        heartbeat_values(&output.lines()).last(),
        Some(&None),
        "the beat moved while the reader was stopped"
    );
    // 読み手が詰まっている間の変化の無いフレームは、処理したと数えない。
    steps
        .send(CaptureStep::Frame(frame(10, 1_000)))
        .expect("the unchanged frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::CaptureIdle))
                .count()
                >= 3
        }),
        "the unchanged frame is processed while the reader is stopped"
    );
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| heartbeat_values(lines).len() >= 2),
        "the second beat is written"
    );
    assert_eq!(
        heartbeat_values(&output.lines()).last(),
        Some(&None),
        "the unchanged frame did not move the beat while the reader was stopped"
    );
    // 読み手を解放する。以降の変化の無いフレームは、読み手が空いているので処理したと数える。
    open_gate(&reader_gate);
    assert!(
        output.wait_lines(GUARD, |lines| !readings(lines).is_empty()),
        "the stopped reading is written after it is released"
    );
    steps
        .send(CaptureStep::Frame(frame(10, 3_000)))
        .expect("the last unchanged frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::CaptureIdle))
                .count()
                >= 4
        }),
        "the free reader counts the unchanged frame"
    );
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| {
            heartbeat_values(lines).last() == Some(&Some(3_000))
        }),
        "the beat moves after the reader is free"
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let values: Vec<u64> = heartbeat_values(&lines).into_iter().flatten().collect();
    assert!(!values.is_empty());
    assert!(
        values.windows(2).all(|pair| pair[0] <= pair[1]),
        "the beat went backwards: {values:?}"
    );
    assert_eq!(
        heartbeat_values(&lines).last(),
        Some(&Some(3_000)),
        "the beat carries the last processed frame"
    );
}

/// 読み手が詰まっている間も、撮れたフレームの時刻は進む。処理の時刻は進まない。
#[test]
fn the_captured_time_advances_while_the_reader_is_stopped() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        gated_reader_factory(signals.clone(), reader_gate.clone()),
        clock.clone(),
        ServeConfig {
            heartbeat_ms: 10,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the first frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the reader starts the first frame"
    );
    // 読み手が詰まっている間でも、撮れたフレームの時刻は載る。処理の時刻はまだ無い。
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| !heartbeat_values(lines).is_empty()),
        "a beat is written while the reader is stopped"
    );
    let first = output.lines();
    assert_eq!(
        captured_values(&first).last(),
        Some(&Some(0)),
        "the first frame is captured"
    );
    assert_eq!(
        heartbeat_values(&first).last(),
        Some(&None),
        "no frame is processed yet"
    );
    // 読み手が詰まったまま、変化の無い2枚目を撮る。
    steps
        .send(CaptureStep::Frame(frame(10, 1_000)))
        .expect("the unchanged frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::CaptureIdle))
                .count()
                >= 3
        }),
        "the unchanged frame is captured while the reader is stopped"
    );
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| captured_values(lines).len() >= 2),
        "the second beat is written"
    );
    let second = output.lines();
    assert_eq!(
        captured_values(&second).last(),
        Some(&Some(1_000)),
        "the captured time advances while the reader is stopped"
    );
    assert_eq!(
        heartbeat_values(&second).last(),
        Some(&None),
        "the processed time stays while the reader is stopped"
    );
    open_gate(&reader_gate);
    assert!(
        output.wait_lines(GUARD, |lines| !readings(lines).is_empty()),
        "the stopped reading is written after it is released"
    );
    // 読み手が空いたので、忙しい間に撮った変化の無いフレームの時刻まで処理が追いつく。
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| {
            let processed = heartbeat_values(lines).last().copied().flatten();
            let captured = captured_values(lines).last().copied().flatten();
            processed == Some(1_000) && captured == Some(1_000)
        }),
        "the processed time catches up to the captured time after the reader finishes: {:?}",
        output.lines()
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let values: Vec<u64> = captured_values(&lines).into_iter().flatten().collect();
    assert!(
        values.windows(2).all(|pair| pair[0] <= pair[1]),
        "the captured time went backwards: {values:?}"
    );
}

/// `stop` は待っているフレームを捨て、読んでいる1枚は読み終える。捨てたフレームも扱い終えた時刻として印に載る。
#[test]
fn stop_drops_the_waiting_frames_and_catches_the_processed_time_up() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        gated_reader_factory(signals.clone(), reader_gate.clone()),
        clock.clone(),
        ServeConfig {
            heartbeat_ms: 10,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the first frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the reader starts the first frame"
    );
    // 読み手が詰まったまま、選ばれたフレームを2枚積む。2枚目が待ちとして残る。
    steps
        .send(CaptureStep::Frame(frame(60, 1_000)))
        .expect("the second frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::Captured(1_000)))
        }),
        "the second frame is captured"
    );
    steps
        .send(CaptureStep::Frame(frame(120, 2_000)))
        .expect("the third frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::Captured(2_000)))
        }),
        "the third frame is captured"
    );
    // 3枚目を処理し終えて次の1枚の待ちに入るまで待つ。この前に stop が効くと、捨てるのが3枚目になる。
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::CaptureIdle))
                .count()
                >= 4
        }),
        "the capture waits for the next frame"
    );
    let notices = clock.notices();
    tx.send(b"0 0 stop\n".to_vec()).expect("the stop command");
    // stop が撮影のスレッドの命令のキューに載るまで待つ。次に送るフレームは先に処理され、stop はその次の周の先頭で読まれる。
    assert!(
        clock.wait_for_notices(notices + 1, GUARD),
        "the stop reaches the capture commands"
    );
    // 撮影のスレッドは次の1枚を待っている間は命令を読まないので、もう1枚送っておく。待っていたフレームは stop が捨てる。
    steps
        .send(CaptureStep::Frame(frame(180, 3_000)))
        .expect("the frame that lets the loop read the stop");
    // stop の後に始め直す。命令の周を終えて次に撮りに行けば、stop は効いている。
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::CaptureIdle))
                .count()
                >= 5
        }),
        "the stop is applied and the capture starts again"
    );
    // stop が捨てたフレームの時刻は、処理し終えた時刻として印に載る。
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| {
            heartbeat_values(lines).last() == Some(&Some(3_000))
                && captured_values(lines).last() == Some(&Some(3_000))
        }),
        "the frame dropped by stop is handled: {:?}",
        output.lines()
    );
    open_gate(&reader_gate);
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let started = signals_seen(&signals, |signal| matches!(signal, Signal::ReadStarted(_)));
    let finished = signals_seen(&signals, |signal| matches!(signal, Signal::ReadFinished(_)));
    assert_eq!(started, 1, "stop does not start the waiting frames");
    assert_eq!(finished, 1, "the frame being read finishes");
}

/// 書き出しの誤りは panic せず、標準入力を開いたままでも serve が終わる。
#[test]
fn a_closed_output_ends_serve_with_the_input_open() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    // 握手の書き込みで失敗する。
    let output_sink = Sink::new(output.clone(), Some(0));
    let log_sink = Sink::new(log.clone(), None);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let served = std::thread::spawn(move || {
        let config = base_config();
        let stage = test_stage(&config);
        serve(
            Box::new(BufReader::new(input)),
            Box::new(output_sink),
            Box::new(log_sink),
            Box::new(capture),
            stage,
            reader_factory(signals),
            clock,
            config,
        );
        let _ = done_tx.send(());
    });
    // 標準入力は開いたまま（送り手を落とさず、quit も送らない）。それでも serve は返る。
    assert!(
        done_rx.recv_timeout(GUARD).is_ok(),
        "serve returns after the output closed while the input stays open"
    );
    served.join().expect("serve returns without a panic");
    assert!(output.bytes().is_empty());
    let text = log.text();
    assert!(text.contains("the output closed"), "{text}");
    // 入力のスレッドを終わらせる。serve はもう返っている。
    drop(tx);
    drop(steps);
}

/// 読みは1件だけ持ち、新しい読みが来たら古いものを捨てる。印と状態は捨てない。
#[test]
fn only_the_latest_reading_is_written() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let gate = gate();
    let (mut capture, steps) = ScriptedCapture::new(true, signals.clone());
    // 画面コピーの状態も、書き出しが詰まっている間に出す。
    capture.copied = true;
    let log_sink = Sink::new(log.clone(), None);
    let output_sink = Sink::gated(output.clone(), gate.clone());
    let reader_signals = signals.clone();
    let clock_for_serve = clock.clone();
    let served = std::thread::spawn(move || {
        let config = base_config();
        let stage = test_stage(&config);
        serve(
            Box::new(BufReader::new(input)),
            Box::new(output_sink),
            Box::new(log_sink),
            Box::new(capture),
            stage,
            reader_factory(reader_signals),
            clock_for_serve,
            config,
        );
    });
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    for i in 0..20u64 {
        let value = u8::try_from(i % 5).expect("a small index") * 50 + 10;
        steps
            .send(CaptureStep::Frame(frame(value, i * 100)))
            .expect("the frame step");
        assert!(
            signals.wait_for(GUARD, |seen| {
                seen.iter()
                    .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                    .count()
                    > usize::try_from(i).expect("a small index")
            }),
            "the frame {i} is read"
        );
    }
    // 詰まっている間も、キューの読みは1件を超えない。新しい読みを入れるときに古い読みを捨てる。
    assert!(
        log.wait_text(GUARD, |text| {
            text.matches("dropped a waiting reading").count() == 19
        }),
        "the readings were replaced while the writer was blocked: {}",
        log.text()
    );
    // 印も、読みが待っている間にキューに載り、捨てられない。
    assert!(
        clock.wait_for_entries(1, GUARD),
        "the first beat waits for the interval"
    );
    let entries = clock.wait_entries();
    clock.advance(10);
    assert!(
        clock.wait_for_entries(entries + 1, GUARD),
        "the beat is posted before the writer is released"
    );
    // 書き出しを許す。待っていた読みは最新の1枚だけが書かれる。
    open_gate(&gate);
    steps.send(CaptureStep::End).expect("the end step");
    drop(steps);
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let readings = readings(&lines);
    assert_eq!(readings.len(), 1, "only the latest reading is written");
    assert_eq!(readings[0].hud.my_life, Some(20));
    // 読み以外は捨てない。画面コピーの状態は出る。
    assert!(
        statuses(&lines)
            .iter()
            .any(|status| matches!(status, Status::ScreenCopied)),
        "{lines:?}"
    );
    // 印は読みと一緒にキューに載っていた。
    // 読みより後に書かれ、捨てられていない。
    // 印の時刻は heartbeat の約束（the_heartbeat_advances_on_frames_without_changes）が見る。
    let beats = heartbeat_values(&lines);
    assert_eq!(beats.len(), 1, "the beat is written: {lines:?}");
    let reading_at = lines
        .iter()
        .position(|line| matches!(line.event, Event::Reading(_)))
        .expect("the reading is written");
    let beat_at = lines
        .iter()
        .position(|line| matches!(line.event, Event::Heartbeat(_)))
        .expect("the beat is written");
    assert!(
        reading_at < beat_at,
        "the beat was waiting behind the reading: {lines:?}"
    );
    let last_seq = lines
        .iter()
        .map(|line| line.envelope.seq)
        .max()
        .unwrap_or(0);
    let missing = last_seq + 1 - lines.len() as u64;
    assert_eq!(missing, 19, "the dropped readings used sequence numbers");
}

/// 生きている印は設定の間隔で出て、変化の無いフレームでも時刻が進む。
#[test]
fn the_heartbeat_advances_on_frames_without_changes() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        reader_factory(signals.clone()),
        clock.clone(),
        ServeConfig {
            heartbeat_ms: 10,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    // 印は最初の間隔が来るまで出ない。印のスレッドが待ちに入ったことを確かめてから、1枚目を送る。
    assert!(
        clock.wait_for_entries(1, GUARD),
        "the heartbeat waits for the interval"
    );
    // 1枚目を読み終えさせてから、変化の無いフレームを続ける。読み手は空いている。
    steps
        .send(CaptureStep::Frame(frame(7, 0)))
        .expect("the first frame");
    assert!(
        output.wait_lines(GUARD, |lines| !readings(lines).is_empty()),
        "the first frame is read"
    );
    assert!(
        heartbeat_values(&output.lines()).is_empty(),
        "no beat before the interval: {:?}",
        output.lines()
    );
    for i in 1..30u64 {
        steps
            .send(CaptureStep::Frame(frame(7, i * 10)))
            .expect("the unchanged frame");
    }
    steps.send(CaptureStep::End).expect("the end step");
    drop(steps);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::SourceEnded))
        }),
        "the source ends"
    );
    // 間隔の1ミリ秒前でも印は出ず、間隔で1つだけ出る。
    clock.advance(9);
    assert!(
        heartbeat_values(&output.lines()).is_empty(),
        "no beat one millisecond before the interval: {:?}",
        output.lines()
    );
    clock.advance(1);
    assert!(
        output.wait_lines(GUARD, |lines| heartbeat_values(lines).len() == 1),
        "one beat at the interval"
    );
    assert_eq!(
        heartbeat_values(&output.lines()),
        [Some(290)],
        "the beat carries the last frame's time"
    );
    // 次の間隔で2つ目が出る。
    clock.advance(10);
    assert!(
        output.wait_lines(GUARD, |lines| heartbeat_values(lines).len() == 2),
        "the second beat is at the next interval"
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let beats = heartbeat_values(&lines);
    assert_eq!(beats, [Some(290), Some(290)], "{beats:?}");
    let values: Vec<u64> = beats.iter().flatten().copied().collect();
    assert!(
        values.windows(2).all(|pair| pair[0] <= pair[1]),
        "{values:?}"
    );
}

/// 読み落としたフレームがあれば、状態 `reading_aborted` を1回出す。
#[test]
fn skipped_frames_emit_reading_aborted_once() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log.clone(),
        Box::new(capture),
        gated_reader_factory(signals.clone(), reader_gate.clone()),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 100)))
        .expect("the first frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the reader starts the first frame"
    );
    // 読んでいる間に2枚選ばせ、最後の1枚だけを次に読ませる。
    steps
        .send(CaptureStep::Frame(frame(60, 200)))
        .expect("the skipped frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 2
        }),
        "the skipped frame is captured"
    );
    steps
        .send(CaptureStep::Frame(frame(110, 300)))
        .expect("the last selected frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 3
        }),
        "the last selected frame is captured"
    );
    steps.send(CaptureStep::End).expect("the end step");
    drop(steps);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::SourceEnded))
        }),
        "the source ends"
    );
    open_gate(&reader_gate);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                .count()
                >= 2
        }),
        "the first and last selected frames are read"
    );
    assert!(
        output.wait_lines(GUARD, |lines| {
            statuses(lines)
                .iter()
                .any(|status| matches!(status, Status::ReadingAborted))
                && readings(lines)
                    .last()
                    .is_some_and(|reading| reading.hud.my_life == Some(2))
        }),
        "the last selected reading is written: {:?}",
        output.lines()
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let aborted = statuses(&lines)
        .iter()
        .filter(|status| matches!(status, Status::ReadingAborted))
        .count();
    assert_eq!(aborted, 1, "{lines:?}");
    assert!(
        readings(&lines)
            .last()
            .is_some_and(|reading| reading.hud.my_life == Some(2)),
        "the last selected reading is written: {lines:?}"
    );
}

/// 成果物が無ければ握手の後に状態を1回出し、読みは続ける。
#[test]
fn missing_artifacts_are_reported_once_after_the_handshake_and_reading_continues() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let missing = vec![Artifact::Catalog, Artifact::Index, Artifact::Digits];
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        missing_reader_factory(signals.clone(), missing),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the frame step");
    assert!(
        output.wait_lines(GUARD, |lines| {
            !readings(lines).is_empty()
                && statuses(lines)
                    .iter()
                    .filter(|status| matches!(status, Status::MissingArtifacts { .. }))
                    .count()
                    == 1
        }),
        "the reading continues after the missing artifacts: {:?}",
        output.lines()
    );
    steps.send(CaptureStep::End).expect("the end step");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    assert!(matches!(&lines[0].event, Event::Handshake(_)));
    let missing = statuses(&lines)
        .into_iter()
        .find_map(|status| match status {
            Status::MissingArtifacts { missing } => Some(missing.clone()),
            _ => None,
        })
        .expect("the missing artifacts are reported");
    assert_eq!(
        missing,
        vec![Artifact::Catalog, Artifact::Index, Artifact::Digits]
    );
    assert_eq!(
        statuses(&lines)
            .iter()
            .filter(|status| matches!(status, Status::MissingArtifacts { .. }))
            .count(),
        1,
        "the missing artifacts are reported once: {lines:?}"
    );
    assert!(
        !readings(&lines).is_empty(),
        "the reading continues after the missing artifacts: {lines:?}"
    );
}

/// 成果物の確認で読み手が panic しても、エラーの行になって読みは続く。
#[test]
fn a_panicking_artifact_list_becomes_an_error_line() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        Box::new(|| Box::new(PanickingArtifactsReader) as Box<dyn Reader>),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the frame step");
    assert!(
        output.wait_lines(GUARD, |lines| !readings(lines).is_empty()),
        "the reading continues after the panicking artifact list"
    );
    drop(steps);
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let messages: Vec<&str> = lines
        .iter()
        .filter_map(|line| match &line.event {
            Event::Error(error) => Some(error.message.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        messages.iter().any(|message| message.contains("panicked")),
        "the panic became an error line: {messages:?}"
    );
    assert!(
        !readings(&lines).is_empty(),
        "the reading continues after the panic: {lines:?}"
    );
}

/// 読み手が1枚目で panic しても、エラーの行にして次の1枚を読む。
#[test]
fn a_panicking_reader_becomes_an_error_line_and_the_next_frame_is_read() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let reader_signals = signals.clone();
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        Box::new(move || {
            Box::new(PanickingReader {
                reads: 0,
                signals: reader_signals,
            }) as Box<dyn Reader>
        }),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the first frame");
    assert!(
        output.wait_lines(GUARD, |lines| {
            lines.iter().any(|line| {
                matches!(&line.event, Event::Error(error) if error.message.contains("reader panicked"))
            })
        }),
        "the panic becomes an error line: {:?}",
        output.lines()
    );
    // 読み手が panic した後も、次の1枚を読む。
    steps
        .send(CaptureStep::Frame(frame(60, 100)))
        .expect("the second frame");
    assert!(
        output.wait_lines(GUARD, |lines| {
            readings(lines)
                .last()
                .is_some_and(|reading| reading.hud.my_life == Some(2))
        }),
        "the reading continues after the panic: {:?}",
        output.lines()
    );
    steps.send(CaptureStep::End).expect("the end step");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    assert!(
        readings(&lines)
            .last()
            .is_some_and(|reading| reading.hud.my_life == Some(2)),
        "the reading continues after the panic: {lines:?}"
    );
}

/// 撮影の元が panic したら、エラーの行にして撮影を止める。目は止まらない。
#[test]
fn a_panicking_capture_stops_capturing_and_keeps_the_eye_alive() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let capture = PanickingCapture {
        calls: calls.clone(),
    };
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        reader_factory(signals),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        output.wait_lines(GUARD, |lines| {
            lines.iter().any(|line| {
                matches!(&line.event, Event::Error(error) if error.message.contains("capture panicked"))
            })
        }),
        "the panic becomes an error line: {:?}",
        output.lines()
    );
    // 撮影が panic しても目は止まらない。命令に応える。
    // panic で目を終わらせてしまう実装に、終わる時間をおいてから送る（この待ちは正しさの条件ではない）。
    std::thread::sleep(Duration::from_millis(50));
    tx.send(b"0 0 start_session mode=all\n".to_vec())
        .expect("the start_session command");
    assert!(
        output.wait_lines(GUARD, |lines| {
            lines.iter().any(|line| {
                matches!(
                    &line.event,
                    Event::Error(error) if error.message.contains("no sessions directory")
                )
            })
        }),
        "the eye answers a command after the capture panicked: {:?}",
        output.lines()
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    assert_eq!(
        calls.load(Ordering::Acquire),
        1,
        "the capture is not tried again after the panic"
    );
}

/// 知らない命令は読み飛ばし、数をログに出す。
#[test]
fn unknown_commands_are_skipped_and_counted() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, _steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log.clone(),
        Box::new(capture),
        reader_factory(signals),
        clock,
        ServeConfig::default(),
    );
    tx.send(b"0 0 future_command a=1\n".to_vec())
        .expect("an unknown command");
    tx.send(b"0 0\n".to_vec()).expect("a broken command line");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let log = log.text();
    assert!(log.contains("future_command"), "{log}");
    assert!(log.contains("skipped a command line"), "{log}");
    assert!(log.contains("1 unknown command(s)"), "{log}");
}

/// `set_interval` と `select_window` は、撮影の元にそのまま渡す。
#[test]
fn set_interval_and_select_window_reach_the_capture_unchanged() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let selected = Arc::new(Mutex::new(Vec::new()));
    let intervals = Arc::new(Mutex::new(Vec::new()));
    let capture = RecordingCapture {
        selected: selected.clone(),
        intervals: intervals.clone(),
    };
    let served = start_serve(
        input,
        output,
        log,
        Box::new(capture),
        reader_factory(signals),
        clock,
        ServeConfig {
            heartbeat_ms: 60_000,
            ..base_config()
        },
    );
    tx.send(b"0 0 set_interval ms=400\n".to_vec())
        .expect("the set_interval command");
    tx.send(b"0 0 select_window title=\"Game window\"\n".to_vec())
        .expect("the select_window command");
    // 撮影の元が2つとも受け取ってから終わりを送る。命令は撮影のスレッドが後から扱う。
    assert!(
        wait_until(GUARD, || {
            intervals.lock().expect("the interval lock").len() == 2
                && selected.lock().expect("the title lock").len() == 1
        }),
        "the capture receives both commands"
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    assert_eq!(
        *intervals.lock().expect("the interval lock"),
        [250, 400],
        "the default interval and the command reach the capture"
    );
    assert_eq!(
        *selected.lock().expect("the title lock"),
        ["Game window"],
        "the title reaches the capture unchanged"
    );
}

/// 撮り方が画面コピーに切り替わったときだけ、状態 `screen_copied` を出す。
#[test]
fn the_screen_copied_status_is_reported_once_per_change() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let copied = Arc::new(AtomicBool::new(false));
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let capture = ToggleCopied {
        inner: capture,
        copied: copied.clone(),
    };
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        reader_factory(signals.clone()),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    for i in 0..5u64 {
        if i == 1 || i == 4 {
            copied.store(true, Ordering::Release);
        }
        if i == 3 {
            copied.store(false, Ordering::Release);
        }
        let value = u8::try_from(i).expect("a small index") * 50 + 10;
        steps
            .send(CaptureStep::Frame(frame(value, i * 100)))
            .expect("the frame step");
        assert!(
            signals.wait_for(GUARD, |seen| {
                seen.iter()
                    .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                    .count()
                    > usize::try_from(i).expect("a small index")
            }),
            "the frame {i} is read"
        );
        // 0枚目はそのまま。1枚目で切り替わり、2枚目は同じ理由なので出さない。
        // 3枚目で戻り、4枚目でまた切り替わるので、もう一度出す。
        let want = match i {
            0 => 0,
            1..=3 => 1,
            _ => 2,
        };
        assert!(
            output.wait_lines(GUARD, |lines| {
                statuses(lines)
                    .iter()
                    .filter(|status| matches!(status, Status::ScreenCopied))
                    .count()
                    == want
            }),
            "the screen_copied status after the frame {i}: {:?}",
            output.lines()
        );
    }
    steps.send(CaptureStep::End).expect("the end step");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let reported = statuses(&lines)
        .iter()
        .filter(|status| matches!(status, Status::ScreenCopied))
        .count();
    assert_eq!(reported, 2, "{lines:?}");
}

/// 撮れない理由は状態に写し、理由が変わったときだけ出す。次の回は撮り直す。
#[test]
fn a_capture_error_is_reported_once_and_the_next_capture_tries_again() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let capture = RecoveringCapture {
        results: vec![
            Err(CaptureError::WindowMinimized),
            Err(CaptureError::WindowMinimized),
            Ok(frame(10, 0)),
            Err(CaptureError::End),
        ]
        .into_iter(),
        signals: signals.clone(),
    };
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        reader_factory(signals.clone()),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        output.wait_lines(GUARD, |lines| !readings(lines).is_empty()),
        "the capture recovers after the error: {:?}",
        output.lines()
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let minimized = statuses(&lines)
        .iter()
        .filter(|status| matches!(status, Status::WindowMinimized))
        .count();
    assert_eq!(minimized, 1, "{lines:?}");
    assert!(
        !readings(&lines).is_empty(),
        "the capture tries again after the error: {lines:?}"
    );
}

/// テストで指定した順に判定結果を返す。
struct ScriptedStage {
    steps: std::vec::IntoIter<StageObservation>,
}

impl ScriptedStage {
    fn new(steps: Vec<StageObservation>) -> Self {
        Self {
            steps: steps.into_iter(),
        }
    }
}

impl Stage for ScriptedStage {
    fn observe(&mut self, _frame: &Frame) -> StageObservation {
        self.steps.next().expect("a planned observation")
    }
}

fn observation(scene: Scene, settled: bool) -> StageObservation {
    StageObservation {
        scene: SceneState {
            scene,
            ..SceneState::default()
        },
        settled,
        gap: false,
    }
}

/// 読み手が詰まっていても、場面の行はフレームの時刻付きですべて出る。
#[test]
fn a_scene_line_is_not_dropped_while_the_reader_is_stopped() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let reader_signals = signals.clone();
    let reader_gate_for_reader = reader_gate.clone();
    let stage = ScriptedStage::new(vec![
        observation(Scene::Battle, true),
        observation(Scene::Mulligan, false),
        observation(Scene::Result, false),
        observation(Scene::Battle, false),
    ]);
    let output_for_serve = output.clone();
    let log_for_serve = log.clone();
    let served = std::thread::spawn(move || {
        let config = base_config();
        serve(
            Box::new(BufReader::new(input)),
            Box::new(Sink::new(output_for_serve, None)),
            Box::new(Sink::new(log_for_serve, None)),
            Box::new(capture),
            Box::new(stage),
            gated_reader_factory(reader_signals, reader_gate_for_reader),
            clock,
            config,
        );
    });
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    for (value, time_ms) in [(10u8, 0u64), (40, 100), (70, 200), (100, 300)] {
        steps
            .send(CaptureStep::Frame(frame(value, time_ms)))
            .expect("the frame step");
    }
    assert!(
        output.wait_lines(GUARD, |lines| scene_lines(lines).len() == 4),
        "the scene lines are written while the reader is blocked: {:?}",
        output.lines()
    );
    assert!(
        signals.wait_for(GUARD, |seen| seen.contains(&Signal::ReadStarted(0))),
        "the reader starts the first frame"
    );
    let lines = output.lines();
    let scenes = scene_lines(&lines);
    let got: Vec<(u64, Scene)> = scenes
        .iter()
        .map(|line| match &line.event {
            Event::Scene(state) => (line.envelope.time_ms, state.scene),
            other => panic!("not a scene line: {other:?}"),
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (0, Scene::Battle),
            (100, Scene::Mulligan),
            (200, Scene::Result),
            (300, Scene::Battle),
        ]
    );
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::ReadStarted(_))),
        1,
        "the non-battle and unsettled frames are not read"
    );
    open_gate(&reader_gate);
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
}

/// 指定した判定の順に100ミリ秒ごとのフレームを流し、読み手が読んだフレームの時刻を返す。
fn read_times(steps: Vec<StageObservation>) -> Vec<u64> {
    let (tx, input) = pipe();
    let signals = Signals::new();
    let (capture, frames) = ScriptedCapture::new(true, signals.clone());
    let count = steps.len() as u64;
    let stage = ScriptedStage::new(steps);
    // 読みを待たせないよう、ゲートは初めから開けておく。
    let open = gate();
    open_gate(&open);
    let reader = gated_reader_factory(signals.clone(), open);
    let served = std::thread::spawn(move || {
        serve(
            Box::new(BufReader::new(input)),
            Box::new(Sink::new(Buffer::new(), None)),
            Box::new(Sink::new(Buffer::new(), None)),
            Box::new(capture),
            Box::new(stage),
            reader,
            ManualClock::new(),
            base_config(),
        );
    });
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    for index in 0..count {
        frames
            .send(CaptureStep::Frame(frame(10, index * 100)))
            .expect("the frame step");
    }
    // 1枚ずつ流す元では、次の1枚を待つ時に前の読みは終わっている。
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::CaptureIdle))
                .count() as u64
                > count
        }),
        "every frame is handled"
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(frames);
    drop(tx);
    served.join().expect("serve returns without a panic");
    signals
        .seen_snapshot()
        .iter()
        .filter_map(|signal| match signal {
            Signal::ReadStarted(time) => Some(*time),
            _ => None,
        })
        .collect()
}

/// 対戦中でも、落ち着いていないフレームと間隔で残すだけのフレームは読まない。
#[test]
fn only_battle_frames_with_a_settled_element_are_read() {
    let gap = StageObservation {
        gap: true,
        ..observation(Scene::Battle, false)
    };
    assert_eq!(
        read_times(vec![
            observation(Scene::Battle, false),
            gap,
            observation(Scene::Battle, true),
            observation(Scene::Battle, false),
        ]),
        [200]
    );
}

/// 対戦が見えない間に落ち着いた変化は、対戦が見えた最初のフレームで1回だけ読む。
#[test]
fn a_change_settled_out_of_sight_is_read_once_when_the_battle_returns() {
    assert_eq!(
        read_times(vec![
            observation(Scene::Unseen, true),
            observation(Scene::Mulligan, true),
            observation(Scene::Battle, false),
            observation(Scene::Battle, false),
            observation(Scene::Unseen, false),
            observation(Scene::Battle, false),
        ]),
        [200]
    );
}

/// `changes` の保存は、落ち着いたフレームに加えて、場面の行を出したフレームも残す。
#[test]
fn the_changes_session_keeps_the_frames_that_emit_a_scene_line() {
    let sessions = temporary_dir("scene-changes");
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(true, signals.clone());
    let stage = ScriptedStage::new(vec![
        observation(Scene::Battle, false),
        observation(Scene::Mulligan, false),
        observation(Scene::Mulligan, false),
        observation(Scene::Result, false),
    ]);
    let reader_signals = signals.clone();
    let sessions_for_serve = sessions.clone();
    let served = std::thread::spawn(move || {
        let config = ServeConfig {
            sessions_dir: Some(sessions_for_serve),
            max_gap_ms: 0,
            ..base_config()
        };
        serve(
            Box::new(BufReader::new(input)),
            Box::new(Sink::new(output.clone(), None)),
            Box::new(Sink::new(log.clone(), None)),
            Box::new(capture),
            Box::new(stage),
            reader_factory(reader_signals),
            clock,
            config,
        );
    });
    tx.send(b"0 0 start_session mode=changes\n".to_vec())
        .expect("the start_session command");
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    for (value, time_ms) in [(10u8, 0u64), (40, 100), (70, 200), (100, 300)] {
        steps
            .send(CaptureStep::Frame(frame(value, time_ms)))
            .expect("the frame step");
        assert!(
            wait_until(GUARD, || {
                signals_seen(&signals, |signal| match signal {
                    Signal::Captured(time) => *time == time_ms,
                    _ => false,
                }) == 1
            }),
            "the frame at {time_ms} is captured"
        );
    }
    steps.send(CaptureStep::End).expect("the end step");
    drop(steps);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::SourceEnded))
        }),
        "the source ends"
    );
    tx.send(b"0 0 stop_session\n".to_vec())
        .expect("the stop_session command");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let (dir, pngs, index) = session_files(&sessions);
    assert_eq!(pngs, 3, "the scene frames are saved: {dir:?}");
    assert_eq!(index, 3, "the index rows");
    let text = std::fs::read_to_string(dir.join("index.jsonl")).expect("the index");
    let rows: Vec<&str> = text.lines().collect();
    let reasons: Vec<&str> = rows.iter().map(|line| index_text(line, "reason")).collect();
    assert_eq!(reasons, ["scene", "scene", "scene"], "{text}");
    let times: Vec<&str> = rows
        .iter()
        .map(|line| index_text(line, "frame_ms"))
        .collect();
    assert_eq!(times, ["0", "100", "300"], "{text}");
    std::fs::remove_dir_all(&sessions).expect("the temporary directory is removed");
}

/// `EyeStage` に2×2のフレームを渡してもパニックせず、場面は `unseen` になる。
#[test]
fn a_tiny_frame_is_unseen_without_panicking() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(true, signals.clone());
    let output_for_serve = output.clone();
    let log_for_serve = log.clone();
    let served = std::thread::spawn(move || {
        let config = base_config();
        serve(
            Box::new(BufReader::new(input)),
            Box::new(Sink::new(output_for_serve, None)),
            Box::new(Sink::new(log_for_serve, None)),
            Box::new(capture),
            Box::new(EyeStage::new(None, 1, 0)),
            reader_factory(signals),
            clock,
            config,
        );
    });
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the tiny frame");
    assert!(
        output.wait_lines(GUARD, |lines| !scene_lines(lines).is_empty()),
        "the tiny frame gives a scene line: {:?}",
        output.lines()
    );
    let lines = output.lines();
    let scene = scene_lines(&lines).first().map(|line| match &line.event {
        Event::Scene(state) => state.scene,
        other => panic!("not a scene line: {other:?}"),
    });
    assert_eq!(scene, Some(Scene::Unseen));
    assert!(readings(&lines).is_empty());
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
}

/// `serve` の出力から、場面の行だけを取り出す。
fn scene_lines(lines: &[cardsim_nerve::EyeLine]) -> Vec<&cardsim_nerve::EyeLine> {
    lines
        .iter()
        .filter(|line| matches!(line.event, Event::Scene(_)))
        .collect()
}

fn temporary_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cardsim-serve-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::create_dir_all(&dir).expect("the temporary directory");
    dir
}

fn session_files(sessions: &Path) -> (PathBuf, usize, usize) {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(sessions)
        .expect("the sessions directory")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    assert_eq!(dirs.len(), 1, "one session is saved");
    let pngs = std::fs::read_dir(&dirs[0])
        .expect("the session directory")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        })
        .count();
    let index = std::fs::read_to_string(dirs[0].join("index.jsonl")).expect("the index");
    (dirs[0].clone(), pngs, index.lines().count())
}

/// `index.jsonl` の1行から欄の値を取り出す（文字列は引用符を外す）。
fn index_text<'a>(line: &'a str, name: &str) -> &'a str {
    let key = format!("\"{name}\":");
    let start = line
        .find(&key)
        .unwrap_or_else(|| panic!("the index row has {name}: {line}"))
        + key.len();
    let rest = &line[start..];
    if let Some(rest) = rest.strip_prefix('"') {
        let end = rest.find('"').expect("the index value ends");
        &rest[..end]
    } else {
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        &rest[..end]
    }
}

/// `text` が保存した時刻の形 `YYYY-MM-DDTHH:MM:SS.mmm` か。
fn is_iso_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 23
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 | 16 => *byte == b':',
            19 => *byte == b'.',
            _ => byte.is_ascii_digit(),
        })
}

/// `all` は撮ったフレームを全部、`changes` は変化の判定で選ばれたフレームだけを保存する。
///
/// `index.jsonl` の行は、撮った時刻・撮影の経過ミリ秒・パス・大きさ・理由を持つ。
#[test]
fn the_session_modes_save_the_expected_frames() {
    // 1枚目は保存され、2枚目は変わっただけ、3枚目は落ち着いて保存、以下同じ。
    let values = [10u8, 20, 20, 30, 30];
    for (mode, want, reasons, times) in [
        (
            "all",
            5usize,
            &["stable", "all", "stable", "all", "stable"][..],
            &["0", "100", "200", "300", "400"][..],
        ),
        (
            "changes",
            3usize,
            &["stable", "stable", "stable"][..],
            &["0", "200", "400"][..],
        ),
    ] {
        let sessions = temporary_dir(&format!("modes-{mode}"));
        let (tx, input) = pipe();
        let output = Buffer::new();
        let log = Buffer::new();
        let signals = Signals::new();
        let clock = ManualClock::new();
        let (capture, steps) = ScriptedCapture::new(true, signals.clone());
        let served = start_serve(
            input,
            output.clone(),
            log,
            Box::new(capture),
            reader_factory(signals.clone()),
            clock,
            ServeConfig {
                sessions_dir: Some(sessions.clone()),
                stable_frames: 1,
                max_gap_ms: 0,
                ..base_config()
            },
        );
        tx.send(format!("0 0 start_session mode={mode}\n").into_bytes())
            .expect("the start_session command");
        tx.send(b"0 0 start\n".to_vec()).expect("the start command");
        for (i, value) in values.iter().enumerate() {
            steps
                .send(CaptureStep::Frame(frame(
                    *value,
                    u64::try_from(i).expect("a small index") * 100,
                )))
                .expect("the frame step");
            assert!(
                signals.wait_for(GUARD, |seen| {
                    seen.iter()
                        .filter(|signal| matches!(signal, Signal::Captured(_)))
                        .count()
                        > i
                }),
                "the frame {i} is captured"
            );
        }
        steps.send(CaptureStep::End).expect("the end step");
        drop(steps);
        assert!(
            signals.wait_for(GUARD, |seen| {
                seen.iter()
                    .any(|signal| matches!(signal, Signal::SourceEnded))
            }),
            "the source ends"
        );
        tx.send(b"0 0 stop_session\n".to_vec())
            .expect("the stop_session command");
        tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
        drop(tx);
        served.join().expect("serve returns without a panic");
        let (dir, pngs, index) = session_files(&sessions);
        assert_eq!(pngs, want, "{mode}: {dir:?}");
        assert_eq!(index, want, "{mode}: the index rows");
        let text = std::fs::read_to_string(dir.join("index.jsonl")).expect("the index");
        let rows: Vec<&str> = text.lines().collect();
        let got: Vec<&str> = rows.iter().map(|line| index_text(line, "reason")).collect();
        assert_eq!(got, reasons, "{mode}: {text}");
        let got: Vec<&str> = rows
            .iter()
            .map(|line| index_text(line, "frame_ms"))
            .collect();
        assert_eq!(got, times, "{mode}: {text}");
        let folder = dir.to_string_lossy().replace('\\', "/");
        for line in rows {
            assert_eq!(index_text(line, "width"), "2", "{line}");
            assert_eq!(index_text(line, "height"), "2", "{line}");
            assert!(is_iso_time(index_text(line, "time")), "{line}");
            let path = index_text(line, "path");
            assert!(
                path.starts_with(&folder)
                    && Path::new(path)
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("png")),
                "{line}"
            );
        }
        std::fs::remove_dir_all(&sessions).expect("the temporary directory is removed");
    }
}

/// 容量の上限に届いたら保存を止め、状態 `session_full` を1回出す。
#[test]
fn a_full_session_stops_saving_and_reports_it() {
    let sessions = temporary_dir("full");
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let (capture, steps) = ScriptedCapture::new(true, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        reader_factory(signals.clone()),
        clock,
        ServeConfig {
            sessions_dir: Some(sessions.clone()),
            session_capacity: 120,
            ..base_config()
        },
    );
    tx.send(b"0 0 start_session mode=all\n".to_vec())
        .expect("the start_session command");
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    for (i, frame) in changing_frames(6).into_iter().enumerate() {
        steps
            .send(CaptureStep::Frame(frame))
            .expect("the frame step");
        assert!(
            signals.wait_for(GUARD, |seen| {
                seen.iter()
                    .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                    .count()
                    > i
            }),
            "the frame {i} is read"
        );
    }
    steps.send(CaptureStep::End).expect("the end step");
    drop(steps);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::SourceEnded))
        }),
        "the source ends"
    );
    tx.send(b"0 0 stop_session\n".to_vec())
        .expect("the stop_session command");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let full = statuses(&lines)
        .iter()
        .filter(|status| matches!(status, Status::SessionFull))
        .count();
    assert_eq!(full, 1, "{lines:?}");
    let (_, pngs, _) = session_files(&sessions);
    assert!((1..6).contains(&pngs), "the saving stopped, {pngs} saved");
    std::fs::remove_dir_all(&sessions).expect("the temporary directory is removed");
}

/// 保存したセッションは1枚ずつ読み終えてから次を返す。読んだ枚数は選ばれた枚数と同じ。
#[test]
fn a_saved_session_is_read_one_frame_at_a_time() {
    let dir = temporary_dir("session-source");
    for i in 0..4u8 {
        let time = format!("20260102-030405-{:03}", i * 10);
        image::RgbaImage::from_pixel(2, 2, image::Rgba([i * 60 + 10, 0, 0, 255]))
            .save(dir.join(format!("{time}.png")))
            .expect("the frame is saved");
    }
    std::fs::write(dir.join("index.jsonl"), "not read\n").expect("the index is ignored");
    let source = SessionSource::open(&dir).expect("the session opens");
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(source),
        gated_reader_factory(signals.clone(), reader_gate.clone()),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    // 1枚を読み終えるまで、次の1枚を読み始めない。
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the first frame is read"
    );
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::ReadStarted(_))),
        1,
        "the next frame does not start while the first is being read"
    );
    open_gate(&reader_gate);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                .count()
                >= 4
        }),
        "every selected frame is read"
    );
    // 最後の読みが書き出されれば、撮影と読みは終わっている。書き出しは途中の読みを捨ててよい。
    assert!(
        output.wait_lines(GUARD, |lines| {
            readings(lines)
                .last()
                .is_some_and(|reading| reading.hud.my_life == Some(4))
        }),
        "the last selected reading is written"
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    assert!(
        readings(&lines)
            .last()
            .is_some_and(|reading| reading.hud.my_life == Some(4))
    );
    assert!(
        statuses(&lines)
            .iter()
            .all(|status| !matches!(status, Status::ReadingAborted))
    );
    std::fs::remove_dir_all(&dir).expect("the temporary directory is removed");
}

/// 本物の窓と同じく、撮る間隔を時計で守り、待ちの間も終わりと命令を見る撮影の元。
/// `serve` と待ちの間の命令の組み合わせはこの偽物でだけ確かめるので、待ちは `cardsim-eye` の `WindowSource::wait` と同じ作りに保つ。
struct IntervalCapture {
    interval: Duration,
    clock: Option<Arc<dyn Clock>>,
    halt: Option<Arc<AtomicBool>>,
    wake: Option<Arc<AtomicBool>>,
    last: Option<Duration>,
    signals: Arc<Signals>,
    /// 撮るたびに変える画素の値。変化の判定で選ばれるようにする。
    value: u8,
}

impl IntervalCapture {
    fn new(signals: Arc<Signals>) -> Self {
        Self {
            interval: Duration::from_millis(1_000),
            clock: None,
            halt: None,
            wake: None,
            last: None,
            signals,
            value: 10,
        }
    }

    fn halted(&self) -> bool {
        self.halt
            .as_ref()
            .is_some_and(|halt| halt.load(Ordering::Acquire))
    }

    fn woken(&self) -> bool {
        self.wake
            .as_ref()
            .is_some_and(|wake| wake.swap(false, Ordering::AcqRel))
    }
}

impl Capture for IntervalCapture {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        let clock = self.clock.clone().expect("serve sets the clock");
        if let Some(last) = self.last {
            let deadline = last + self.interval;
            self.signals.push(Signal::WaitDeadline(
                u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX),
            ));
            loop {
                if self.halted() {
                    return Err(CaptureError::Stopped);
                }
                if self.woken() {
                    self.signals.push(Signal::WaitInterrupted);
                    return Err(CaptureError::Interrupted);
                }
                let now = clock.now();
                if now >= deadline {
                    break;
                }
                // 本物の窓と同じく、待ちを区切ってその間も終わりと命令を見る。
                clock.wait_until(deadline.min(now + Duration::from_millis(20)));
            }
        }
        let now = clock.now();
        self.last = Some(now);
        let time_ms = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
        self.signals.push(Signal::Captured(time_ms));
        let value = self.value;
        self.value = self.value.wrapping_add(50);
        Ok(Captured {
            frame: frame(value, time_ms),
            screen_copied: false,
        })
    }

    fn set_interval(&mut self, ms: u64) {
        self.interval = Duration::from_millis(ms.max(1));
    }

    fn set_halt(&mut self, halt: Arc<AtomicBool>) {
        self.halt = Some(halt);
    }

    fn set_command_wake(&mut self, wake: Arc<AtomicBool>) {
        self.wake = Some(wake);
    }

    fn set_clock(&mut self, clock: Arc<dyn Clock>) {
        self.clock = Some(clock);
    }
}

/// 撮る間隔が長くても、`quit` は撮影の待ちを起こしてすぐ返る。
#[test]
fn quit_wakes_a_long_capture_interval() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(IntervalCapture::new(signals.clone())),
        reader_factory(signals.clone()),
        clock.clone(),
        ServeConfig {
            interval_ms: 3_000,
            // 印はこのテストに関係させない。
            heartbeat_ms: 60_000,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    // 1枚目は待たずに撮る。
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 1
        }),
        "the first frame is captured"
    );
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitDeadline(3_000)))
        }),
        "the capture gets the configured interval"
    );
    // 2枚目は3000ミリ秒待つ。2999ミリ秒では撮らず、あと1ミリ秒で撮る。
    clock.advance(2_999);
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::Captured(_))),
        1,
        "the capture waits for the whole interval"
    );
    clock.advance(1);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 2
        }),
        "the second frame is captured after the interval"
    );
    let captured = signals_seen(&signals, |signal| matches!(signal, Signal::Captured(_)));
    assert!(captured >= 2, "the second frame is captured");
    assert_eq!(
        signals
            .seen_snapshot()
            .iter()
            .filter_map(|signal| match signal {
                Signal::Captured(time_ms) => Some(*time_ms),
                _ => None,
            })
            .nth(1),
        Some(3_000),
        "the second frame carries the interval's time"
    );
    // 3枚目の待ちに入ったら quit を送る。時計を進めなくても返る。
    assert!(clock.wait_for_waiters(2, GUARD), "the third wait starts");
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    assert_eq!(clock.now_ms(), 3_000, "quit did not wait for the interval");
}

/// `start` が届くまで、撮影の元は呼ばれない。
#[test]
fn nothing_is_captured_before_start() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let served = start_serve(
        input,
        output,
        log,
        Box::new(IntervalCapture::new(signals.clone())),
        reader_factory(signals.clone()),
        clock.clone(),
        ServeConfig {
            interval_ms: 1_000,
            heartbeat_ms: 60_000,
            ..base_config()
        },
    );
    // `start` を送らずに時計を進めても撮らない。
    clock.advance(10_000);
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::Captured(_))),
        0,
        "no frame is captured before start"
    );
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::ReadFinished(_))),
        0,
        "no frame is read before start"
    );
}

/// 撮る間隔の待ちの間に `stop` が届いたら、その後のフレームは撮らず、読みにも回さない。
#[test]
fn stop_during_the_interval_wait_captures_nothing() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(IntervalCapture::new(signals.clone())),
        reader_factory(signals.clone()),
        clock.clone(),
        ServeConfig {
            interval_ms: 3_000,
            heartbeat_ms: 60_000,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 1
        }),
        "the first frame is captured"
    );
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                .count()
                >= 1
        }),
        "the first frame is read"
    );
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitDeadline(3_000)))
        }),
        "the second wait starts"
    );
    tx.send(b"0 0 stop\n".to_vec()).expect("the stop command");
    // 命令を処理したことを、セッションのディレクトリが無いというエラーで見る。
    tx.send(b"0 0 start_session mode=all\n".to_vec())
        .expect("the start_session command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitInterrupted))
        }),
        "the stop interrupts the wait"
    );
    // 命令を処理した後に時計を進める。`stop` を効かせずに待ち続ける撮影なら、ここで次の1枚を撮ってしまう。
    clock.advance(3_000);
    assert!(
        output.wait_lines(GUARD, |lines| {
            lines.iter().any(|line| {
                matches!(
                    &line.event,
                    Event::Error(error) if error.message.contains("no sessions directory")
                )
            })
        }),
        "the eye handles commands after the stop: {:?}",
        output.lines()
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::Captured(_))),
        1,
        "no frame is captured after stop"
    );
    assert_eq!(
        signals_seen(&signals, |signal| matches!(signal, Signal::ReadFinished(_))),
        1,
        "no frame is read after stop"
    );
}

/// 撮る間隔の待ちの間に `set_interval` で縮めたら、古い間隔を待たずに次の1枚を撮る。
#[test]
fn set_interval_during_the_wait_starts_the_new_interval() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let served = start_serve(
        input,
        output,
        log,
        Box::new(IntervalCapture::new(signals.clone())),
        reader_factory(signals.clone()),
        clock.clone(),
        ServeConfig {
            interval_ms: 3_000,
            heartbeat_ms: 60_000,
            ..base_config()
        },
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::Captured(0)))
        }),
        "the first frame is captured"
    );
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitDeadline(3_000)))
        }),
        "the second wait starts"
    );
    // 古い間隔の途中で縮める。新しい間隔は最後の撮影から500ミリ秒なので、今の1000ミリ秒で撮れる。
    clock.advance(1_000);
    tx.send(b"0 0 set_interval ms=500\n".to_vec())
        .expect("the set_interval command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitInterrupted))
        }),
        "the set_interval interrupts the wait"
    );
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::Captured(1_000)))
        }),
        "the second frame is captured at the new interval: {:?}",
        signals.seen_snapshot()
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
}

/// `stop_session` は待っている保存を書き切ってから止める。止めた後のフレームは保存しない。
#[test]
fn stop_session_writes_the_waiting_rows_before_it_stops() {
    let sessions = temporary_dir("stop-session");
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let served = start_serve(
        input,
        output,
        log,
        Box::new(IntervalCapture::new(signals.clone())),
        reader_factory(signals.clone()),
        clock.clone(),
        ServeConfig {
            sessions_dir: Some(sessions.clone()),
            interval_ms: 200,
            heartbeat_ms: 60_000,
            ..base_config()
        },
    );
    tx.send(b"0 0 start_session mode=all\n".to_vec())
        .expect("the start_session command");
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                .count()
                >= 1
        }),
        "the first frame is saved and read"
    );
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitDeadline(200)))
        }),
        "the second wait starts"
    );
    tx.send(b"0 0 stop_session\n".to_vec())
        .expect("the stop_session command");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::WaitInterrupted))
        }),
        "the stop_session interrupts the wait"
    );
    clock.advance(200);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                .count()
                >= 2
        }),
        "the next frame is read after stop_session"
    );
    // `stop_session` はここまでに書き切っている。止めた後のフレームは保存しない。
    let (dir, pngs, index) = session_files(&sessions);
    assert_eq!(
        index, 1,
        "the waiting row is written before serve returns: {dir:?}"
    );
    assert_eq!(
        pngs, 1,
        "the frame after stop_session is not saved: {dir:?}"
    );
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    drop(tx);
    served.join().expect("serve returns without a panic");
    let (dir, pngs, index) = session_files(&sessions);
    assert_eq!((pngs, index), (1, 1), "{dir:?}");
    std::fs::remove_dir_all(&sessions).expect("the temporary directory is removed");
}

/// 撮影の元が尽きたら、選ばれて待っている最後の1枚を読み切ってから終わる。
#[test]
fn the_last_frame_is_read_after_the_source_ends() {
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let signals = Signals::new();
    let clock = ManualClock::new();
    let reader_gate = gate();
    let (capture, steps) = ScriptedCapture::new(false, signals.clone());
    let served = start_serve(
        input,
        output.clone(),
        log.clone(),
        Box::new(capture),
        gated_reader_factory(signals.clone(), reader_gate.clone()),
        clock.clone(),
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    steps
        .send(CaptureStep::Frame(frame(10, 0)))
        .expect("the first frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .any(|signal| matches!(signal, Signal::ReadStarted(_)))
        }),
        "the reader starts the first frame"
    );
    steps
        .send(CaptureStep::Frame(frame(60, 100)))
        .expect("the last frame");
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::Captured(_)))
                .count()
                >= 2
        }),
        "the last frame waits while the reader is busy"
    );
    steps.send(CaptureStep::End).expect("the end step");
    assert!(
        log.wait_text(GUARD, |text| { text.contains("the frame source ended") }),
        "the source ends while the reader is busy"
    );
    // 元が尽きた直後に終わりの指示を送る。待っている最後の1枚は読まれる。
    tx.send(b"0 0 quit\n".to_vec()).expect("the quit command");
    // serve が終わりの印を立ててから読み手を解放する。
    assert!(clock.wait_for_wake(GUARD), "serve starts the end");
    open_gate(&reader_gate);
    assert!(
        signals.wait_for(GUARD, |seen| {
            seen.iter()
                .filter(|signal| matches!(signal, Signal::ReadFinished(_)))
                .count()
                >= 2
        }),
        "the first and last frames are read"
    );
    assert!(
        output.wait_lines(GUARD, |lines| {
            readings(lines)
                .last()
                .is_some_and(|reading| reading.hud.my_life == Some(2))
        }),
        "the last frame is written after the source ends: {:?}",
        output.lines()
    );
    drop(steps);
    drop(tx);
    served.join().expect("serve returns without a panic");
    let lines = output.lines();
    let readings = readings(&lines);
    assert!(
        readings
            .last()
            .is_some_and(|reading| reading.hud.my_life == Some(2)),
        "{lines:?}"
    );
}

/// `serve` の開始を受け取り、フレームの時刻をそこからの経過で作る撮影の元。
struct TimedCapture {
    created: Duration,
    start: Option<Duration>,
    clock: Option<Arc<dyn Clock>>,
    sent: bool,
}

impl TimedCapture {
    fn new(clock: &ManualClock) -> Self {
        Self {
            created: clock.now(),
            start: None,
            clock: None,
            sent: false,
        }
    }
}

impl Capture for TimedCapture {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        if self.sent {
            return Err(CaptureError::End);
        }
        self.sent = true;
        let clock = self.clock.clone().expect("serve sets the clock");
        let start = self.start.unwrap_or(self.created);
        let time_ms =
            u64::try_from(clock.now().saturating_sub(start).as_millis()).unwrap_or(u64::MAX);
        Ok(Captured {
            frame: frame(10, time_ms),
            screen_copied: false,
        })
    }

    fn set_clock(&mut self, clock: Arc<dyn Clock>) {
        self.clock = Some(clock);
    }

    fn set_start(&mut self, start: Duration) {
        self.start = Some(start);
    }
}

/// 読んだ1枚目のフレームの時刻を覚える読み手。
struct TimeReader {
    frame_ms: Arc<Mutex<Option<u64>>>,
}

impl Reader for TimeReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        Vec::new()
    }

    fn read(&mut self, frame: &Frame) -> Result<cardsim_nerve::Reading, String> {
        *self.frame_ms.lock().expect("the time lock") = Some(frame.time_ms);
        Ok(reading(1))
    }
}

/// フレームの時刻は、撮影の元を作った時点でなく、`serve` の開始からの経過にする。
#[test]
fn a_frame_time_is_measured_from_the_serve_start() {
    let clock = ManualClock::new();
    // 撮影の元を作ってから serve を始めるまで、時計を進める。基準が食い違えばこの差が出る。
    let capture = TimedCapture::new(&clock);
    clock.advance(500);
    let (tx, input) = pipe();
    let output = Buffer::new();
    let log = Buffer::new();
    let frame_ms = Arc::new(Mutex::new(None));
    let frame_ms_for_reader = frame_ms.clone();
    let served = start_serve(
        input,
        output.clone(),
        log,
        Box::new(capture),
        Box::new(move || {
            Box::new(TimeReader {
                frame_ms: frame_ms_for_reader,
            }) as Box<dyn Reader>
        }),
        clock,
        base_config(),
    );
    tx.send(b"0 0 start\n".to_vec()).expect("the start command");
    assert!(
        output.wait_lines(GUARD, |lines| !readings(lines).is_empty()),
        "the frame is read"
    );
    assert_eq!(
        *frame_ms.lock().expect("the time lock"),
        Some(0),
        "the frame time is measured from the serve start"
    );
    drop(tx);
    served.join().expect("serve returns without a panic");
}

/// 合図の記録から、条件に合うものを数える。
fn signals_seen(signals: &Signals, mut want: impl FnMut(&Signal) -> bool) -> usize {
    let seen = signals.seen_snapshot();
    seen.iter().filter(|signal| want(signal)).count()
}

/// 合図にできない値（別のスレッドが書く表）が条件を満たすまで待つ。
fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + limit;
    while !done() {
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

/// 印の `last_frame_ms` を順に取り出す。
fn heartbeat_values(lines: &[cardsim_nerve::EyeLine]) -> Vec<Option<u64>> {
    lines
        .iter()
        .filter_map(|line| match &line.event {
            Event::Heartbeat(heartbeat) => Some(heartbeat.last_frame_ms),
            _ => None,
        })
        .collect()
}

/// 印の `last_captured_ms` を順に取り出す。
fn captured_values(lines: &[cardsim_nerve::EyeLine]) -> Vec<Option<u64>> {
    lines
        .iter()
        .filter_map(|line| match &line.event {
            Event::Heartbeat(heartbeat) => Some(heartbeat.last_captured_ms),
            _ => None,
        })
        .collect()
}
