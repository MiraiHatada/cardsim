//! 時刻と待ち。`serve` と本物の窓の撮影が、ここから今の時刻と待ちを取る。
//!
//! 製品は壁時計（[`SystemClock`]）を渡す。
//! テストはテストが進めた分だけ進む時計を渡すので、印の間隔・撮る間隔・フレームの時刻の基準を、機械の混み具合ではなく合図で確かめられる。

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// `serve` と撮影の元が使う時計。
///
/// `now` は単調に進む時刻。
/// 使う側は `serve` の開始との差だけを見るので、起点は実装が決める。
/// 待ちは期限で示すので、時計が先に進んでから待ちに入っても、期限を過ぎていればすぐ返る。
pub trait Clock: Send + Sync {
    /// 今の時刻。単調に進む。起点は実装が決める。
    fn now(&self) -> Duration;
    /// `at` まで待つ。過ぎていたらすぐ返る。`wake` か `notify` が呼ばれたら、待ちを切り上げて返る。
    fn wait_until(&self, at: Duration);
    /// 待っている `wait_until` を一度だけ切り上げる。その後の待ちは普通に待つ。
    ///
    /// 撮影の元に命令が届いたことを知らせるために使う（終わりの `wake` とは違う）。
    fn notify(&self) {}
    /// 待っている `wait_until` をすべて切り上げる。終わりのときにだけ呼ぶ。
    ///
    /// 一度呼ぶと、その後の `wait_until` もすぐ返る（終わりに向かうスレッドだけが待つ）。
    fn wake(&self);
}

/// 壁時計。製品の `serve` が渡す。
pub struct SystemClock {
    origin: Instant,
    state: Mutex<Wake>,
    ready: Condvar,
}

#[derive(Default)]
struct Wake {
    woken: bool,
    /// `notify` の回数。待ちに入る前の値と比べて、増えていれば一度切り上げる。
    notice: u64,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
            state: Mutex::new(Wake::default()),
            ready: Condvar::new(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }

    fn wait_until(&self, at: Duration) {
        let state = self.state.lock().expect("the clock lock is not poisoned");
        if state.woken {
            return;
        }
        let notice = state.notice;
        let wait = at.saturating_sub(self.now());
        let _ = self
            .ready
            .wait_timeout_while(state, wait, |state| !state.woken && state.notice == notice)
            .expect("the clock lock is not poisoned");
    }

    fn notify(&self) {
        let mut state = self.state.lock().expect("the clock lock is not poisoned");
        state.notice = state.notice.wrapping_add(1);
        self.ready.notify_all();
    }

    fn wake(&self) {
        let mut state = self.state.lock().expect("the clock lock is not poisoned");
        state.woken = true;
        self.ready.notify_all();
    }
}
