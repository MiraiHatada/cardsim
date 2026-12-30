//! 目のプロセスの本体（`serve`）。命令を読み、撮った1枚を読み、1件1行で書き出す。
//!
//! 目は入力を受ける別のプロセスで、画面とは標準入力の命令と標準出力の1件1行で受け渡す。
//! 最初に握手を書き出し、その後は読み・状態・生きている印・エラーを1件1行で書き出す。
//! このモジュールはその約束を回すだけで、撮影の元（[`Capture`]）と読み手（[`Reader`]）を差し替えられる。
//! 標準入出力には直に触らず、`serve` は与えられた [`BufRead`] と [`Write`] だけを使う。
//!
//! - 撮影と変化の判定は読みと別のスレッドで回す。
//!   本物の窓は読んでいる間も撮り続け、選ばれたフレームのうち読めなかったものは落とす（印と状態は落とさない）。
//! - 保存したセッションは1枚ずつ読み終えてから次を撮る。
//!   後からの検証は待てばよく、変化の判定で選ばれたフレームを1枚も落とさない。
//! - 生きている印は、読みと別のスレッドから時計だけを見て出し、扱い終えたフレームと撮れたフレームの時刻を載せる。
//!   処理の時刻は、読みが終わったとき、`stop` で待つフレームを捨てたとき、読み手が空いて待つフレームが無いときに進む。
//!   撮れた時刻は撮るたびに進む。どちらも戻らない。
//! - 終わりは、標準入力の終わり・`quit`・書き出しの相手が閉じたこと。書く前の行を書き切ってから返す。
//!   終わりの後は、まだ読んでいないフレームを読み始めない。ただし撮影の元が尽きていれば、選ばれて待っている最後の1枚は読み切る。

mod clock;
mod reader;
mod session;
mod source;

pub use clock::{Clock, SystemClock};
pub use reader::{Reader, UnavailableReader};
pub use session::SESSION_CAPACITY_BYTES;
pub use source::{Capture, CaptureError, Captured, Frame, SessionSource};

use cardsim_nerve::{Scene, SceneState};

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use cardsim_nerve::{
    Command, Envelope, Event, Handshake, Heartbeat, PROTOCOL_VERSION, Reading, SessionMode, Status,
    read_command, write_event,
};

use crate::detect::{ChangeDetector, SaveReason};
use crate::marks::Marks;
use crate::timefmt;

/// 撮影スレッドがフレームごとに呼ぶ判定処理。
pub trait Stage: Send {
    /// 場面の判定結果と、要素の静止・保存間隔の判定結果を返す。
    fn observe(&mut self, frame: &Frame) -> StageObservation;
}

/// フレームごとの場面と変化の判定結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageObservation {
    /// このフレームの場面・ターンの持ち主・覆い。
    pub scene: SceneState,
    /// どれかの要素が落ち着いた。
    pub settled: bool,
    /// 間隔で残すフレーム。
    pub gap: bool,
}

/// 目印の照合と要素ごとの変化を判定する。
/// 目印の見本が無ければ場面は `unseen`。
pub struct EyeStage {
    marks: Option<Marks>,
    detector: ChangeDetector,
}

impl EyeStage {
    pub fn new(marks: Option<Marks>, stable_frames: u32, max_gap_ms: u64) -> Self {
        Self {
            marks,
            detector: ChangeDetector::new(stable_frames, max_gap_ms),
        }
    }
}

impl Stage for EyeStage {
    fn observe(&mut self, frame: &Frame) -> StageObservation {
        let scene = match &self.marks {
            Some(marks) => crate::scene::read_scene(frame, marks),
            None => SceneState::default(),
        };
        let change = self.detector.push(frame, frame.time_ms);
        StageObservation {
            scene,
            settled: change.settled,
            gap: change.gap,
        }
    }
}

use session::SessionHandle;

/// `serve` の設定。
#[derive(Clone, Debug)]
pub struct ServeConfig {
    /// 握手に載せるビルドの版。
    pub build: String,
    /// 撮る間隔の既定（ミリ秒）。`set_interval` で変えられる。
    pub interval_ms: u64,
    /// 生きている印の間隔（ミリ秒）。
    pub heartbeat_ms: u64,
    /// セッションを保存する親ディレクトリ。無ければ `start_session` はエラーにする。
    pub sessions_dir: Option<PathBuf>,
    /// セッションの容量の上限（バイト）。
    pub session_capacity: u64,
    /// 要素が落ち着いたと判定するまでに必要な、前のフレームと同じ画像が続く枚数。
    pub stable_frames: u32,
    /// 変化の判定：前の保存からこのミリ秒数がたったら、落ち着いていなくても保存する。
    pub max_gap_ms: u64,
}

