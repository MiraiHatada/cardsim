//! 目が書く行から、連番の欠けと、目が固まっていないかを調べる。
//!
//! 封筒の連番は目が起動するたびに0から始まる。
//! 書き出しの待ち行列で捨てられた読みは、連番の欠けになる。型にできなかった行も欠けに数える。
//! 生きている印は、印が来た時刻と、撮れたフレームの時刻・扱い終えたフレームの時刻の進みで見る。
//! 撮れた時刻が処理の時刻より先にあり（処理を待つフレームがあり）、処理の時刻が一定時間進まないときだけ、読み手が固まったとみなす。

use cardsim_nerve::{Event, EyeLine};
use std::time::Duration;

/// 生きている印がこの長さ来なければ、プロセスが固まったとみなす。
pub(crate) const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);

/// 処理を待つフレームがあるまま、印に載る処理の時刻がこの長さ進まなければ、読み手が固まったとみなす。
pub(crate) const PROGRESS_TIMEOUT: Duration = Duration::from_secs(30);

/// 固まったとみなした理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hang {
    /// 生きている印が来ない。
    Silent,
    /// 処理を待つフレームがあるのに、印に載る処理の時刻が進まない。
    Stuck,
}

/// 目が起動してから届いた行の、連番と生きている印。
pub(crate) struct Link {
    /// 次に来るはずの連番。
    next_seq: u64,
    /// 最後に印が来た時刻。
    last_beat: Duration,
    /// 最後に印へ載った、撮れたフレームの時刻。
    captured: Option<u64>,
    /// 扱い終えたとみなすフレームの時刻。印に載った値で進め、`start` を送った時は撮れた時刻まで進める。
    processed: Option<u64>,
    /// 処理の停滞を数え始めた時刻。処理の時刻が進んだ時、処理を待つフレームが現れた時、読みが届いた時、`start` を送った時に置き直す。
    stall_from: Duration,
    /// 処理の停滞を見るか。`start` を送ってから `stop` を送るまで見る。
    progress: bool,
}

impl Link {
    /// 握手の連番を受け取って作る。時刻の起点は目のプロセスを起こした時。
    pub(crate) fn new(started: Duration, handshake_seq: u64) -> Self {
        Self {
            next_seq: handshake_seq.saturating_add(1),
            last_beat: started,
            captured: None,
            processed: None,
            stall_from: started,
            progress: false,
        }
    }

    /// 1件を読む。戻り値は、この行の前に飛んだ連番の数。
    pub(crate) fn event(&mut self, line: &EyeLine, at: Duration) -> u64 {
        let seq = line.envelope.seq;
        let missing = seq.saturating_sub(self.next_seq);
        if seq >= self.next_seq {
            self.next_seq = seq.saturating_add(1);
        }
        match &line.event {
            Event::Heartbeat(heartbeat) => {
                self.last_beat = at;
                let was_waiting = self.has_waiting_frame();
                if let Some(captured) = heartbeat.last_captured_ms
                    && self.captured.is_none_or(|current| captured > current)
                {
                    self.captured = Some(captured);
                }
                if let Some(frame) = heartbeat.last_frame_ms
                    && self.processed.is_none_or(|processed| frame > processed)
                {
                    self.processed = Some(frame);
                    self.stall_from = at;
                } else if !was_waiting && self.has_waiting_frame() {
                    // 処理を待つフレームが無かった間は数えない。現れた時から数える。
                    self.stall_from = at;
                }
            }
            // 読みが届いた＝読み手が動いている。フレームの時刻は次の印で見る。
            Event::Reading(_) => self.stall_from = at,
            Event::Scene(_)
            | Event::Status(_)
            | Event::Handshake(_)
            | Event::Error(_)
            | Event::Unknown { .. } => {}
        }
        missing
    }

    /// 処理の停滞を見始める。`start` を送った時に呼ぶ。
    pub(crate) fn arm_progress(&mut self, at: Duration) {
        self.progress = true;
        self.stall_from = at;
        // この `start` より前に撮れたフレームは、停滞に数えない。
        // 窓が無いまま `start` したときに、前の撮影で残った処理待ちを固まりと間違えないため。
        if self.captured.is_some() {
            self.processed = self.captured;
        }
    }

    /// 処理の停滞を見るのをやめる。`stop` を送った時に呼ぶ。
    pub(crate) fn disarm_progress(&mut self) {
        self.progress = false;
    }

