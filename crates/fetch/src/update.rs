//! 手元の取得物を、少ない要求で公式の最新へ追いつかせる。画面とコマンドはここを呼ぶ。
//!
//! - 確かめる（[`check`]）：カードの一覧（トークンを含む全部）・キーワード・用語集・FAQの項目の一覧を取り、手元のディレクトリと値で比べる。
//!   何も書かない。
//! - 見せる（[`UpdateCheck::report`]）：何が変わったかと、取り込みに要る要求の見込み。
//! - 取り込む（[`UpdateCheck::apply`]）：確かめで取ったものを書き、足りないものだけを取る。
//!
//! 公式APIには版の印もキャッシュの目印も無いので、一覧そのものを目印にする。
//! 手元が空なら、すべてが「増えた」として同じ処理を通る。
//!
//! 取り込みは、一覧・詳細・FAQの本文を取り終えてから書く。
//! 画像は書く段で唯一ネットワークに出るので最後に取り、画像の保存に失敗したときも、その前に書いたものは残る。
//! `Err` なら（[`SiteError::Save`] を除き）何も書いていない。
//! 確かめた後に版が変わったと分かったときも書かない。
//! カードの取得は [`CardsRequest::lang`] の言語ごとのディレクトリ（英語版は `*_en`）に対して回る。

use std::path::{Path, PathBuf};

use crate::site::{Connection, Log, SiteError, save_error};
use crate::site_cards::{
    self, CardsCheck, CardsOutcome, CardsReport, CardsRequest, TermsChange, TermsCheck,
    TermsOutcome,
};
use crate::site_faq::{self, FaqCheck, FaqOutcome, FaqReport, FaqRequest};

/// データディレクトリの中のFAQのファイル。
pub const FAQ_FILE: &str = "faq.json";

/// 何を確かめるか。`None` の部分は問い合わせない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateRequest {
    /// カードの一覧・詳細・画像と、キーワード・用語集。
    pub cards: Option<CardsRequest>,
    /// FAQ（データディレクトリの [`FAQ_FILE`]）。
    pub faq: Option<FaqRequest>,
}

/// 確かめた結果。[`UpdateCheck::apply`] で取り込む。
pub struct UpdateCheck {
    dir: PathBuf,
    terms: Option<TermsCheck>,
    cards: Option<CardsCheck>,
    faq: Option<FaqCheck>,
}

/// 何が変わったか。画面は文字列を解かずにこれから表を作る。頼まなかった部分は `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateReport {
    pub cards: Option<CardsReport>,
    pub keywords: Option<TermsChange>,
    pub glossary: Option<TermsChange>,
    pub faq: Option<FaqReport>,
}

/// 取り込みに要る要求の見込み。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequestEstimate {
    /// 書き換える前に一覧の1ページ目を問い直す数。
    pub list_recheck: usize,
    /// 詳細。たどった先の詳細は、取るまで分からないので含まない。
    pub details: usize,
    /// FAQの本文（1要求で多くとも100件）。
    pub faq_bodies: usize,
    /// 画像。
    pub images: usize,
}

impl RequestEstimate {
    pub fn total(&self) -> usize {
        self.list_recheck + self.details + self.faq_bodies + self.images
    }
}

impl UpdateReport {
    /// 頼んだ部分をすべて確かめられて、書くものも取るものも無い。
    /// 取れなかったキーワード・用語集があれば変化なしとは言わない。
    pub fn is_unchanged(&self) -> bool {
        let terms_unchanged =
            |change: &Option<TermsChange>| matches!(change, None | Some(TermsChange::Unchanged));
        self.cards.as_ref().is_none_or(CardsReport::is_unchanged)
            && terms_unchanged(&self.keywords)
            && terms_unchanged(&self.glossary)
            && self.faq.as_ref().is_none_or(FaqReport::is_unchanged)
    }

    pub fn requests(&self) -> RequestEstimate {
        let cards = self.cards.as_ref();
        RequestEstimate {
            list_recheck: cards.map_or(0, CardsReport::list_recheck),
            details: cards.map_or(0, |cards| cards.details),
            faq_bodies: self.faq.as_ref().map_or(0, FaqReport::body_requests),
            images: cards.map_or(0, |cards| cards.images),
        }
    }
}

