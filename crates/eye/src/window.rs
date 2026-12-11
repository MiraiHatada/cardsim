//! 本物の窓の撮影。窓口の `Capture` に、窓を探して撮る所を結びつける。
//!
//! `serve` はこの型を撮影の元として受け取る。
//! `HWND` はスレッドをまたげない型なので、生の値（`isize`）を持ち、撮るときに組み直す。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cardsim_vision::serve::{Capture, CaptureError, Captured, Clock, Frame, SystemClock};

use crate::capture;

/// 本物の窓の撮影。`capture::find_window_state` と `capture::grab_with_fallback` を包む。
pub struct WindowSource {
    process: String,
    title: Option<String>,
    interval: std::time::Duration,
    hwnd: Option<isize>,
    /// フレームの時刻の基準。`serve` が始めた時点を `set_start` で受け取る。
    started: Option<Duration>,
    last: Option<Duration>,
    /// 終わりの印。撮る間隔の待ちの途中でも見る。
    halt: Option<Arc<AtomicBool>>,
    /// 命令が届いたことを知らせる印。撮る間隔の待ちの途中でも見る。
    wake: Option<Arc<AtomicBool>>,
    /// 今の時刻と待ち。製品は壁時計、テストはテストが進める時計。
    clock: Arc<dyn Clock>,
}

/// 撮る間隔の待ちを区切る長さ。区切りのたびに終わりの印と命令の合図を見る。
const WAIT_SLICE: std::time::Duration = std::time::Duration::from_millis(20);

impl WindowSource {
    pub fn new(process: &str, title: Option<String>) -> Self {
        Self {
            process: process.to_string(),
            title,
            interval: std::time::Duration::from_millis(1000),
            hwnd: None,
            started: None,
            last: None,
            halt: None,
            wake: None,
            clock: Arc::new(SystemClock::new()),
        }
    }

    /// 終わりの印が立っているか。
    fn halted(&self) -> bool {
        self.halt
            .as_ref()
            .is_some_and(|halt| halt.load(Ordering::Acquire))
    }

    /// 前の撮影の予定から間隔がたつまで待つ。予定の時刻を次の起点にする。
    ///
    /// 間隔が長くても、終わりの印が立ったら待つのをやめる。
    /// 待ちは [`WAIT_SLICE`] で区切り、区切りのたびに終わりの印と命令の合図を見る。
    /// 命令が届いたら [`CaptureError::Interrupted`] を返し、`serve` が命令を処理してから待ち直す。
    /// 時計が進まない間は待ち続ける。
    fn wait(&mut self) -> Result<(), CaptureError> {
        if let Some(last) = self.last {
            let deadline = last + self.interval;
            while !self.halted() {
                if self
                    .wake
                    .as_ref()
                    .is_some_and(|wake| wake.swap(false, Ordering::AcqRel))
                {
                    return Err(CaptureError::Interrupted);
                }
                let now = self.clock.now();
                if now >= deadline {
                    break;
                }
                // 区切りの期限を絶対時刻で渡す。時計が先に進んでから待ちに入っても、区切りを過ぎていればすぐ返る。
                self.clock.wait_until(deadline.min(now + WAIT_SLICE));
            }
        }
        let now = self.clock.now();
        // 起きた時刻を起点にすると、待ちの粒度（Windows で約15ms）の遅れが毎回足される。
        // 1間隔より遅れたら、続けて撮って追いつかず、今を起点にし直す。
        self.last = Some(match self.last {
            Some(last) if now < last + self.interval * 2 => last + self.interval,
            _ => now,
        });
        Ok(())
    }
}

fn hwnd_of(raw: isize) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(raw as *mut std::ffi::c_void)
}

/// 撮れなかった理由を、`serve` の状態に写す理由にする。
fn capture_error(error: capture::GrabError) -> CaptureError {
    match error {
        capture::GrabError::Minimized => CaptureError::WindowMinimized,
        capture::GrabError::NotVisible => CaptureError::WindowNotFound,
        capture::GrabError::Failed(message) => CaptureError::CaptureFailed(message),
    }
}