    /// 処理を待つフレームがあるか。
    fn has_waiting_frame(&self) -> bool {
        match (self.captured, self.processed) {
            (Some(captured), Some(processed)) => captured > processed,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// 固まったとみなすなら、その理由。
    pub(crate) fn hang(&self, now: Duration) -> Option<Hang> {
        if now.saturating_sub(self.last_beat) >= HEARTBEAT_TIMEOUT {
            return Some(Hang::Silent);
        }
        if self.progress
            && self.has_waiting_frame()
            && now.saturating_sub(self.stall_from) >= PROGRESS_TIMEOUT
        {
            return Some(Hang::Stuck);
        }
        None
    }

    /// 次に固まったとみなすかどうかを確かめる時刻。
    pub(crate) fn next_deadline(&self) -> Duration {
        let beat = self.last_beat.saturating_add(HEARTBEAT_TIMEOUT);
        if self.progress && self.has_waiting_frame() {
            beat.min(self.stall_from.saturating_add(PROGRESS_TIMEOUT))
        } else {
            beat
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardsim_nerve::{Envelope, Heartbeat};

    fn line(seq: u64, event: Event) -> EyeLine {
        EyeLine {
            envelope: Envelope { seq, time_ms: 0 },
            event,
        }
    }

    fn heartbeat(seq: u64, processed: Option<u64>, captured: Option<u64>) -> EyeLine {
        line(
            seq,
            Event::Heartbeat(Heartbeat {
                last_frame_ms: processed,
                last_captured_ms: captured,
            }),
        )
    }

    #[test]
    fn a_missing_sequence_number_is_counted_once() {
        let mut link = Link::new(Duration::ZERO, 0);
        assert_eq!(
            link.event(&heartbeat(1, None, None), Duration::from_millis(10)),
            0
        );
        assert_eq!(
            link.event(&heartbeat(3, None, None), Duration::from_millis(20)),
            1
        );
        assert_eq!(
            link.event(&heartbeat(4, None, None), Duration::from_millis(30)),
            0
        );
    }

    #[test]
    fn a_line_before_the_handshake_does_not_move_the_sequence_backwards() {
        let mut link = Link::new(Duration::ZERO, 0);
        assert_eq!(
            link.event(&heartbeat(0, None, None), Duration::from_millis(10)),
            0
        );
        assert_eq!(
            link.event(&heartbeat(2, None, None), Duration::from_millis(20)),
            1
        );
    }

    #[test]
    fn the_heartbeat_timeout_starts_at_the_process_start() {
        let link = Link::new(Duration::ZERO, 0);
        assert_eq!(
            link.hang(
                HEARTBEAT_TIMEOUT
                    .checked_sub(Duration::from_millis(1))
                    .expect("the timeout is longer than a millisecond")
            ),
            None
        );
        assert_eq!(link.hang(HEARTBEAT_TIMEOUT), Some(Hang::Silent));
    }

    #[test]
    fn a_heartbeat_pushes_the_timeout_forward() {
        let mut link = Link::new(Duration::ZERO, 0);
        let at = Duration::from_secs(5);
        link.event(&heartbeat(1, None, None), at);
        assert_eq!(link.next_deadline(), at.saturating_add(HEARTBEAT_TIMEOUT));
        assert_eq!(
            link.hang(at.saturating_add(HEARTBEAT_TIMEOUT)),
            Some(Hang::Silent)
        );
    }

    #[test]
    fn the_progress_timeout_is_only_watched_after_start() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.event(&heartbeat(1, Some(100), Some(100)), Duration::ZERO);
        link.arm_progress(Duration::from_secs(1));
        // `start` の後に撮れたフレームが、処理されないまま残っている。
        // 処理を待つフレームは10秒目に現れるので、40秒目に固まりとみなす。
        for (seq, at) in (2u64..).zip([10, 19, 28, 37]) {
            link.event(
                &heartbeat(seq, Some(100), Some(200)),
                Duration::from_secs(at),
            );
        }
        assert_eq!(link.hang(Duration::from_secs(39)), None);
        assert_eq!(link.hang(Duration::from_secs(40)), Some(Hang::Stuck));
        link.disarm_progress();
        assert_eq!(link.hang(Duration::from_secs(40)), None);
    }

    #[test]
    fn a_processed_time_that_stands_still_is_a_stall() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        for (seq, at_ms) in (1u64..).zip([0, 9_000, 18_000, 27_000]) {
            let at = Duration::from_millis(at_ms);
            link.event(&heartbeat(seq, Some(100), Some(200)), at);
            assert_eq!(link.hang(at), None);
        }
        assert_eq!(link.hang(PROGRESS_TIMEOUT), Some(Hang::Stuck));
    }

    #[test]
    fn a_processed_time_that_moves_pushes_the_stall_forward() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        let second = Duration::from_secs;
        link.event(&heartbeat(1, Some(100), Some(300)), Duration::ZERO);
        link.event(&heartbeat(2, Some(200), Some(300)), second(9));
        link.event(&heartbeat(3, Some(200), Some(300)), second(18));
        link.event(&heartbeat(4, Some(200), Some(300)), second(27));
        assert_eq!(link.hang(second(36)), None);
        link.event(&heartbeat(5, Some(200), Some(300)), second(36));
        assert_eq!(link.hang(second(39)), Some(Hang::Stuck));
    }

    #[test]
    fn a_window_that_never_captures_is_not_a_stalled_reader() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        for (seq, at) in (1u64..).zip([10, 19, 28, 37, 46, 55, 64]) {
            link.event(&heartbeat(seq, None, None), Duration::from_secs(at));
        }
        assert_eq!(link.hang(Duration::from_secs(64)), None);
    }