impl Default for ServeConfig {
    fn default() -> Self {
        Self {
            build: env!("CARGO_PKG_VERSION").to_string(),
            interval_ms: 250,
            heartbeat_ms: 1000,
            sessions_dir: None,
            session_capacity: SESSION_CAPACITY_BYTES,
            stable_frames: 1,
            max_gap_ms: 3000,
        }
    }
}

/// 目のプロセスを回す。標準入出力の代わりに、与えられた読み書きを使う。
///
/// `reader` は読む準備をする関数。
/// 成果物を開くのに時間がかかるので、握手を書いた後に読みのスレッドの中で呼ぶ。
///
/// `clock` は今の時刻と待ちの源。製品は [`SystemClock`] を渡し、テストはテストが進める時計を渡す。
#[expect(
    clippy::needless_pass_by_value,
    reason = "the writer, capture, and heartbeat threads share the clock through its Arc"
)]
pub fn serve(
    input: Box<dyn BufRead + Send>,
    output: Box<dyn Write + Send>,
    log: Box<dyn Write + Send>,
    mut capture: Box<dyn Capture>,
    stage: Box<dyn Stage>,
    reader: Box<dyn FnOnce() -> Box<dyn Reader> + Send>,
    clock: Arc<dyn Clock>,
    mut config: ServeConfig,
) {
    let started = clock.now();
    let log = Arc::new(Log {
        sink: Mutex::new(log),
    });
    let shared = Arc::new(Shared {
        outbox: Arc::new(Outbox::default()),
        log: log.clone(),
        stop: AtomicBool::new(false),
        closed: AtomicBool::new(false),
        halt: Arc::new(AtomicBool::new(false)),
        source_ended: AtomicBool::new(false),
        last_processed: AtomicU64::new(NO_TIME),
        last_captured: AtomicU64::new(NO_TIME),
        frames: Mutex::new(Frames::default()),
        frames_ready: Condvar::new(),
    });

    let writer = {
        let shared = shared.clone();
        let clock = clock.clone();
        std::thread::Builder::new()
            .name("eye-writer".to_string())
            .spawn(move || write_loop(output, &shared, &*clock, started))
            .expect("the writer thread starts")
    };

    // 命令を読む前に、握手を最初の1行として出す。
    shared.post(Event::Handshake(Handshake {
        protocol: PROTOCOL_VERSION,
        build: config.build.clone(),
    }));

    let commands = Arc::new(CaptureCommands::new(clock.clone()));
    capture.set_command_wake(commands.wake.clone());
    let heartbeat_ms = config.heartbeat_ms.max(1);
    config.interval_ms = config.interval_ms.max(1);

    let reader_thread = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("eye-reader".to_string())
            .spawn(move || reader_loop(&shared, reader))
            .expect("the reader thread starts")
    };
    let capture_thread = {
        let shared = shared.clone();
        let commands = commands.clone();
        let clock = clock.clone();
        std::thread::Builder::new()
            .name("eye-capture".to_string())
            .spawn(move || {
                capture_loop(shared, &commands, capture, stage, &config, clock, started);
            })
            .expect("the capture thread starts")
    };
    let beat_thread = {
        let shared = shared.clone();
        let clock = clock.clone();
        std::thread::Builder::new()
            .name("eye-heartbeat".to_string())
            .spawn(move || heartbeat_loop(&shared, heartbeat_ms, &*clock, started))
            .expect("the heartbeat thread starts")
    };

    // 命令は別のスレッドで読み続ける。入力が開いたままでも、書き出しの失敗で本体が返れる。
    let (command_tx, command_rx) = std::sync::mpsc::channel();
    let _command_thread = std::thread::Builder::new()
        .name("eye-commands".to_string())
        .spawn(move || read_commands(input, &command_tx))
        .expect("the command thread starts");

    let mut unknown = 0u64;
    command_loop(&command_rx, &shared, &commands, &mut unknown);

    shared.stop.store(true, Ordering::Release);
    shared.halt.store(true, Ordering::Release);
    commands.wake();
    shared.wake_frame_waiters();
    clock.wake();
    let _ = capture_thread.join();
    let _ = reader_thread.join();
    let _ = beat_thread.join();
    shared.outbox.finish();
    let _ = writer.join();
    if unknown > 0 {
        log.write(&format!("{unknown} unknown command(s) were skipped"));
    }
}

/// まだ時刻が無いことを表す値。
const NO_TIME: u64 = u64::MAX;

/// ログ（標準エラーに当たる出力）。書けなくても serve は止めない。
struct Log {
    sink: Mutex<Box<dyn Write + Send>>,
}

impl Log {
    fn write(&self, message: &str) {
        if let Ok(mut sink) = self.sink.lock() {
            let _ = writeln!(sink, "{message}");
            let _ = sink.flush();
        }
    }
}