/// 取り込みの結果。頼まなかった部分は `None`。
#[derive(Debug)]
pub struct ApplyOutcome {
    pub cards: Option<CardsOutcome>,
    pub terms: Option<TermsOutcome>,
    pub faq: Option<FaqOutcome>,
}

impl ApplyOutcome {
    /// 取れなかった詳細も、書いた一覧の変換の失敗も無い。
    pub fn ok(&self) -> bool {
        self.cards.as_ref().is_none_or(CardsOutcome::ok)
    }
}

/// サイトを問い合わせて `dir` の手元と比べる。
/// 何も書かない（`dir` も作らない）。
/// 一覧かFAQの項目の一覧が取れなければ `Err`。
/// キーワード・用語集は取れなくても続け、報告に出す。
pub fn check(
    conn: &mut Connection,
    dir: &Path,
    request: &UpdateRequest,
    log: Log,
) -> Result<UpdateCheck, SiteError> {
    let (terms, cards) = match &request.cards {
        Some(cards) => {
            let terms = site_cards::check_terms(conn, dir, cards.lang, log);
            let cards = site_cards::check_cards(conn, dir, cards, log)?;
            (Some(terms), Some(cards))
        }
        None => (None, None),
    };
    let faq = match &request.faq {
        Some(faq) => Some(site_faq::check(conn, &dir.join(FAQ_FILE), faq, log)?),
        None => None,
    };
    Ok(UpdateCheck {
        dir: dir.to_path_buf(),
        terms,
        cards,
        faq,
    })
}

impl UpdateCheck {
    pub fn report(&self) -> UpdateReport {
        let (keywords, glossary) = match &self.terms {
            Some(terms) => {
                let (keywords, glossary) = terms.changes();
                (Some(keywords), Some(glossary))
            }
            None => (None, None),
        };
        UpdateReport {
            cards: self.cards.as_ref().map(|cards| cards.report().clone()),
            keywords,
            glossary,
            faq: self.faq.as_ref().map(|faq| faq.report().clone()),
        }
    }

    /// 確かめで取ったものを書き、足りないものだけを取る。
    /// 書くのは [`check`] に渡した `dir`。
    /// 縮みの拒否は要求を出す前に、版の変化の検出は書く前に止まる。
    pub fn apply(self, conn: &mut Connection, log: Log) -> Result<ApplyOutcome, SiteError> {
        let dir = self.dir;
        let shrink = self
            .cards
            .as_ref()
            .and_then(CardsCheck::shrink_error)
            .or_else(|| self.faq.as_ref().and_then(FaqCheck::shrink_error));
        if let Some(err) = shrink {
            return Err(err);
        }
        let faq_file = dir.join(FAQ_FILE);
        let cards = match self.cards {
            Some(cards) => Some(cards.prepare(conn, &dir, log)?),
            None => None,
        };
        let faq = match self.faq {
            Some(faq) => Some(faq.prepare(conn, &faq_file, log)?),
            None => None,
        };
        // ここから書く。
        // 順は、用語集・キーワード → 詳細と cards.json → faq.json → 画像。
        // 画像は書く段で唯一ネットワークに出るので最後に回し、失敗しても先に書いたものを捨てない。
        std::fs::create_dir_all(&dir).map_err(|err| save_error(&dir, &err))?;
        let terms = match self.terms {
            Some(terms) => Some(terms.write(log)?),
            None => None,
        };
        let (cards, images) = match cards {
            Some(cards) => {
                let (outcome, images) = cards.write(&dir, log)?;
                (Some(outcome), images)
            }
            None => (None, None),
        };
        let faq = match faq {
            Some(faq) => Some(faq.write(&faq_file, log)?),
            None => None,
        };
        if let Some(images) = images {
            images.fetch(conn, &dir, log)?;
        }
        Ok(ApplyOutcome { cards, terms, faq })
    }
}