impl Capture for WindowSource {
    fn next(&mut self) -> Result<Captured, CaptureError> {
        if self.halted() {
            return Err(CaptureError::Stopped);
        }
        self.wait()?;
        if self.halted() {
            return Err(CaptureError::Stopped);
        }
        if self.hwnd.is_none() {
            // 撮れる窓が無いとき、見つからないのか最小化されているのかを分けて返す。
            match capture::find_window_state(&self.process, self.title.as_deref()) {
                capture::WindowState::Found(hwnd) => self.hwnd = Some(hwnd.0 as isize),
                capture::WindowState::Minimized => {
                    return Err(CaptureError::WindowMinimized);
                }
                capture::WindowState::Missing => return Err(CaptureError::WindowNotFound),
            }
        }
        let hwnd = hwnd_of(self.hwnd.expect("the window was found"));
        match capture::grab_with_fallback(hwnd) {
            Ok(grabbed) => Ok(Captured {
                frame: Frame {
                    width: grabbed.frame.width,
                    height: grabbed.frame.height,
                    rgba: grabbed.frame.rgba,
                    time_ms: self.started.map_or(0, |started| {
                        u64::try_from(self.clock.now().saturating_sub(started).as_millis())
                            .unwrap_or(u64::MAX)
                    }),
                },
                screen_copied: grabbed.screen_copied,
            }),
            Err(error) => {
                // 撮れなくなったら、次の回で窓を探し直す。最小化は文字列でなく型で受ける。
                self.hwnd = None;
                Err(capture_error(error))
            }
        }
    }

    fn set_interval(&mut self, ms: u64) {
        self.interval = std::time::Duration::from_millis(ms.max(1));
    }

    fn select_window(&mut self, title: &str) {
        self.title = (!title.is_empty()).then(|| title.to_string());
        self.hwnd = None;
    }

    fn prepare(&mut self) {
        // ゲームとプロセッサを取り合わないよう、撮影のスレッドの優先度を下げる。
        capture::lower_thread_priority();
    }

    fn set_halt(&mut self, halt: Arc<AtomicBool>) {
        self.halt = Some(halt);
    }

    fn set_command_wake(&mut self, wake: Arc<AtomicBool>) {
        self.wake = Some(wake);
    }

    fn set_clock(&mut self, clock: Arc<dyn Clock>) {
        self.clock = clock;
    }

