//! 目のAPIが使う時計と、待っているスレッドを起こす合図。
//!
//! 製品は壁時計（[`SystemClock`]）を渡す。
//! テストはテストが進めた分だけ進む時計を渡すので、印の途絶・処理の停滞・止めるまでの待ちを、機械の混み具合ではなくテストの進め方で確かめられる。

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// 目のAPIが使う時計。
///
/// `now` は単調に進む時刻。
/// 待ちは期限で示すので、時計が先に進んでから待ちに入っても、期限を過ぎていればすぐ返る。
/// 待ちは `notify` でも切り上げるので、命令や読みが届いたことを待ちに知らせられる。
pub(crate) trait Clock: Send + Sync {
    /// 今の時刻。単調に進む。起点は実装が決める。
    fn now(&self) -> Duration;

    /// 合図の番号。待ちに入る前に読み、[`Clock::wait_until`] に渡す。
    ///
    /// 番号を読んだ後に `notify` があれば、待ちはすぐ返る。
    fn ticket(&self) -> u64;

    /// `ticket` の後に `notify` があるか、`at` を過ぎるまで待つ。
    fn wait_until(&self, ticket: u64, at: Duration);

    /// 待っているスレッドをすべて起こす。待つ側は次の `ticket` から待ち直す。
    fn notify(&self);
}

/// 壁時計。製品では `EyePort::start` が渡す。
pub(crate) struct SystemClock {
    origin: Instant,
    state: Mutex<u64>,
    ready: Condvar,
}

impl SystemClock {
    pub(crate) fn new() -> Self {
        Self {
            origin: Instant::now(),
            state: Mutex::new(0),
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

    fn ticket(&self) -> u64 {
        *self.state.lock().expect("the clock lock is not poisoned")
    }

    fn wait_until(&self, ticket: u64, at: Duration) {
        let state = self.state.lock().expect("the clock lock is not poisoned");
        let wait = at.saturating_sub(self.now());
        let _ = self
            .ready
            .wait_timeout_while(state, wait, |current| *current == ticket)
            .expect("the clock lock is not poisoned");
    }

    fn notify(&self) {
        let mut state = self.state.lock().expect("the clock lock is not poisoned");
        *state = state.wrapping_add(1);
        self.ready.notify_all();
    }
}
