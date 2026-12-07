//! 取得先のURLの表。
//! サイトのパスと microCMS のAPIの場所はここにだけ書き、基点から組み立てる。
//! 公式の基点は [`Site::official`] の既定としてだけ持つ。

use crate::site_cards::Format;

/// 公式のサイトの基点。
const OFFICIAL_SITE: &str = "https://shadowverse-wb.com";

/// カードの一覧（30枚ずつのページ）。
const CARD_LIST: &str = "/web/CardList/cardList";
/// カード1枚の詳細（トークンと関連カードを含む）。
const CARD_DETAIL: &str = "/web/CardList/card";
/// 用語集。
const GLOSSARY: &str = "/web/System/glossaryList";
/// キーワードの説明。
const KEYWORDS: &str = "/web/System/abilityKeywordList";
/// カードの画像（`<hash>.png`）。
const CARD_IMAGE: &str = "/uploads/card_image/jpn/card/";
/// FAQのページ。microCMS の設定を持つJSのチャンクを読み込む。
const SUPPORT_PAGE: &str = "/ja/usersupport/";
/// FAQのページが読み込むJSのチャンクのパスの頭（後ろに版の印と `.js` が続く）。
pub(crate) const FAQ_CHUNK_PREFIX: &str = "/assets/js/chunks/microcms.";
/// モックが microCMS のAPIを置くパス（基点の下）。
const MOCK_MICROCMS: &str = "/api/v1";

/// microCMS のAPIをどこに置くか。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Microcms {
    /// JSのチャンクが示すサービスのドメインから `https://<domain>.microcms.io/api/v1` を作る（公式）。
    FromService,
    /// この基点（モック、または明示の指定）。
    At(String),
}

/// 取得先：サイトの基点と microCMS のAPI。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    base: String,
    microcms: Microcms,
}

impl Site {
    /// 公式のサイト。microCMS のAPIはJSのチャンクが示すサービス。
    pub fn official() -> Site {
        Site {
            base: OFFICIAL_SITE.to_string(),
            microcms: Microcms::FromService,
        }
    }

    /// 公式と同じ形で応える別の基点（モック）。microCMS のAPIは `<base>/api/v1`。
    pub fn at(base: &str) -> Site {
        let base = base.trim_end_matches('/').to_string();
        Site {
            microcms: Microcms::At(format!("{base}{MOCK_MICROCMS}")),
            base,
        }
    }

    /// 基点の文字列から。公式の基点なら [`Site::official`]、ほかは [`Site::at`]。
    pub fn from_base(base: &str) -> Site {
        if base.trim_end_matches('/') == OFFICIAL_SITE {
            Site::official()
        } else {
            Site::at(base)
        }
    }

    /// microCMS のAPIの場所を明示する。
    #[must_use]
    pub fn with_microcms(mut self, api_base: &str) -> Site {
        self.microcms = Microcms::At(api_base.trim_end_matches('/').to_string());
        self
    }

    /// サイトの基点。
    pub fn base(&self) -> &str {
        &self.base
    }

    /// 要求を送りうるURLの代表（間隔の範囲の判定に使う）。
    /// サービスのドメインはまだ分からないので microCMS の本物のホストで代える。
    pub(crate) fn hosts(&self) -> [String; 2] {
        let microcms = match &self.microcms {
            Microcms::FromService => "https://microcms.io".to_string(),
            Microcms::At(base) => base.clone(),
        };
        [self.base.clone(), microcms]
    }

    /// 一覧の1ページ。トークンも並べる（`include_token=1`）。
    pub(crate) fn card_list(&self, offset: usize, format: Format) -> String {
        let battle_format = match format {
            Format::All => "",
            Format::Rotation => "&battle_format=1",
            Format::Unlimited => "&battle_format=2",
        };
        format!(
            "{}{CARD_LIST}?offset={offset}{battle_format}&include_token=1",
            self.base
        )
    }

    pub(crate) fn card_detail(&self, card_id: &str) -> String {
        format!("{}{CARD_DETAIL}?card_id={card_id}", self.base)
    }

    pub(crate) fn glossary(&self) -> String {
        format!("{}{GLOSSARY}", self.base)
    }

    pub(crate) fn keywords(&self) -> String {
        format!("{}{KEYWORDS}", self.base)
    }

    pub(crate) fn card_image(&self, hash: &str) -> String {
        format!("{}{CARD_IMAGE}{hash}.png", self.base)
    }

    pub(crate) fn support_page(&self) -> String {
        format!("{}{SUPPORT_PAGE}", self.base)
    }

    /// FAQのページが示したJSのチャンク（`chunk` は [`FAQ_CHUNK_PREFIX`] で始まるパス）。
    pub(crate) fn faq_chunk(&self, chunk: &str) -> String {
        format!("{}{chunk}", self.base)
    }

    /// FAQの項目の一覧の1ページ（`faq_<lang>`）。
    /// 欄は id と更新日時だけ。
    /// 並べ替えの引数は付けない（全部の本文を取るときと同じ並び）。
    /// `domain` はJSのチャンクが示したサービスのドメイン。
    pub(crate) fn faq_index(
        &self,
        domain: &str,
        lang: &str,
        limit: usize,
        offset: usize,
    ) -> String {
        format!(
            "{}/faq_{lang}?limit={limit}&offset={offset}&fields={FAQ_INDEX_FIELDS}",
            self.microcms_api(domain)
        )
    }

    /// 指定した項目の本文（`ids` は多くとも `limit` 件）。
    pub(crate) fn faq_bodies(&self, domain: &str, lang: &str, ids: &[&str]) -> String {
        format!(
            "{}/faq_{lang}?ids={}&limit={}",
            self.microcms_api(domain),
            ids.join(","),
            ids.len()
        )
    }

    fn microcms_api(&self, domain: &str) -> String {
        match &self.microcms {
            Microcms::FromService => format!("https://{domain}.microcms.io/api/v1"),
            Microcms::At(base) => base.clone(),
        }
    }
}

/// FAQの項目の一覧で受け取る欄。
const FAQ_INDEX_FIELDS: &str = "id,updatedAt";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_urls_are_built_from_the_base() {
        let site = Site::at("http://127.0.0.1:9/");
        assert_eq!(
            site.card_list(30, Format::Rotation),
            "http://127.0.0.1:9/web/CardList/cardList?offset=30&battle_format=1&include_token=1"
        );
        assert_eq!(
            site.card_detail("10001110"),
            "http://127.0.0.1:9/web/CardList/card?card_id=10001110"
        );
        assert_eq!(
            site.faq_index("ignored", "ja", 100, 200),
            "http://127.0.0.1:9/api/v1/faq_ja?limit=100&offset=200&fields=id,updatedAt"
        );
        let official = Site::official();
        assert_eq!(
            official.faq_index("svc", "ja", 100, 0),
            "https://svc.microcms.io/api/v1/faq_ja?limit=100&offset=0&fields=id,updatedAt"
        );
        assert_eq!(
            official
                .clone()
                .with_microcms("http://127.0.0.1:9/cms/")
                .faq_bodies("svc", "en", &["a1", "b2"]),
            "http://127.0.0.1:9/cms/faq_en?ids=a1,b2&limit=2"
        );
        assert_eq!(official.base(), OFFICIAL_SITE);
    }
}