    fn set_start(&mut self, start: Duration) {
        self.started = Some(start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Condvar, Mutex};

    /// テストが進める時計。
    struct ManualClock {
        state: Mutex<ManualClockState>,
        changed: Condvar,
    }

    struct ManualClockState {
        now: Duration,
        woken: bool,
        /// `notify` の回数。待ちに入った時と比べて、増えていれば一度切り上げる。
        notice: u64,
        /// `wait_until` が待ちに入った回数。
        entries: u64,
    }

    /// 詰まったときに落とすための待ちの上限。結果はこの長さに懸からない。
    const GUARD: Duration = Duration::from_secs(10);

    impl ManualClock {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(ManualClockState {
                    now: Duration::ZERO,
                    woken: false,
                    notice: 0,
                    entries: 0,
                }),
                changed: Condvar::new(),
            })
        }

        fn advance(&self, ms: u64) {
            let mut state = self.state.lock().expect("the clock lock");
            state.now += Duration::from_millis(ms);
            self.changed.notify_all();
        }

        fn now_ms(&self) -> u64 {
            u64::try_from(self.state.lock().expect("the clock lock").now.as_millis())
                .unwrap_or(u64::MAX)
        }

        fn wait_for_entries(&self, count: u64, limit: Duration) -> bool {
            let state = self.state.lock().expect("the clock lock");
            let (state, _) = self
                .changed
                .wait_timeout_while(state, limit, |state| state.entries < count)
                .expect("the clock lock");
            state.entries >= count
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
            state.entries += 1;
            self.changed.notify_all();
            while !state.woken && state.now < at && state.notice == notice {
                state = self.changed.wait(state).expect("the clock lock");
            }
        }

        fn notify(&self) {
            let mut state = self.state.lock().expect("the clock lock");
            state.notice = state.notice.wrapping_add(1);
            self.changed.notify_all();
        }

        fn wake(&self) {
            self.state.lock().expect("the clock lock").woken = true;
            self.changed.notify_all();
        }
    }

    /// 撮る間隔が長くても、終わりの印が立ったら区切りの待ちから返る。
    #[test]
    fn a_long_capture_interval_stops_waiting_for_the_halt() {
        let clock = ManualClock::new();
        let halt = Arc::new(AtomicBool::new(false));
        let mut source = WindowSource::new(capture::DEFAULT_PROCESS, None);
        source.set_clock(clock.clone());
        source.set_halt(halt.clone());
        source.set_interval(5_000);
        // 1回目の待ちは無い。2回目の待ちは20ミリ秒の区切りで待つ。
        source.wait().expect("the first wait returns");
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let result = source.wait();
            done_tx.send(()).expect("the signal");
            (source, result)
        });
        // 区切り1つ目に入る。
        assert!(
            clock.wait_for_entries(1, GUARD),
            "the wait starts at a slice"
        );
        clock.advance(20);
        // 区切り2つ目に入る。ここまでが間隔の途中。
        assert!(
            clock.wait_for_entries(2, GUARD),
            "the wait starts at the next slice"
        );
        // 間隔の途中（40ミリ秒）で印を立て、区切りだけ進める。時計は起こさない。
        halt.store(true, Ordering::Release);
        clock.advance(20);
        assert!(
            done_rx.recv_timeout(GUARD).is_ok(),
            "the wait returns at the slice, not at the interval end"
        );
        let (source, result) = waiter.join().expect("the wait returns");
        assert!(result.is_ok());
        assert!(source.halted());
        assert_eq!(clock.now_ms(), 40, "the wait did not run to the interval");
    }

    /// 起きるのが遅れても次の予定はずれず、1間隔より遅れたら今を起点にし直す。
    #[test]
    fn a_late_wake_keeps_the_capture_schedule() {
        let clock = ManualClock::new();
        let mut source = WindowSource::new(capture::DEFAULT_PROCESS, None);
        source.set_clock(clock.clone());
        source.set_interval(250);
        source.wait().expect("the first wait returns");
        assert_eq!(source.last, Some(Duration::ZERO));
        // 予定の250より15遅れて起きても、次の起点は250。
        clock.advance(265);
        source.wait().expect("the second wait returns");
        assert_eq!(source.last, Some(Duration::from_millis(250)));
        clock.advance(250);
        source.wait().expect("the third wait returns");
        assert_eq!(source.last, Some(Duration::from_millis(500)));
        // 予定の750を2間隔以上過ぎた1200では、今を起点にする。
        clock.advance(685);
        source.wait().expect("the late wait returns");
        assert_eq!(source.last, Some(Duration::from_millis(1200)));
    }

    /// 待ちの途中で命令の合図が立つと、間隔を待ち切らずに `Interrupted` を返す。
    #[test]
    fn a_command_wake_interrupts_the_interval_wait() {
        let clock = ManualClock::new();
        let wake = Arc::new(AtomicBool::new(false));
        let mut source = WindowSource::new(capture::DEFAULT_PROCESS, None);
        source.set_clock(clock.clone());
        source.set_command_wake(wake.clone());
        source.set_interval(5_000);
        source.wait().expect("the first wait returns");
        let base = source.last;
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let result = source.wait();
            done_tx.send(()).expect("the signal");
            (source, result)
        });
        assert!(
            clock.wait_for_entries(1, GUARD),
            "the wait starts at a slice"
        );
        clock.advance(20);
        assert!(
            clock.wait_for_entries(2, GUARD),
            "the wait starts at the next slice"
        );
        // 命令が届いた印を立て、命令の側から時計を一度起こす。
        wake.store(true, Ordering::Release);
        clock.notify();
        assert!(
            done_rx.recv_timeout(GUARD).is_ok(),
            "the wait returns at the wake, not at the interval end"
        );
        let (source, result) = waiter.join().expect("the wait returns");
        assert_eq!(result, Err(CaptureError::Interrupted));
        assert_eq!(clock.now_ms(), 20, "the wait did not run to the interval");
        assert!(
            !wake.load(Ordering::Acquire),
            "the wake is consumed before the command is processed"
        );
        assert_eq!(source.last, base, "the interrupted wait keeps its base");
    }

    /// 最小化は型で受け、状態 `WindowMinimized` に写す。見つからないのとは分ける。
    #[test]
    fn a_minimized_window_is_not_a_missing_window() {
        assert_eq!(
            capture_error(capture::GrabError::Minimized),
            CaptureError::WindowMinimized
        );
        assert_eq!(
            capture_error(capture::GrabError::NotVisible),
            CaptureError::WindowNotFound
        );
    }
}
