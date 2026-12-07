#![expect(
    unsafe_code,
    reason = "the Windows time API is called through unsafe extern"
)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millis: u16,
}

impl LocalTime {
    #[cfg(windows)]
    pub fn now() -> Self {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        // SAFETY: `GetLocalTime` は引数を取らず、現在のローカル時刻を返すだけ。
        let st = unsafe { GetLocalTime() };
        Self {
            year: st.wYear,
            month: st.wMonth,
            day: st.wDay,
            hour: st.wHour,
            minute: st.wMinute,
            second: st.wSecond,
            millis: st.wMilliseconds,
        }
    }

    #[cfg(not(windows))]
    pub fn now() -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        let dur = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let secs = dur.as_secs();
        let millis = dur.subsec_millis() as u16;
        let days = secs / 86_400;
        let rem = secs % 86_400;
        let hour = (rem / 3600) as u16;
        let minute = ((rem % 3600) / 60) as u16;
        let second = (rem % 60) as u16;
        let (year, month, day) = civil_from_days(days as i64);
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            millis,
        }
    }

    pub fn file_name(&self) -> String {
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millis
        )
    }

    pub fn iso(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.millis
        )
    }
}

#[cfg(not(windows))]
fn civil_from_days(z: i64) -> (u16, u16, u16) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = i64::from(yoe) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as u16, m as u16, d as u16)
}

/// 1970-01-01からの日数（Howard Hinnant の `days_from_civil`）。月は1から12。
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// ファイル名の時刻 `YYYYMMDD-HHMMSS-mmm` を、1970-01-01 00:00:00（ローカル時刻）からのミリ秒にする。
/// 秒より細かい桁が無い古い名前は `None`。
/// 並びと差だけに使うので、時差は参照しない。
pub fn parse_file_name(name: &str) -> Option<u64> {
    let mut parts = name.split('-');
    let date = parts.next()?;
    let time = parts.next()?;
    let millis = parts.next()?;
    if date.len() != 8 || time.len() != 6 || millis.len() != 3 {
        return None;
    }
    if !date.bytes().all(|byte| byte.is_ascii_digit())
        || !time.bytes().all(|byte| byte.is_ascii_digit())
        || !millis.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let number = |text: &str| -> Option<i64> { text.parse().ok() };
    let year = number(&date[0..4])?;
    let month = number(&date[4..6])?;
    let day = number(&date[6..8])?;
    let hour = number(&time[0..2])?;
    let minute = number(&time[2..4])?;
    let second = number(&time[4..6])?;
    let millis = number(millis)?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let value = days * 86_400_000 + hour * 3_600_000 + minute * 60_000 + second * 1000 + millis;
    u64::try_from(value).ok()
}

pub fn now_pair() -> (String, String) {
    let t = LocalTime::now();
    (t.file_name(), t.iso())
}

pub fn file_timestamp() -> String {
    LocalTime::now().file_name()
}

pub fn iso_timestamp() -> String {
    LocalTime::now().iso()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_name_reads_as_a_time() {
        let a = parse_file_name("20261018-151652-023").expect("a frame name");
        let b = parse_file_name("20261018-151652-024").expect("a frame name");
        let next_day = parse_file_name("20261019-000000-000").expect("a frame name");
        assert_eq!(b - a, 1);
        assert_eq!(next_day - b, 8 * 3_600_000 + 43 * 60_000 + 7 * 1000 + 976);
        // 同じ時刻に保存した2枚目の `-2` は、時刻の部分だけを読む。
        assert_eq!(parse_file_name("20261018-151652-023-2"), Some(a));
    }

    #[test]
    fn a_name_without_a_time_is_not_read() {
        for name in [
            "20261018-151652",
            "20261018-15165x-023",
            "20261318-151652-023",
            "test8",
            "20261018-251652-023",
        ] {
            assert_eq!(parse_file_name(name), None, "{name}");
        }
    }
}