    #[test]
    fn a_reader_that_stalls_while_the_window_is_gone_is_stopped_when_captures_return() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        // 窓が無い間は、撮れた時刻が進まない。
        link.event(&heartbeat(1, None, None), Duration::from_secs(10));
        // 窓が戻って撮れた時刻だけが進み、処理の時刻は進まない。
        // 処理を待つフレームは20秒目に現れる。そこから30秒で固まりとみなす。
        for (seq, at) in (2u64..).zip([20, 29, 38, 47]) {
            link.event(&heartbeat(seq, None, Some(100)), Duration::from_secs(at));
        }
        assert_eq!(link.hang(Duration::from_secs(49)), None);
        assert_eq!(link.hang(Duration::from_secs(50)), Some(Hang::Stuck));
    }

    #[test]
    fn a_reader_that_stalls_after_start_before_the_window_appears_is_stopped() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        link.event(&heartbeat(1, None, None), Duration::from_secs(10));
        link.event(&heartbeat(2, None, None), Duration::from_secs(20));
        // 窓が現れて撮れたが、読み手は処理しない。
        for (seq, at) in (3u64..).zip([21, 30, 39, 48]) {
            link.event(&heartbeat(seq, None, Some(100)), Duration::from_secs(at));
        }
        assert_eq!(link.hang(Duration::from_secs(50)), None);
        assert_eq!(link.hang(Duration::from_secs(51)), Some(Hang::Stuck));
    }

    #[test]
    fn the_stall_is_counted_from_when_a_frame_starts_to_wait() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        // `start` から30秒たつまで窓が無い。
        for (seq, at) in (1u64..).zip([9, 18, 27]) {
            link.event(&heartbeat(seq, None, None), Duration::from_secs(at));
        }
        // 窓が戻って1枚目を撮った。読み手はまだ1秒しか持っていない。
        link.event(&heartbeat(4, None, Some(30_000)), Duration::from_secs(30));
        link.event(&heartbeat(5, None, Some(30_000)), Duration::from_secs(31));
        assert_eq!(link.hang(Duration::from_secs(31)), None);
        assert_eq!(link.next_deadline(), Duration::from_secs(41));
    }

    #[test]
    fn a_healthy_eye_is_not_stopped() {
        let mut link = Link::new(Duration::ZERO, 0);
        link.arm_progress(Duration::ZERO);
        // フレームは9秒目と45秒目の印に現れ、どちらもその印の時点で処理されている。
        // 9秒目から45秒目までは、撮れた時刻と処理の時刻が同じ（待っているフレームが無い）。
        for (seq, at) in (1u64..).zip([9, 18, 27, 36, 39]) {
            link.event(
                &heartbeat(seq, Some(100), Some(100)),
                Duration::from_secs(at),
            );
            assert_eq!(link.hang(Duration::from_secs(at)), None);
        }
        assert_eq!(
            link.hang(Duration::from_secs(39)),
            None,
            "a frame is not waiting, so 30 seconds is not a stall"
        );
        link.event(&heartbeat(6, Some(200), Some(200)), Duration::from_secs(45));
        assert_eq!(link.hang(Duration::from_secs(45)), None);
    }
}
