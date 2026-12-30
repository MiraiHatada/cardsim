#![allow(
    dead_code,
    reason = "the shared test helpers are not used by every test binary"
)]

//! `serve` のテストの道具。偽の時計と、テストの合図で1枚ずつ進む撮影・読みの偽物。
//!
//! 時計はテストが進めた分だけ進む。
//! 撮影と読みはテストが送った順に進むので、どのテストも「何枚撮った間に何を読んだか」を機械の速さではなく合図の順で決められる。

use std::io::{BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use cardsim_nerve::{
    Artifact, Event, EyeLine, Reading, Scene, SceneState, Status, TurnButton, read_event,
};
use cardsim_vision::serve::{
    Capture, CaptureError, Captured, Clock, Frame, Reader, ServeConfig, Stage, StageObservation,
    serve,
};

/// `serve` の流れを確かめるための判定処理。
/// 画面全体を160×90に縮めた明度画像の差から変化を判定する。
pub(crate) struct TestStage {
    saved: Option<Vec<u8>>,
    prev: Option<Vec<u8>>,
    steady_run: u32,
    last_save_ms: Option<u64>,
    stable_frames: u32,
    max_gap_ms: u64,
}

/// テスト用に画面全体を160×90の明度画像にする。
fn test_thumb(frame: &Frame) -> Vec<u8> {
    const W: usize = 160;
    const H: usize = 90;
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut out = vec![0u8; W * H];
    if w == 0 || h == 0 || frame.rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return out;
    }
    for ty in 0..H {
        let y0 = ty * h / H;
        let y1 = ((ty + 1) * h / H).max(y0 + 1).min(h);
        for tx in 0..W {
            let x0 = tx * w / W;
            let x1 = ((tx + 1) * w / W).max(x0 + 1).min(w);
            let mut sum: u64 = 0;
            let mut count: u64 = 0;
            for y in y0..y1 {
                let row = y * w * 4;
                for x in x0..x1 {
                    let index = row + x * 4;
                    let luma = (77 * u64::from(frame.rgba[index])
                        + 150 * u64::from(frame.rgba[index + 1])
                        + 29 * u64::from(frame.rgba[index + 2]))
                        >> 8;
                    sum += luma;
                    count += 1;
                }
            }
            out[ty * W + tx] = sum.checked_div(count).unwrap_or(0) as u8;
        }
    }
    out
}

fn test_diff(a: &[u8], b: &[u8]) -> f32 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| u64::from(x.abs_diff(y)))
        .sum();
    sum as f32 / (a.len() as f32 * 255.0)
}

impl TestStage {
    pub(crate) fn new(stable_frames: u32, max_gap_ms: u64) -> Self {
        Self {
            saved: None,
            prev: None,
            steady_run: 0,
            last_save_ms: None,
            stable_frames: stable_frames.max(1),
            max_gap_ms,
        }
    }
}

impl Stage for TestStage {
    fn observe(&mut self, frame: &Frame) -> StageObservation {
        let thumb = test_thumb(frame);
        let mut settled = false;
        let mut gap = false;
        if let Some(saved) = &self.saved {
            if let Some(prev) = &self.prev {
                if test_diff(prev, &thumb) < 0.012 {
                    self.steady_run = self.steady_run.saturating_add(1);
                } else {
                    self.steady_run = 0;
                }
            }
            let changed = test_diff(saved, &thumb) > 0.02;
            let is_stable = self.steady_run >= self.stable_frames;
            self.prev = Some(thumb.clone());
            if changed && is_stable {
                settled = true;
            } else if changed
                && self.max_gap_ms != 0
                && self
                    .last_save_ms
                    .is_none_or(|last| frame.time_ms.saturating_sub(last) >= self.max_gap_ms)
            {
                gap = true;
            }
            if settled || gap {
                self.saved = Some(thumb);
                self.steady_run = 0;
                self.last_save_ms = Some(frame.time_ms);
            }
        } else {
            self.saved = Some(thumb.clone());
            self.prev = Some(thumb);
            self.last_save_ms = Some(frame.time_ms);
            settled = true;
        }
        // テストでは保存間隔を過ぎたフレームも読み手に渡す。製品では渡さない。
        StageObservation {
            scene: SceneState {
                scene: Scene::Battle,
                ..SceneState::default()
            },
            settled: settled || gap,
            gap,
        }
    }
}

