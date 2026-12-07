//! 中止の文は、英語の取得では英語のディレクトリ名を名指しする。

use cardsim_fetch::site::SiteError;
use cardsim_fetch::{DataLang, abort};

/// 英語の中止の文は、英語のディレクトリ名を出す（日本語の `cards.json` を名指ししない）。
#[test]
fn an_english_abort_names_the_english_places() {
    let text = abort::message(
        &SiteError::Request("the site is gone".to_string()),
        DataLang::En,
    );
    assert!(text.contains("cards_en.json and history_en/"), "{text}");
    assert!(!text.contains("cards.json and history/"), "{text}");
}
