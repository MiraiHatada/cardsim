//! 取得物（`fetched/`）の中の名前。
//!
//! 言語ごとに変わる名前は [`DataLang`] を受け取る。
//! 英語版は日本語版と同じ構成で、名前の後ろに `_en` が付く（`cards_en.json`・`details_en/`・`history_en/`）。

use alloc::format;
use alloc::string::String;

use cardsim_data::DataLang;

/// ファイル名・ディレクトリ名の後ろ。日本語は無し、英語は `_en`。
fn suffix(lang: DataLang) -> &'static str {
    match lang {
        DataLang::Ja => "",
        DataLang::En => "_en",
    }
}

/// カードの一覧のファイル名（`cards.json`・`cards_en.json`）。
pub fn cards_file(lang: DataLang) -> String {
    format!("cards{}.json", suffix(lang))
}

/// カードの詳細のディレクトリ名（`details`・`details_en`）。
pub fn details_dir(lang: DataLang) -> String {
    format!("details{}", suffix(lang))
}

/// 用語集・キーワードのファイル名（`glossary.json`・`keywords_en.json` など）。
pub fn terms_file(kind: &str, lang: DataLang) -> String {
    format!("{kind}{}.json", suffix(lang))
}

/// カードの絵のディレクトリ名。英語版は取らないので言語を受けない。
pub const IMAGES_DIR: &str = "images";

/// FAQのファイル名。英語版は取らないので言語を受けない。
pub const FAQ_FILE: &str = "faq.json";

/// 前の版のディレクトリ名（`history`・`history_en`）。
pub fn history_dir(lang: DataLang) -> String {
    format!("history{}", suffix(lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 名前の後ろは取得物の言語ごとに決まる。
    #[test]
    fn the_suffix_names_the_language() {
        assert_eq!(suffix(DataLang::Ja), "");
        assert_eq!(suffix(DataLang::En), "_en");
    }

    /// 取得物の中の名前は、日本語はそのまま、英語は `_en` が付く。
    #[test]
    fn the_names_of_the_fetched_places_carry_the_language() {
        assert_eq!(cards_file(DataLang::Ja), "cards.json");
        assert_eq!(cards_file(DataLang::En), "cards_en.json");
        assert_eq!(details_dir(DataLang::Ja), "details");
        assert_eq!(details_dir(DataLang::En), "details_en");
        assert_eq!(terms_file("glossary", DataLang::Ja), "glossary.json");
        assert_eq!(terms_file("keywords", DataLang::En), "keywords_en.json");
        assert_eq!(history_dir(DataLang::Ja), "history");
        assert_eq!(history_dir(DataLang::En), "history_en");
        assert_eq!(IMAGES_DIR, "images");
        assert_eq!(FAQ_FILE, "faq.json");
    }
}