/// `ServeConfig` の枚数と間隔を使ってテスト用の判定処理を組み立てる。
pub(crate) fn test_stage(config: &ServeConfig) -> Box<dyn Stage> {
    Box::new(TestStage::new(config.stable_frames, config.max_gap_ms))
}

/// 詰まったときに落とすための待ちの上限。結果はこの長さに懸からない。
pub(crate) const GUARD: Duration = Duration::from_secs(10);

/// テストが進める時計。`advance` した分だけ時間が進む。
pub(crate) struct ManualClock {
    state: Mutex<ManualClockState>,
    changed: Condvar,
}

struct ManualClockState {
    now: Duration,
    woken: bool,
    /// `notify` の回数。待ちに入った時と比べて、増えていれば一度切り上げる。
    notice: u64,
    /// `wait_until` で待っているスレッドの数。
    waiting: usize,
    /// `wait_until` が待ちに入った回数。
    entries: u64,
}

impl ManualClock {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(ManualClockState {
                now: Duration::ZERO,
                woken: false,
                notice: 0,
                waiting: 0,
                entries: 0,
            }),
            changed: Condvar::new(),
        })
    }

    /// 時間を `ms` 進める。進んだ分だけ、時計で待っているスレッドが動く。
    pub(crate) fn advance(&self, ms: u64) {
        let mut state = self.state.lock().expect("the clock lock");
        state.now += Duration::from_millis(ms);
        self.changed.notify_all();
    }

    pub(crate) fn now_ms(&self) -> u64 {
        u64::try_from(self.state.lock().expect("the clock lock").now.as_millis())
            .unwrap_or(u64::MAX)
    }

    /// `wait_until` が待ちに入った回数。
    pub(crate) fn wait_entries(&self) -> u64 {
        self.state.lock().expect("the clock lock").entries
    }

    /// `wait_until` が `count` 回、待ちに入るまで待つ。
    ///
    /// 待ちに入るのは、時刻を確かめた後、まだ期限に届いていないとき。
    /// 時計を進めてからもう一度待ちに入れば、その前の処理（印を書き出しのキューに載せるなど）は終わっている。
    pub(crate) fn wait_for_entries(&self, count: u64, limit: Duration) -> bool {
        let state = self.state.lock().expect("the clock lock");
        let (state, _) = self
            .changed
            .wait_timeout_while(state, limit, |state| state.entries < count)
            .expect("the clock lock");
        state.entries >= count
    }

    /// `notify` の回数。命令が撮影の待ちを切り上げた回数。
    pub(crate) fn notices(&self) -> u64 {
        self.state.lock().expect("the clock lock").notice
    }

    /// `notify` が `count` 回に届くまで待つ。
    ///
    /// `notify` は `serve` が命令を撮影のスレッドのキューに載せた後に呼ぶので、戻れば命令は載っている。
    pub(crate) fn wait_for_notices(&self, count: u64, limit: Duration) -> bool {
        let state = self.state.lock().expect("the clock lock");
        let (state, _) = self
            .changed
            .wait_timeout_while(state, limit, |state| state.notice < count)
            .expect("the clock lock");
        state.notice >= count
    }

    /// `count` 本のスレッドが `wait_until` で待つまで待つ。
    pub(crate) fn wait_for_waiters(&self, count: usize, limit: Duration) -> bool {
        let state = self.state.lock().expect("the clock lock");
        let (state, _) = self
            .changed
            .wait_timeout_while(state, limit, |state| state.waiting < count)
            .expect("the clock lock");
        state.waiting >= count
    }

    /// `serve` が終わりの印を立てて時計を起こすまで待つ。
    pub(crate) fn wait_for_wake(&self, limit: Duration) -> bool {
        let state = self.state.lock().expect("the clock lock");
        let (state, _) = self
            .changed
            .wait_timeout_while(state, limit, |state| !state.woken)
            .expect("the clock lock");
        state.woken
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Duration {
        self.state.lock().expect("the clock lock").now
    }

    fn wait_until(&self, at: Duration) {
        let mut state = self.state.lock().expect("the clock lock");
        if state.woken || state.now >= at {
            return;
        }
        let notice = state.notice;
        state.waiting += 1;
        state.entries += 1;
        self.changed.notify_all();
        while !state.woken && state.now < at && state.notice == notice {
            state = self.changed.wait(state).expect("the clock lock");
        }
        state.waiting -= 1;
        self.changed.notify_all();
    }

    fn notify(&self) {
        let mut state = self.state.lock().expect("the clock lock");
        state.notice = state.notice.wrapping_add(1);
        self.changed.notify_all();
    }

    fn wake(&self) {
        let mut state = self.state.lock().expect("the clock lock");
        state.woken = true;
        self.changed.notify_all();
    }
}