/// 書き出す1件。読みだけは、新しい読みが来たら古いものを捨てる。
enum Entry {
    Event(Event),
    Reading(Reading),
}

/// 書き出す1件と、その連番。連番は入れたときに決める。
struct Queued {
    seq: u64,
    entry: Entry,
    /// 行に載せる時刻。`None` なら書き出す時点の時刻を使う。
    time_ms: Option<u64>,
}

#[derive(Default)]
struct OutboxState {
    entries: VecDeque<Queued>,
    next_seq: u64,
    finishing: bool,
    closed: bool,
}

/// 書き出す行のキュー。状態と印を落とさず、読みだけを1件に保つ。
#[derive(Default)]
struct Outbox {
    state: Mutex<OutboxState>,
    ready: Condvar,
}

impl Outbox {
    fn post(&self, event: Event) {
        self.post_at(event, None);
    }

    fn post_at(&self, event: Event, time_ms: Option<u64>) {
        let mut state = self.state.lock().expect("the outbox lock is not poisoned");
        if state.closed {
            return;
        }
        let seq = state.next_seq;
        state.next_seq += 1;
        state.entries.push_back(Queued {
            seq,
            entry: Entry::Event(event),
            time_ms,
        });
        self.ready.notify_all();
    }

    /// 読みを入れる。まだ書いていない古い読みは捨てる（連番は使うので、欠けで分かる）。
    ///
    /// 新しい読みはキューの最後に置く。古い読みより後に起きた出来事を、古い読みの前に書かないため。
    fn post_reading(&self, reading: Reading) -> bool {
        let mut state = self.state.lock().expect("the outbox lock is not poisoned");
        if state.closed {
            return false;
        }
        let seq = state.next_seq;
        state.next_seq += 1;
        let replaced = state
            .entries
            .iter()
            .position(|queued| matches!(queued.entry, Entry::Reading(_)))
            .is_some_and(|position| {
                state.entries.remove(position);
                true
            });
        state.entries.push_back(Queued {
            seq,
            entry: Entry::Reading(reading),
            time_ms: None,
        });
        self.ready.notify_all();
        replaced
    }

    fn finish(&self) {
        let mut state = self.state.lock().expect("the outbox lock is not poisoned");
        state.finishing = true;
        self.ready.notify_all();
    }

    fn close(&self) {
        let mut state = self.state.lock().expect("the outbox lock is not poisoned");
        state.closed = true;
        state.finishing = true;
        state.entries.clear();
        self.ready.notify_all();
    }

    /// 次に書く1件。終わりなら `None`。
    fn next(&self) -> Option<Queued> {
        let mut state = self.state.lock().expect("the outbox lock is not poisoned");
        loop {
            if let Some(queued) = state.entries.pop_front() {
                return Some(queued);
            }
            if state.finishing {
                return None;
            }
            state = self
                .ready
                .wait(state)
                .expect("the outbox lock is not poisoned");
        }
    }
}

/// 読みのキュー。読んでいる間に選ばれたフレームは、最新の1枚だけを次に読む。
#[derive(Default)]
struct Frames {
    pending: Option<Arc<Frame>>,
    reading: bool,
    skipped: bool,
}

struct Shared {
    outbox: Arc<Outbox>,
    log: Arc<Log>,
    /// 終わり（`quit`・標準入力の終わり・書き出しの失敗）。
    stop: AtomicBool,
    /// 書き出しの相手が閉じた。
    closed: AtomicBool,
    /// 撮影の待ちを起こすための終わりの印（`stop` か `closed` が立ったら真）。
    halt: Arc<AtomicBool>,
    /// 撮影の元が尽きた。
    source_ended: AtomicBool,
    /// 最後に扱い終えたフレームの時刻（読んだ、変化が無いと決めた、`stop` で捨てた）。
    last_processed: AtomicU64,
    /// 最後に撮れたフレームの時刻。
    last_captured: AtomicU64,
    frames: Mutex<Frames>,
    frames_ready: Condvar,
}

impl Shared {
    fn halted(&self) -> bool {
        self.stop.load(Ordering::Acquire) || self.closed.load(Ordering::Acquire)
    }

    fn log(&self, message: &str) {
        self.log.write(message);
    }

    fn post(&self, event: Event) {
        self.outbox.post(event);
    }

    fn post_at(&self, event: Event, time_ms: u64) {
        self.outbox.post_at(event, Some(time_ms));
    }

    /// 読みを1件だけ保つ。古い読みを捨てたら、そのことをログに出す。
    fn post_reading(&self, reading: Reading) {
        if self.outbox.post_reading(reading) {
            self.log("dropped a waiting reading");
        }
    }

    fn status(&self, status: Status) {
        self.post(Event::Status(status));
    }

