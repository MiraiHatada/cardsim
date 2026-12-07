//! 取得が途中で止まったときの文。

use cardsim_raw::{cards_file, history_dir};

use crate::DataLang;
use crate::site::SiteError;

/// 中止の知らせ。
/// 何を書き換えなかったかを名指し、前後を区切りの線で挟む。
/// `SiteError::Save` は書いている途中で止まったことを言う（それ以外は何も書き換えていない）。
#[must_use]
pub fn message(err: &SiteError, lang: DataLang) -> String {
    let mut text = "!".repeat(78);
    text.push('\n');
    match err {
        SiteError::Save(_) => text.push_str("!! fetch stopped while writing\n"),
        _ => {
            let cards_file = cards_file(lang);
            let history_dir = history_dir(lang);
            text.push_str(&format!(
                "!! fetch aborted ({cards_file} and {history_dir}/ were not rewritten)\n"
            ));
        }
    }
    text.push_str(&format!("!! {err}\n"));
    text.push_str(&"!".repeat(78));
    text.push('\n');
    text
}