/// 書き出しを溜め、書かれたら待っている側を起こす。
pub(crate) struct Buffer {
    bytes: Mutex<Vec<u8>>,
    changed: Condvar,
}

impl Buffer {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            bytes: Mutex::new(Vec::new()),
            changed: Condvar::new(),
        })
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.bytes.lock().expect("the buffer lock").clone()
    }

    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes()).into_owned()
    }

    pub(crate) fn lines(&self) -> Vec<EyeLine> {
        lines(&self.text())
    }

    /// `check` が値を返すまで、書き出しが増えるのを待つ。
    pub(crate) fn wait_for<T>(
        &self,
        limit: Duration,
        mut check: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let bytes = self.bytes.lock().expect("the buffer lock");
        let (bytes, _) = self
            .changed
            .wait_timeout_while(bytes, limit, |bytes| check(bytes).is_none())
            .expect("the buffer lock");
        check(&bytes)
    }

    /// 書かれた行が `check` の条件を満たすまで待つ。
    pub(crate) fn wait_lines(
        &self,
        limit: Duration,
        mut check: impl FnMut(&[EyeLine]) -> bool,
    ) -> bool {
        self.wait_for(limit, |bytes| {
            check(&lines(&String::from_utf8_lossy(bytes))).then_some(())
        })
        .is_some()
    }

    /// 書かれた文字が `check` の条件を満たすまで待つ（ログ用）。
    pub(crate) fn wait_text(&self, limit: Duration, mut check: impl FnMut(&str) -> bool) -> bool {
        self.wait_for(limit, |bytes| {
            check(&String::from_utf8_lossy(bytes)).then_some(())
        })
        .is_some()
    }
}

/// 撮影と読みの偽物がテストに知らせる合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    /// 撮影の元が次の1枚を待っている（前の1枚は処理し終えた）。
    CaptureIdle,
    /// 撮影の元がこの時刻のフレームを返した。
    Captured(u64),
    /// 撮影の元が尽きた。
    SourceEnded,
    /// 読み手がこの時刻のフレームを読み始めた。
    ReadStarted(u64),
    /// 読み手が終えた読みの通し番号（1始まり）。
    ReadFinished(usize),
    /// 撮影の元が次に待つ期限（ミリ秒）。
    WaitDeadline(u64),
    /// 撮る間隔の待ちが命令の合図で切り上げられた。
    WaitInterrupted,
}

/// 合図の記録。テストは記録が条件を満たすまで待つ。
#[derive(Default)]
pub(crate) struct Signals {
    seen: Mutex<Vec<Signal>>,
    changed: Condvar,
}

impl Signals {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn push(&self, signal: Signal) {
        self.seen.lock().expect("the signal lock").push(signal);
        self.changed.notify_all();
    }

    /// 記録の今の写し。
    pub(crate) fn seen_snapshot(&self) -> Vec<Signal> {
        self.seen.lock().expect("the signal lock").clone()
    }