    fn error(&self, message: String) {
        self.post(Event::Error(cardsim_nerve::ErrorMessage { message }));
    }

    /// `stop` または `source_ended` を更新した後に呼ぶ。
    ///
    /// `frames` のロックを一度取ってから `frames_ready` に通知する。
    /// ロックを取らないと、待つ側が条件を確認してから待ちに入るまでの間に通知を取りこぼし、待ち続けることがある。
    fn wake_frame_waiters(&self) {
        drop(self.frames.lock().expect("the frame lock is not poisoned"));
        self.frames_ready.notify_all();
    }

    fn mark_processed(&self, time_ms: u64) {
        advance_time(&self.last_processed, time_ms);
    }

    fn last_processed(&self) -> Option<u64> {
        read_time(&self.last_processed)
    }

    /// 最後に撮れたフレームの時刻を進める。撮影の元がフレームを返すたびに呼ぶ。
    fn mark_captured(&self, time_ms: u64) {
        advance_time(&self.last_captured, time_ms);
    }

    fn last_captured(&self) -> Option<u64> {
        read_time(&self.last_captured)
    }

    /// 読み手が空いているか（待っているフレームも読んでいるフレームも無い）。
    fn reader_idle(&self) -> bool {
        let frames = self.frames.lock().expect("the frame lock is not poisoned");
        frames.pending.is_none() && !frames.reading
    }

    fn post_frame(&self, frame: Arc<Frame>) -> bool {
        let mut frames = self.frames.lock().expect("the frame lock is not poisoned");
        if self.halted() {
            // 終わりの後に撮ったフレームは読まない。読む相手がもういないので、待たせない。
            return false;
        }
        if frames.pending.is_some() {
            // まだ読んでいないフレームを置き換える。飛ばした印を1回だけ出す。
            frames.skipped = true;
        }
        frames.pending = Some(frame);
        self.frames_ready.notify_all();
        true
    }

    /// 次の読み。`(フレーム, 飛ばしたフレームがあったか)`。終わりなら `None`。
    ///
    /// 終わり（`quit`・標準入力の終わり・書き出しの失敗）の後は、待っているフレームを読み始めない。
    /// ただし撮影の元が尽きていて書き出しが開いていれば、待っている最後の1枚は読み切る。
    /// 読み終えたフレームは、書き出しのキューに残っている分を終わりに書き切る。
    fn next_frame(&self) -> Option<(Arc<Frame>, bool)> {
        let mut frames = self.frames.lock().expect("the frame lock is not poisoned");
        loop {
            if self.halted() && !self.draining() {
                // 待っているフレームは捨てる。残すと、保存したセッションを流す側の待ちが終わらない。
                if frames.pending.take().is_some() {
                    frames.skipped = false;
                }
                self.frames_ready.notify_all();
                return None;
            }
            if let Some(frame) = frames.pending.take() {
                frames.reading = true;
                let skipped = std::mem::take(&mut frames.skipped);
                return Some((frame, skipped));
            }
            if self.halted() {
                // 元が尽きた後は、待っているフレームを読み切ったら読み手を終える。
                return None;
            }
            frames = self
                .frames_ready
                .wait(frames)
                .expect("the frame lock is not poisoned");
        }
    }

    /// 撮影の元が尽きた後、書き出しの相手が閉じるまでは、選ばれたフレームを読み切る。
    fn draining(&self) -> bool {
        self.source_ended.load(Ordering::Acquire) && !self.closed.load(Ordering::Acquire)
    }

    fn finish_reading(&self) {
        let mut frames = self.frames.lock().expect("the frame lock is not poisoned");
        frames.reading = false;
        let idle = frames.pending.is_none();
        self.frames_ready.notify_all();
        drop(frames);
        if idle {
            // 読み終えた時に待つフレームが無ければ、読み手が忙しい間に撮った変化の無いフレームまで扱い終える。
            self.catch_up_processed();
        }
    }

    /// 待っているフレームを捨てる（`stop`）。読んでいる最中のフレームは読み終える。
    fn clear_frames(&self) {
        let mut frames = self.frames.lock().expect("the frame lock is not poisoned");
        let dropped = frames.pending.take();
        frames.skipped = false;
        self.frames_ready.notify_all();
        drop(frames);
        if let Some(frame) = dropped {
            // 捨てたフレームも扱い終えたものとする。時刻は戻さない。
            self.mark_processed(frame.time_ms);
        } else {
            self.catch_up_processed();
        }
    }

    /// 読み手が空いて待つフレームが無ければ、処理の時刻を撮れた時刻まで進める。
    fn catch_up_processed(&self) {
        // 撮れた時刻を先に読む。読んだ時刻のフレームは、もう読み手に渡ったか扱い終えている。
        // 空きを先に見ると、その間に渡されたフレームの時刻まで進めてしまう。
        let captured = self.last_captured();
        if !self.reader_idle() {
            return;
        }
        if let Some(captured) = captured {
            self.mark_processed(captured);
        }
    }

