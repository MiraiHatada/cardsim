//! 記録のファイル名に使うUTC時刻。
//!
//! `YYYY-MM-DDTHHMMSSZ` 形式（Windows のファイル名で使えないコロンを除く）を返す。
//! 必要な変換はUTCの日付と時刻に限られるため、日付クレートへの依存を避けて Howard Hinnant の `civil_from_days` で暦を変換する。

use std::time::{SystemTime, UNIX_EPOCH};

/// 呼び出し時のUTC時刻をファイル名用の `YYYY-MM-DDTHHMMSSZ` 形式で返す。
pub fn file_stamp() -> String {
    now_utc().replace(':', "")
}

/// 呼び出し時のUTC時刻を `YYYY-MM-DDTHH:MM:SSZ` 形式で返す。
fn now_utc() -> String {
    format_utc(SystemTime::now())
}

/// `time` をUTCの `YYYY-MM-DDTHH:MM:SSZ` 形式にする。
fn format_utc(time: SystemTime) -> String {
    let secs = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    };
    let days = secs.div_euclid(86_400);
    let second_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second_of_day / 3600,
        second_of_day / 60 % 60,
        second_of_day % 60
    )
}

/// UNIXエポックからの日数を `(year, month, day)` に変換する。先発グレゴリオ暦。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(secs: u64) -> String {
        format_utc(UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn known_instants() {
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(at(1_800_000_000), "2027-01-15T08:00:00Z");
    }

    #[test]
    fn file_stamp_has_no_colons() {
        assert!(!file_stamp().contains(':'));
        assert_eq!(file_stamp().len(), "2026-10-21T123456Z".len());
    }
}