    /// 記録が `check` を満たすまで待つ。満たさなければ上限で false。
    pub(crate) fn wait_for(
        &self,
        limit: Duration,
        mut check: impl FnMut(&[Signal]) -> bool,
    ) -> bool {
        let seen = self.seen.lock().expect("the signal lock");
        let (seen, _) = self
            .changed
            .wait_timeout_while(seen, limit, |seen| !check(seen))
            .expect("the signal lock");
        check(&seen)
    }
}

/// テストから撮影の元へ送る1枚。
pub(crate) enum CaptureStep {
    Frame(Frame),
    End,
}

/// テストが送った1枚を順に返す撮影の元。
///
/// `next` はテストが送るまで待つ。
/// 返したら [`Signal::Captured`]、元が尽きたら [`Signal::SourceEnded`] を出し、次の1枚を待ち始めたら [`Signal::CaptureIdle`] を出す。
pub(crate) struct ScriptedCapture {
    steps: Receiver<CaptureStep>,
    signals: Arc<Signals>,
    one_by_one: bool,
    /// 画面コピーで撮ったことにする（`screen_copied` の状態を出す）。
    pub copied: bool,
    halt: Option<Arc<AtomicBool>>,
}

impl ScriptedCapture {
    pub(crate) fn new(one_by_one: bool, signals: Arc<Signals>) -> (Self, Sender<CaptureStep>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (
            Self {
                steps: rx,
                signals,
                one_by_one,
                copied: false,
                halt: None,
            },
            tx,
        )
    }

    fn halted(&self) -> bool {
        self.halt
            .as_ref()
            .is_some_and(|halt| halt.load(Ordering::Acquire))
    }
}

impl Capture for ScriptedCapture {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        self.signals.push(Signal::CaptureIdle);
        if self.halted() {
            return Err(CaptureError::Stopped);
        }
        match self.steps.recv() {
            Ok(CaptureStep::Frame(frame)) => {
                self.signals.push(Signal::Captured(frame.time_ms));
                Ok(Captured {
                    frame,
                    screen_copied: self.copied,
                })
            }
            Ok(CaptureStep::End) | Err(_) => {
                self.signals.push(Signal::SourceEnded);
                Err(CaptureError::End)
            }
        }
    }

    fn one_by_one(&self) -> bool {
        self.one_by_one
    }

    fn set_halt(&mut self, halt: Arc<AtomicBool>) {
        self.halt = Some(halt);
    }
}

/// 決まった読みを返す読み手。何枚目かを結果に入れ、読んだことを合図する。
pub(crate) struct FakeReader {
    reads: usize,
    signals: Arc<Signals>,
    missing: Vec<Artifact>,
}

impl Reader for FakeReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        self.missing.clone()
    }

    fn read(&mut self, _frame: &Frame) -> Result<Reading, String> {
        self.reads += 1;
        self.signals.push(Signal::ReadFinished(self.reads));
        Ok(reading(self.reads))
    }
}

pub(crate) fn reader_factory(signals: Arc<Signals>) -> Box<dyn FnOnce() -> Box<dyn Reader> + Send> {
    Box::new(move || {
        Box::new(FakeReader {
            reads: 0,
            signals,
            missing: Vec::new(),
        })
    })
}

pub(crate) fn missing_reader_factory(
    signals: Arc<Signals>,
    missing: Vec<Artifact>,
) -> Box<dyn FnOnce() -> Box<dyn Reader> + Send> {
    Box::new(move || {
        Box::new(FakeReader {
            reads: 0,
            signals,
            missing,
        })
    })
}

/// 読み始めたことを合図し、ゲートが開くまで待つ読み手。
pub(crate) struct GatedReader {
    reads: usize,
    signals: Arc<Signals>,
    gate: Arc<(Mutex<bool>, Condvar)>,
}

impl Reader for GatedReader {
    fn missing_artifacts(&self) -> Vec<Artifact> {
        Vec::new()
    }