    /// 読んでいる1枚と、待っている1枚が終わるまで待つ（保存したセッションを流しきるとき）。
    fn wait_frames_idle(&self) {
        let mut frames = self.frames.lock().expect("the frame lock is not poisoned");
        while (frames.pending.is_some() || frames.reading) && !self.halted() {
            frames = self
                .frames_ready
                .wait(frames)
                .expect("the frame lock is not poisoned");
        }
    }

    /// 撮影の元が尽きたとき、選ばれて待っている最後の1枚を読み終えるまで待つ。
    ///
    /// 終わりの後でも、元が尽きた後の1枚は読む。
    /// 書き出しの相手が閉じていたら、読んでも書く先が無いので待たない。
    fn wait_source_drained(&self) {
        let mut frames = self.frames.lock().expect("the frame lock is not poisoned");
        while (frames.pending.is_some() || frames.reading) && !self.closed.load(Ordering::Acquire) {
            frames = self
                .frames_ready
                .wait(frames)
                .expect("the frame lock is not poisoned");
        }
    }
}

/// 印に載せる時刻を、今の値より大きいときだけ進める。時刻は戻らない。
fn advance_time(last: &AtomicU64, time_ms: u64) {
    let mut current = last.load(Ordering::Acquire);
    loop {
        if current != NO_TIME && current >= time_ms {
            return;
        }
        match last.compare_exchange_weak(current, time_ms, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return,
            Err(observed) => current = observed,
        }
    }
}

/// 印に載せる時刻。まだ時刻が無ければ `None`。
fn read_time(last: &AtomicU64) -> Option<u64> {
    let value = last.load(Ordering::Acquire);
    (value != NO_TIME).then_some(value)
}

fn write_loop(
    mut output: Box<dyn Write + Send>,
    shared: &Shared,
    clock: &dyn Clock,
    started: Duration,
) {
    while let Some(queued) = shared.outbox.next() {
        let event = match queued.entry {
            Entry::Event(event) => event,
            Entry::Reading(reading) => Event::Reading(reading),
        };
        let time_ms = queued.time_ms.unwrap_or_else(|| {
            u64::try_from(clock.now().saturating_sub(started).as_millis()).unwrap_or(NO_TIME)
        });
        let line = write_event(
            Envelope {
                seq: queued.seq,
                time_ms,
            },
            &event,
        );
        if let Err(error) = output
            .write_all(line.as_bytes())
            .and_then(|()| output.flush())
        {
            shared.closed.store(true, Ordering::Release);
            shared.halt.store(true, Ordering::Release);
            shared.log(&format!("the output closed: {error}"));
            shared.outbox.close();
            break;
        }
    }
}

/// 読み手の呼び出しを panic から守る。panic したら `None`。
fn guarded<T>(call: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(call)).ok()
}

fn reader_loop(shared: &Shared, factory: Box<dyn FnOnce() -> Box<dyn Reader> + Send>) {
    let mut reader: Box<dyn Reader> = match guarded(factory) {
        Some(reader) => reader,
        None => {
            shared.error("the reader did not start".to_string());
            Box::new(UnavailableReader {
                message: "the reader did not start".to_string(),
            })
        }
    };
    // 成果物の確認も読み手のコード。panic で読みを黙って止めず、エラーの行にして読みを続ける。
    match guarded(|| reader.missing_artifacts()) {
        Some(missing) if !missing.is_empty() => {
            shared.status(Status::MissingArtifacts { missing });
        }
        Some(_) => {}
        None => shared.error("the reader panicked while listing the missing artifacts".to_string()),
    }
    while let Some((frame, skipped)) = shared.next_frame() {
        if skipped {
            shared.status(Status::ReadingAborted);
        }
        // 読み手のpanicで目を止めない。エラーの行にして次の1枚へ進む。
        let reading = guarded(|| reader.read(&frame));
        shared.finish_reading();
        match reading {
            Some(Ok(reading)) => shared.post_reading(reading),
            Some(Err(message)) => shared.error(message),
            None => shared.error("the reader panicked".to_string()),
        }
        shared.mark_processed(frame.time_ms);
    }
}

/// 撮影のスレッドへの命令。
enum CaptureCommand {
    Start,
    Stop,
    SetInterval { ms: u64 },
    SelectWindow { title: String },
    StartSession { mode: SessionMode },
    StopSession,
}

struct CaptureCommands {
    state: Mutex<CaptureCommandState>,
    ready: Condvar,
    /// 命令が届いたことを撮影の元に知らせる印。撮影の元が待ちの途中で見る。
    wake: Arc<AtomicBool>,
    /// 命令が届いたら待ちを一度切り上げる時計。
    clock: Arc<dyn Clock>,
}

