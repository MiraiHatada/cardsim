//! カード1枚についての判断：使えるか、クラスに合うか、何枚まで入れられるか。
//!
//! デッキ全体の検査（[`check_deck_in`](crate::check_deck_in)）と編集中のカード追加は、どちらも [`CardRules::standing`] でカードごとに判定する。

use alloc::collections::BTreeSet;

use cardsim_cards::{CardIdTable, Limit};
use cardsim_core::{CardDb, CardId, Class};
use cardsim_loadout::Format;

use crate::check::{DeckProblem, MAX_COPIES};

/// 指定した形式の禁止・制限一覧にあるカードと枚数の上限 [rule:deck.unlimited]。一覧を使わない形式では空。
/// 連番0は制限なし。それ以外で `limits` に無い連番はエラーにする。
pub fn limit_caps(format: Format, limits: &[Limit]) -> Result<&[(CardId, u8)], DeckProblem> {
    match format.limits() {
        Some(serial) => {
            cardsim_cards::caps(limits, serial).ok_or_else(|| DeckProblem::UnknownLimits {
                serial,
                newest: cardsim_cards::newest_serial(limits),
            })
        }
        None => Ok(&[]),
    }
}

/// カードごとの判定に使うデータ。形式に応じて呼び出し側が対象カードの集合 `legal` と上限 `caps` を用意する。
#[derive(Clone, Copy, Debug)]
pub struct CardRules<'a> {
    pub db: &'a CardDb,
    pub table: &'a CardIdTable,
    /// 禁止・制限を適用する前の対象カードの定義ID。
    pub legal: &'a BTreeSet<CardId>,
    /// 禁止・制限の上限。[`limit_caps`] の値。
    pub caps: &'a [(CardId, u8)],
}

impl CardRules<'_> {
    /// デッキに書かれた `written`（カード定義のIDか印刷ID）からクラス、対象の弾かどうか、枚数の上限を求める。
    pub fn standing(&self, written: CardId) -> CardStanding {
        let Some(card) = self.table.card_of(written.raw()) else {
            return CardStanding::Missing { card: written };
        };
        if !self.db.contains(card) {
            return CardStanding::Missing { card };
        }
        let limit = self
            .caps
            .iter()
            .find(|&&(capped, _)| capped == card)
            .map_or(MAX_COPIES, |&(_, cap)| usize::from(cap).min(MAX_COPIES));
        CardStanding::Found {
            card,
            class: self.db.get(card).class,
            legal: self.legal.contains(&card),
            limit,
        }
    }
}

/// カードごとの判定結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardStanding {
    /// カードIDテーブルにIDが無いか、`CardDb` に定義が無い。`card` はエラーで報告するID。
    Missing { card: CardId },
    /// 定義がある。
    Found {
        /// 定義のID。
        card: CardId,
        /// カードのクラス。
        class: Class,
        /// 形式で使える弾のカードか。
        legal: bool,
        /// デッキに入れられる枚数の上限。禁止は0。
        limit: usize,
    },
}

impl CardStanding {
    /// この形式で1枚でも入れられるか。定義が無いカード・形式の外のカード・禁止のカードは入れられない。
    pub const fn usable(self) -> bool {
        matches!(
            self,
            Self::Found {
                legal: true,
                limit: 1..,
                ..
            }
        )
    }

    /// デッキのクラスが `deck` のとき、クラスが合うか。ニュートラルはどのクラスにも合う [rule:deck.size]。
    pub fn fits_class(self, deck: Class) -> bool {
        match self {
            Self::Missing { .. } => false,
            Self::Found { class, .. } => class == Class::Neutral || class == deck,
        }
    }
}
