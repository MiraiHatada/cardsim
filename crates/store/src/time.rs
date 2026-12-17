//! 利用者のDBの時刻。
//!
//! DBはUNIXの秒を持つ。画面に出す年月日時分は、手元の時刻帯に直す。
//! 時刻帯の計算はSQLiteにさせる（日付のクレートを持たない）。

use rusqlite::params;

use crate::open::{StoreRead, UserStore};

/// 手元の時刻帯での年月日時分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl UserStore {
    /// UNIXの秒 `seconds` を、手元の時刻帯の年月日時分に直す。
    pub fn local_time(&self, seconds: i64) -> Result<LocalTime, String> {
        self.read()?.local_time(seconds)
    }
}

impl StoreRead<'_> {
    /// UNIXの秒 `seconds` を、手元の時刻帯の年月日時分に直す。
    pub fn local_time(&self, seconds: i64) -> Result<LocalTime, String> {
        let db = &self.db;
        self.transaction
            .query_row(
                "SELECT CAST(strftime('%Y', ?1, 'unixepoch', 'localtime') AS INTEGER), \
                 CAST(strftime('%m', ?1, 'unixepoch', 'localtime') AS INTEGER), \
                 CAST(strftime('%d', ?1, 'unixepoch', 'localtime') AS INTEGER), \
                 CAST(strftime('%H', ?1, 'unixepoch', 'localtime') AS INTEGER), \
                 CAST(strftime('%M', ?1, 'unixepoch', 'localtime') AS INTEGER)",
                params![seconds],
                |row| {
                    Ok(LocalTime {
                        year: row.get(0)?,
                        month: row.get(1)?,
                        day: row.get(2)?,
                        hour: row.get(3)?,
                        minute: row.get(4)?,
                    })
                },
            )
            .map_err(|error| format!("{db}: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 手元の時刻帯の時刻を、SQLiteの `'utc'` で秒に戻すと元の分になる。
    /// 直す値と戻す値の両方をSQLiteが決めるので、テストは時刻帯に頼らない。
    #[test]
    fn the_local_time_returns_to_the_same_minute() {
        let path = std::env::temp_dir().join(format!(
            "cardsim-store-time-{}/user/cardsim.db",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(
            path.parent()
                .and_then(std::path::Path::parent)
                .expect("the root"),
        );
        std::fs::create_dir_all(path.parent().expect("the user directory"))
            .expect("the user directory is created");
        let store = UserStore::open(&path).expect("the store opens");

        // 秒を含む適当な時刻。分に切りそろえてから比べる。
        let seconds = 1_700_000_123;
        let local = store
            .read()
            .expect("the read starts")
            .local_time(seconds)
            .expect("the time converts");
        let text = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            local.year, local.month, local.day, local.hour, local.minute
        );
        let back: i64 = store
            .connection
            .query_row(
                "SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)",
                params![text],
                |row| row.get(0),
            )
            .expect("the time reads back");
        assert_eq!(back, seconds - seconds % 60);
        drop(store);
        let _ = std::fs::remove_dir_all(
            path.parent()
                .and_then(std::path::Path::parent)
                .expect("the root"),
        );
    }
}