#[derive(Default)]
struct CaptureCommandState {
    commands: VecDeque<CaptureCommand>,
    /// 終わりの印で、もう待たない。
    closed: bool,
}

impl CaptureCommands {
    fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            state: Mutex::new(CaptureCommandState::default()),
            ready: Condvar::new(),
            wake: Arc::new(AtomicBool::new(false)),
            clock,
        }
    }

    fn push(&self, command: CaptureCommand) {
        let interrupt = !matches!(&command, CaptureCommand::Start);
        let mut state = self.state.lock().expect("the command lock is not poisoned");
        state.commands.push_back(command);
        // 撮る間隔の待ちの途中でも、次のフレームを撮る前に命令を効かせる。
        // `start` は撮っていないときだけ意味があり、待ちを切る必要が無い。
        if interrupt {
            self.wake.store(true, Ordering::Release);
            self.clock.notify();
        }
        self.ready.notify_all();
    }

    fn take(&self) -> Vec<CaptureCommand> {
        let mut state = self.state.lock().expect("the command lock is not poisoned");
        state.commands.drain(..).collect()
    }

    /// 命令が届くか、終わりの印で起こされるまで待つ。
    fn wait(&self) {
        let mut state = self.state.lock().expect("the command lock is not poisoned");
        while state.commands.is_empty() && !state.closed {
            state = self
                .ready
                .wait(state)
                .expect("the command lock is not poisoned");
        }
    }

    fn wake(&self) {
        let mut state = self.state.lock().expect("the command lock is not poisoned");
        state.closed = true;
        self.ready.notify_all();
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "the session writer thread needs its own Arc<Shared>"
)]
fn capture_loop(
    shared: Arc<Shared>,
    commands: &CaptureCommands,
    mut capture: Box<dyn Capture>,
    mut stage: Box<dyn Stage>,
    config: &ServeConfig,
    clock: Arc<dyn Clock>,
    started: Duration,
) {
    // ゲームとプロセッサを取り合わないよう、撮る側の支度（優先度を下げるなど）を先に済ませる。
    capture.prepare();
    let pacing = capture.one_by_one();
    capture.set_interval(config.interval_ms);
    // 撮る間隔の待ちの途中でも、終わりと命令を見られるようにする。
    // 命令が届いたら撮影の元は `Interrupted` を返し、次の周で命令を処理してから撮り直す。
    // フレームの時刻は serve の開始を基準にする（保存したセッションは自分で最初のフレームからの差を作る）。
    capture.set_halt(shared.halt.clone());
    capture.set_clock(clock);
    capture.set_start(started);
    let mut running = false;
    let mut session: Option<SessionHandle> = None;
    let mut session_mode = SessionMode::All;
    let mut last_status: Option<Status> = None;
    let mut last_copied = false;
    let mut last_scene: Option<SceneState> = None;
    // 対戦が見えない間に落ち着いた変化があり、まだ読んでいない。
    let mut unread = false;

    loop {
        // 前の周で立てた合図を消す。ここより後に届いた命令の合図だけが、次の待ちを切る。
        // 消してから取り出すまでに届いた命令は、取り出したうえで合図が残り、次の待ちが1回だけ余分に切れる（命令は落ちない）。
        commands.wake.store(false, Ordering::Release);
        for command in commands.take() {
            match command {
                CaptureCommand::Start => running = true,
                CaptureCommand::Stop => {
                    running = false;
                    shared.clear_frames();
                }
                CaptureCommand::SetInterval { ms } => {
                    if ms == 0 {
                        shared.log("set_interval ms=0; using 1 ms");
                    }
                    capture.set_interval(ms.max(1));
                }
                CaptureCommand::SelectWindow { title } => capture.select_window(&title),
                CaptureCommand::StartSession { mode } => {
                    if let Some(session) = session.take() {
                        session.stop();
                    }
                    session_mode = mode;
                    session = start_session(&shared, config);
                }
                CaptureCommand::StopSession => {
                    if let Some(session) = session.take() {
                        session.stop();
                    }
                }
            }
        }
        if shared.halted() {
            break;
        }
        if !running {
            commands.wait();
            continue;
        }

        let captured = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| capture.next()));
        match captured {
            Ok(Ok(captured)) => {
                let captured_ms = captured.frame.time_ms;
                last_status = None;
                // 撮り方が画面コピーに切り替わったときだけ知らせる。
                if captured.screen_copied && !last_copied {
                    shared.status(Status::ScreenCopied);
                }
                last_copied = captured.screen_copied;
                let frame = Arc::new(captured.frame);
                let observation = stage.observe(&frame);
                let scene_changed = last_scene.as_ref() != Some(&observation.scene);
                if scene_changed {
                    shared.post_at(Event::Scene(observation.scene.clone()), frame.time_ms);
                    last_scene = Some(observation.scene.clone());
                }
                let reason = if observation.settled {
                    Some(SaveReason::Stable)
                } else if scene_changed {
                    Some(SaveReason::Scene)
                } else if observation.gap {
                    Some(SaveReason::Gap)
                } else {
                    None
                };
                if let Some(session) = &session {
                    let save_reason = match session_mode {
                        SessionMode::Changes => reason.map(SaveReason::name),
                        SessionMode::All => Some(reason.map_or("all", SaveReason::name)),
                    };
                    if let Some(reason) = save_reason {
                        session.save(frame.clone(), reason);
                    }
                }
                // 撮れた時刻は、フレームを読み手に渡すか扱い終えた後に進める。
                // 先に進めると、渡す前の間に追いつきがそのフレームを扱い終えたと数えてしまう。
                // 見えない間に落ち着いた要素は、その後に動かなければもう知らせが来ない。対戦が見えたらそこで読む。
                unread |= observation.settled;
                let read = observation.scene.scene == Scene::Battle && unread;
                if read {
                    unread = false;
                    shared.post_frame(frame);
                    shared.mark_captured(captured_ms);
                    if pacing {
                        shared.wait_frames_idle();
                    }
                } else {
                    if shared.reader_idle() {
                        // 変化が無いと判定したフレームは、読み手が空いているときだけ「扱い終えた」に数える。
                        // 読み手が詰まっている間に時刻を進めると、app が詰まりを見分けられない。
                        shared.mark_processed(frame.time_ms);
                    }
                    shared.mark_captured(captured_ms);
                }
            }
            Ok(Err(CaptureError::End)) => {
                // 元が尽きたら、選ばれて待っている最後の1枚を読み切ってから終わる。
                // 後の `quit` や入力の終わりで捨てるのは、まだ読んでいないフレームだけ。
                shared.source_ended.store(true, Ordering::Release);
                shared.wake_frame_waiters();
                shared.log("the frame source ended");
                shared.wait_source_drained();
                running = false;
            }
            Ok(Err(CaptureError::Interrupted)) => {
                // 待ちの間に命令が届いた。次の周で命令を処理してから撮り直す。
            }
            Ok(Err(CaptureError::Stopped)) => {
                // 終わりの印で撮るのをやめた。serve の本体がもうすぐ返る。
                running = false;
            }
            Ok(Err(error)) => {
                if let Some(status) = error.status()
                    && last_status.as_ref() != Some(&status)
                {
                    shared.status(status.clone());
                    shared.log(&format!("capture failed: {error:?}"));
                    last_status = Some(status);
                }
            }
            Err(_) => {
                running = false;
                shared.error("the capture panicked".to_string());
            }
        }
    }

    if let Some(session) = session.take() {
        session.stop();
    }
}

