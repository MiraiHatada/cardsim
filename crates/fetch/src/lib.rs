//! 取得の crate。公式サイトと通信し、取得物を `fetched/` に置く。
//!
//! 取ったものの形（`cards.json` の欄・効果文の記法・`fetched/` の中の名前）と、目録の型への変換は `cardsim-raw` が持ち、データディレクトリと目録を開く所は `cardsim-files` が持つ。
//!
//! 取得先のURLは [`endpoints`] の表に、間隔・再試行・プロキシは [`site::Connection`] にまとめる。
//! [`update`] が手元を公式の最新へ追いつかせる入口で、確かめる・見せる・取り込むの3段を持つ。
//! [`site_cards`] はカードの一覧・詳細・画像・用語集・キーワードを、[`site_faq`] はFAQを扱う。
//! [`DataLang`] は取得する言語で、英語版は日本語版と同じ流れを `*_en` のディレクトリに対して回す。
//! example（`fetch-cards`・`fetch-faq`）は引数をこれらへ写すだけ。

pub mod abort;
mod clock;
pub mod endpoints;
pub mod lang;
pub mod site;
pub mod site_cards;
pub mod site_faq;
pub mod update;

pub use cardsim_data::DataLang;

/// 取得と、取得物の変換のときのエラー。
#[derive(Debug)]
pub enum FetchError {
    Io(std::io::Error),
    Convert(cardsim_raw::ConvertError),
    /// 変換したデータから目録を組めない。
    Catalog(cardsim_data::CatalogError),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Convert(err) => write!(f, "{err}"),
            Self::Catalog(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for FetchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Convert(err) => err.source(),
            Self::Catalog(err) => err.source(),
        }
    }
}

impl From<std::io::Error> for FetchError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<cardsim_raw::ConvertError> for FetchError {
    fn from(err: cardsim_raw::ConvertError) -> Self {
        Self::Convert(err)
    }
}

impl From<cardsim_data::CatalogError> for FetchError {
    fn from(err: cardsim_data::CatalogError) -> Self {
        Self::Catalog(err)
    }
}