    fn read(&mut self, frame: &Frame) -> Result<Reading, String> {
        self.reads += 1;
        self.signals.push(Signal::ReadStarted(frame.time_ms));
        wait_gate(&self.gate);
        self.signals.push(Signal::ReadFinished(self.reads));
        Ok(reading(self.reads))
    }
}

pub(crate) fn gated_reader_factory(
    signals: Arc<Signals>,
    gate: Arc<(Mutex<bool>, Condvar)>,
) -> Box<dyn FnOnce() -> Box<dyn Reader> + Send> {
    Box::new(move || {
        Box::new(GatedReader {
            reads: 0,
            signals,
            gate,
        })
    })
}

pub(crate) fn reading(n: usize) -> Reading {
    Reading {
        hud: cardsim_nerve::Hud {
            my_life: Some(i16::try_from(n % 30).unwrap_or(0)),
            ..cardsim_nerve::Hud::default()
        },
        hand: None,
        board: None,
        crests: None,
        turn_button: TurnButton { green_ring: false },
    }
}

/// ゲート。開くまで待たせる。
pub(crate) fn gate() -> Arc<(Mutex<bool>, Condvar)> {
    Arc::new((Mutex::new(false), Condvar::new()))
}

/// ゲートを開き、待っている側をすべて起こす。
pub(crate) fn open_gate(gate: &Arc<(Mutex<bool>, Condvar)>) {
    let (lock, ready) = &**gate;
    *lock.lock().expect("the gate lock") = true;
    ready.notify_all();
}

/// ゲートが開くまで待つ。詰まったら、テストを固まらせずに `GUARD` で落とす。
fn wait_gate(gate: &Arc<(Mutex<bool>, Condvar)>) {
    let (lock, ready) = &**gate;
    let open = lock.lock().expect("the gate lock");
    let (open, timeout) = ready
        .wait_timeout_while(open, GUARD, |open| !*open)
        .expect("the gate lock");
    assert!(
        *open && !timeout.timed_out(),
        "the gate was not opened within {GUARD:?}"
    );
}

/// `serve` のスレッドの終了を `GUARD` まで待つ。時間内に終了しなければテストを失敗させる。
pub(crate) fn join_served(served: std::thread::JoinHandle<()>) {
    let deadline = std::time::Instant::now() + GUARD;
    while !served.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "serve did not return within {GUARD:?}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    served.join().expect("serve returns without a panic");
}

/// 書き出しの先。ゲート・失敗・容量を切り替えられる。
pub(crate) struct Sink {
    pub buffer: Arc<Buffer>,
    /// これを超える書き込みは失敗する。
    pub max_bytes: Option<usize>,
    /// 最初の1回の書き込みを、開くまで待たせる。
    pub gate: Option<Arc<(Mutex<bool>, Condvar)>>,
    /// この回数の書き込みまでは受け付け、次から失敗する。
    pub fail_after: Option<usize>,
    /// 失敗する書き込みを、開くまで待たせる。
    pub fail_gate: Option<Arc<(Mutex<bool>, Condvar)>>,
    pub writes: usize,
}

impl Sink {
    pub(crate) fn new(buffer: Arc<Buffer>, max_bytes: Option<usize>) -> Self {
        Self {
            buffer,
            max_bytes,
            gate: None,
            fail_after: None,
            fail_gate: None,
            writes: 0,
        }
    }

    pub(crate) fn gated(buffer: Arc<Buffer>, gate: Arc<(Mutex<bool>, Condvar)>) -> Self {
        Self {
            gate: Some(gate),
            ..Self::new(buffer, None)
        }
    }

