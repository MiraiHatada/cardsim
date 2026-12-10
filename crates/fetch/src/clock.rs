//! 取得の時刻の書式。どれもUTC。

use std::time::{SystemTime, UNIX_EPOCH};

/// UNIX時刻（秒とマイクロ秒）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Instant {
    pub seconds: i64,
    pub micros: u32,
}

impl Instant {
    pub(crate) fn now() -> Instant {
        Instant::of(SystemTime::now())
    }

    pub(crate) fn of(time: SystemTime) -> Instant {
        match time.duration_since(UNIX_EPOCH) {
            Ok(since) => Instant {
                seconds: since.as_secs() as i64,
                micros: since.subsec_micros(),
            },
            Err(before) => {
                let back = before.duration();
                let mut seconds = -(back.as_secs() as i64);
                let mut micros = back.subsec_micros();
                if micros > 0 {
                    seconds -= 1;
                    micros = 1_000_000 - micros;
                }
                Instant { seconds, micros }
            }
        }
    }

    /// `2026-11-16T12:34:56.123456+00:00`。マイクロ秒が0なら小数を書かない。
    pub(crate) fn iso(self) -> String {
        let (date, h, m, s) = civil(self.seconds);
        if self.micros == 0 {
            format!("{date}T{h:02}:{m:02}:{s:02}+00:00")
        } else {
            format!("{date}T{h:02}:{m:02}:{s:02}.{:06}+00:00", self.micros)
        }
    }

    /// `2026-11-16T123456Z`（FAQの取得の時刻）。
    pub(crate) fn compact(self) -> String {
        let (date, h, m, s) = civil(self.seconds);
        format!("{date}T{h:02}{m:02}{s:02}Z")
    }
}

/// 日付（`YYYY-MM-DD`）と時・分・秒。
fn civil(seconds: i64) -> (String, i64, i64, i64) {
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // 1970-01-01からの日数を暦の日付にする（Howard Hinnantのdays_from_civilの逆）。
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        rest / 3600,
        rest % 3600 / 60,
        rest % 60,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formats_match_the_written_stamps() {
        // 2026-01-01T00:00:00Zは1767225600。
        let start = Instant {
            seconds: 1_767_225_600,
            micros: 0,
        };
        assert_eq!(start.iso(), "2026-01-01T00:00:00+00:00");
        assert_eq!(start.compact(), "2026-01-01T000000Z");
        // 2024-02-29T23:59:59.000042Z（うるう日）。
        let leap = Instant {
            seconds: 1_709_251_199,
            micros: 42,
        };
        assert_eq!(leap.iso(), "2024-02-29T23:59:59.000042+00:00");
        assert_eq!(
            Instant {
                seconds: 0,
                micros: 0
            }
            .iso(),
            "1970-01-01T00:00:00+00:00"
        );
    }
}