fn start_session(shared: &Arc<Shared>, config: &ServeConfig) -> Option<SessionHandle> {
    let Some(base) = &config.sessions_dir else {
        shared.error("no sessions directory is set".to_string());
        return None;
    };
    let dir = unique_session_dir(base);
    match SessionHandle::start(&dir, config.session_capacity, shared.clone()) {
        Ok(session) => Some(session),
        Err(error) => {
            shared.error(error);
            None
        }
    }
}

fn unique_session_dir(base: &Path) -> PathBuf {
    let name = timefmt::file_timestamp();
    let first = base.join(&name);
    if !first.exists() {
        return first;
    }
    for number in 2u32.. {
        let path = base.join(format!("{name}-{number}"));
        if !path.exists() {
            return path;
        }
    }
    unreachable!("the counter has no end")
}

/// 設定した間隔で印を出す。
/// 時刻は `serve` の開始を基準にした予定で決めるので、スレッドが起動した時点ではなく、時計が進んだ分だけ印が出る。
fn heartbeat_loop(shared: &Shared, heartbeat_ms: u64, clock: &dyn Clock, started: Duration) {
    let interval = Duration::from_millis(heartbeat_ms.max(1));
    let mut next = started + interval;
    loop {
        if shared.halted() {
            break;
        }
        let now = clock.now();
        if now >= next {
            // 読み手が空いている間に撮った変化の無いフレームも、ここで処理の時刻に追いつかせる。
            shared.catch_up_processed();
            shared.post(Event::Heartbeat(Heartbeat {
                last_frame_ms: shared.last_processed(),
                last_captured_ms: shared.last_captured(),
            }));
            next += interval;
            continue;
        }
        clock.wait_until(next);
    }
}

/// 命令を読むスレッドから `serve` の本体へ渡すもの。
enum CommandEvent {
    Command(Command),
    Problem(String),
    Ended,
}