    pub(crate) fn failing_after_gate(
        buffer: Arc<Buffer>,
        writes: usize,
        gate: Arc<(Mutex<bool>, Condvar)>,
    ) -> Self {
        Self {
            fail_after: Some(writes),
            fail_gate: Some(gate),
            ..Self::new(buffer, None)
        }
    }
}

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if let Some(gate) = self.gate.take() {
            wait_gate(&gate);
        }
        if self
            .fail_after
            .is_some_and(|allowed| self.writes >= allowed)
        {
            if let Some(gate) = &self.fail_gate {
                wait_gate(gate);
            }
            return Err(std::io::Error::other("the reader of the output closed"));
        }
        self.writes += 1;
        let mut buffer = self.buffer.bytes.lock().expect("the buffer lock");
        if let Some(max_bytes) = self.max_bytes
            && buffer.len() + bytes.len() > max_bytes
        {
            return Err(std::io::Error::other("the reader of the output closed"));
        }
        buffer.extend_from_slice(bytes);
        drop(buffer);
        self.buffer.changed.notify_all();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(crate) fn frame(value: u8, time_ms: u64) -> Frame {
    Frame {
        width: 2,
        height: 2,
        rgba: vec![value; 16],
        time_ms,
    }
}

/// 変わるフレームを `count` 枚。間隔の保存（`max_gap_ms`）で全部が選ばれる時刻にする。
pub(crate) fn changing_frames(count: usize) -> Vec<Frame> {
    (0..count)
        .map(|i| {
            // 隣り合うフレームの差を、変化の判定のしきい値より十分大きくする。
            let value = u8::try_from((i % 5) * 50 + 10).unwrap_or(10);
            frame(value, (i as u64) * 100)
        })
        .collect()
}

pub(crate) fn base_config() -> ServeConfig {
    ServeConfig {
        heartbeat_ms: 10,
        max_gap_ms: 1,
        ..ServeConfig::default()
    }
}

/// `serve` を別のスレッドで回す。終わりは返るのを待つ側で確かめる。
pub(crate) fn start_serve(
    input: PipeInput,
    output: Arc<Buffer>,
    log: Arc<Buffer>,
    capture: Box<dyn Capture>,
    reader: Box<dyn FnOnce() -> Box<dyn Reader> + Send>,
    clock: Arc<dyn Clock>,
    config: ServeConfig,
) -> std::thread::JoinHandle<()> {
    let output = Sink::new(output, None);
    let log = Sink::new(log, None);
    let stage = test_stage(&config);
    std::thread::spawn(move || {
        serve(
            Box::new(BufReader::new(input)),
            Box::new(output),
            Box::new(log),
            capture,
            stage,
            reader,
            clock,
            config,
        );
    })
}

/// テストの入力。送られた行を順に返し、送り手が落ちたらEOFにする。
pub(crate) struct PipeInput {
    rx: Receiver<Vec<u8>>,
    buffer: Vec<u8>,
    position: usize,
}

impl Read for PipeInput {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if self.position < self.buffer.len() {
                let n = (self.buffer.len() - self.position).min(out.len());
                out[..n].copy_from_slice(&self.buffer[self.position..self.position + n]);
                self.position += n;
                return Ok(n);
            }
            match self.rx.recv() {
                Ok(chunk) => {
                    self.buffer = chunk;
                    self.position = 0;
                }
                Err(_) => return Ok(0),
            }
        }
    }
}

pub(crate) fn pipe() -> (Sender<Vec<u8>>, PipeInput) {
    let (tx, rx) = std::sync::mpsc::channel();
    (
        tx,
        PipeInput {
            rx,
            buffer: Vec::new(),
            position: 0,
        },
    )
}

pub(crate) fn lines(text: &str) -> Vec<EyeLine> {
    text.split_inclusive('\n')
        .map(|line| read_event(line).unwrap_or_else(|error| panic!("{error}: {line:?}")))
        .collect()
}

pub(crate) fn statuses(lines: &[EyeLine]) -> Vec<&Status> {
    lines
        .iter()
        .filter_map(|line| match &line.event {
            Event::Status(status) => Some(status),
            _ => None,
        })
        .collect()
}

pub(crate) fn readings(lines: &[EyeLine]) -> Vec<&Reading> {
    lines
        .iter()
        .filter_map(|line| match &line.event {
            Event::Reading(reading) => Some(reading),
            _ => None,
        })
        .collect()
}
