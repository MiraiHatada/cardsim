//! 取得物の言語 [`DataLang`] のうち、サイトの形に属する知識。
//!
//! サイトに送る値と、その綴りからの読み、説明に使う名前、応答の辞書の印を持つ。
//! `fetched/` の中の言語ごとの名前は `cardsim-raw` が持つ。
//! 英語版は表示の正で、効果とルールの照合の正は日本語版だけ。
//! 英語を取るのは英語を使う利用者と開発者だけで、起動には要らない。

use cardsim_data::DataLang;

/// 公式の `Lang` ヘッダーに送る値。
pub fn code(lang: DataLang) -> &'static str {
    match lang {
        DataLang::Ja => "ja",
        DataLang::En => "en",
    }
}

/// 説明に使う言語の名前。
pub(crate) fn name(lang: DataLang) -> &'static str {
    match lang {
        DataLang::Ja => "Japanese",
        DataLang::En => "English",
    }
}

/// `code` の値から。知らない値は `None`。
pub fn parse(text: &str) -> Option<DataLang> {
    match text {
        "ja" => Some(DataLang::Ja),
        "en" => Some(DataLang::En),
        _ => None,
    }
}

/// 一覧の辞書がその言語であることの印（`skill_names` のキーと値）。
/// 表記が変わったら公式の応答を見て直す。
pub(crate) fn list_markers(lang: DataLang) -> [(&'static str, &'static str); 2] {
    match lang {
        DataLang::Ja => [("41", "奥義"), ("42", "解放奥義")],
        DataLang::En => [("41", "Skybound Art"), ("42", "Super Skybound Art")],
    }
}

/// 詳細の辞書がその言語であることの印（`tribe_names` のキーと値）。
pub(crate) fn detail_marker(lang: DataLang) -> (&'static str, &'static str) {
    match lang {
        DataLang::Ja => ("8", "土の印"),
        DataLang::En => ("8", "Earth Sigil"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 綴りの往復と知らない綴り。
    #[test]
    fn the_code_and_the_parse_round_trip() {
        assert_eq!(code(DataLang::Ja), "ja");
        assert_eq!(code(DataLang::En), "en");
        for lang in DataLang::ALL {
            assert_eq!(parse(code(lang)), Some(lang));
        }
        assert_eq!(parse("jp"), None);
        assert_eq!(parse(""), None);
    }

    /// 印は言語ごとに違い、`DataLang` の2つで同じ値を指さない（同じなら言語を区別できない）。
    #[test]
    fn the_markers_belong_to_one_language() {
        for (key, value) in list_markers(DataLang::Ja) {
            assert_ne!(
                Some(value),
                list_markers(DataLang::En)
                    .iter()
                    .find(|(other, _)| *other == key)
                    .map(|(_, value)| *value)
            );
        }
        assert_ne!(detail_marker(DataLang::Ja), detail_marker(DataLang::En));
    }
}