/// 標準入力を読み続ける。入力が開いたままでも、`serve` の本体は書き出しの失敗で終われる。
///
/// このスレッドは入力の読みで待つことがあるので、`serve` はこのスレッドを待たずに返る。
fn read_commands(
    mut input: Box<dyn BufRead + Send>,
    events: &std::sync::mpsc::Sender<CommandEvent>,
) {
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(error) => {
                let _ = events.send(CommandEvent::Problem(format!(
                    "failed to read a command: {error}"
                )));
                break;
            }
        }
        let Ok(text) = std::str::from_utf8(&line) else {
            let _ = events.send(CommandEvent::Problem(
                "skipped a command line that is not UTF-8".to_string(),
            ));
            continue;
        };
        match read_command(text) {
            Err(error) => {
                let _ = events.send(CommandEvent::Problem(format!(
                    "skipped a command line: {error}"
                )));
            }
            Ok(command_line) => {
                let quit = command_line.command == Command::Quit;
                if events
                    .send(CommandEvent::Command(command_line.command))
                    .is_err()
                {
                    break;
                }
                if quit {
                    break;
                }
            }
        }
    }
    let _ = events.send(CommandEvent::Ended);
}

fn command_loop(
    events: &std::sync::mpsc::Receiver<CommandEvent>,
    shared: &Shared,
    commands: &CaptureCommands,
    unknown: &mut u64,
) {
    loop {
        if shared.halted() {
            break;
        }
        let event = match events.recv_timeout(Duration::from_millis(20)) {
            Ok(event) => event,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match event {
            CommandEvent::Ended => break,
            CommandEvent::Problem(message) => shared.log(&message),
            CommandEvent::Command(command) => match command {
                Command::Quit => break,
                Command::Unknown { name } => {
                    *unknown += 1;
                    shared.log(&format!("skipped the unknown command '{name}'"));
                }
                Command::Start => commands.push(CaptureCommand::Start),
                Command::Stop => commands.push(CaptureCommand::Stop),
                Command::SetInterval { ms } => commands.push(CaptureCommand::SetInterval { ms }),
                Command::SelectWindow { title } => {
                    commands.push(CaptureCommand::SelectWindow { title });
                }
                Command::StartSession { mode } => {
                    commands.push(CaptureCommand::StartSession { mode });
                }
                Command::StopSession => commands.push(CaptureCommand::StopSession),
            },
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// 印の時刻は戻らない。時刻をまだ書き込んでいなければ `None`。
    #[test]
    fn the_processed_time_never_goes_backwards() {
        let last = AtomicU64::new(NO_TIME);
        assert_eq!(read_time(&last), None);
        advance_time(&last, 500);
        assert_eq!(read_time(&last), Some(500));
        advance_time(&last, 300);
        assert_eq!(read_time(&last), Some(500));
        advance_time(&last, 500);
        assert_eq!(read_time(&last), Some(500));
        advance_time(&last, 700);
        assert_eq!(read_time(&last), Some(700));
    }

    /// 待つ側が条件を確認してから待ちに入るまで `frames` のロックを保持し、その間は通知処理が完了しないことを確かめる。
    #[test]
    fn waking_the_frame_waiters_waits_for_the_frame_lock() {
        let shared = Arc::new(Shared {
            outbox: Arc::new(Outbox::default()),
            log: Arc::new(Log {
                sink: Mutex::new(Box::new(std::io::sink())),
            }),
            stop: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            halt: Arc::new(AtomicBool::new(false)),
            source_ended: AtomicBool::new(false),
            last_processed: AtomicU64::new(NO_TIME),
            last_captured: AtomicU64::new(NO_TIME),
            frames: Mutex::new(Frames::default()),
            frames_ready: Condvar::new(),
        });
        let held = shared.frames.lock().expect("the frame lock");
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let waker = {
            let shared = shared.clone();
            std::thread::spawn(move || {
                ready_tx.send(()).expect("the ready signal");
                shared.wake_frame_waiters();
                done_tx.send(()).expect("the signal");
            })
        };
        // 通知側が動き出す前に計り終えると、ロックを取らない誤りを見逃す。
        ready_rx
            .recv_timeout(Duration::from_secs(60))
            .expect("the waking thread runs");
        // ロックを解放するまでは完了の合図が届かないはずなので、待ち時間が短くても誤って失敗することはない。
        assert!(
            done_rx.recv_timeout(Duration::from_millis(100)).is_err(),
            "the waiters were woken while the frame lock was held"
        );
        drop(held);
        assert!(
            done_rx.recv_timeout(Duration::from_secs(60)).is_ok(),
            "the waiters are woken after the frame lock is released"
        );
        waker.join().expect("the waking thread");
    }
}
