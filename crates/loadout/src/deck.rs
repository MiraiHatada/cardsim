//! 組んだデッキの値：クラスと、カードIDごとの枚数。

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use cardsim_core::{CardId, Class};

/// 組んだデッキ。クラスと、カードIDごとの枚数。
///
/// 合法性は不変条件にしない。
/// 40枚でないデッキ・同じ名前のカードが4枚以上あるデッキ・クラスに合わないカードを含むデッキも表せる。
/// 合法かは検査が決める [rule:deck.size]。
/// 同じIDは1つにまとめ、枚数0のIDは持たない。IDの昇順に並ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckList {
    class: Class,
    /// 同じIDの `u32` の枚数を足し合わせても溢れないよう `u64` で持つ。
    counts: BTreeMap<CardId, u64>,
}

impl DeckList {
    /// クラス `class` の空のデッキ。
    fn new(class: Class) -> Self {
        Self {
            class,
            counts: BTreeMap::new(),
        }
    }

    /// カードIDと枚数の組から作る。
    /// 同じIDは1つにまとめて枚数を足し、枚数0のIDは持たない。
    pub fn from_entries(class: Class, entries: impl IntoIterator<Item = (CardId, u32)>) -> Self {
        let mut deck = Self::new(class);
        for (id, count) in entries {
            if count == 0 {
                continue;
            }
            *deck.counts.entry(id).or_default() += u64::from(count);
        }
        deck
    }

    /// デッキのクラス。
    pub const fn class(&self) -> Class {
        self.class
    }

    /// カードIDと枚数の組を、IDの昇順で返す。
    pub fn entries(&self) -> impl Iterator<Item = (CardId, u64)> + '_ {
        self.counts.iter().map(|(&id, &count)| (id, count))
    }

    /// 枚数の合計。
    pub fn total(&self) -> u64 {
        self.counts.values().sum()
    }

    /// `Game::new` に渡すカードの並び。
    /// カードIDの昇順で、同じIDは枚数だけ続ける。
    pub fn expand(&self) -> Vec<CardId> {
        let mut out = Vec::new();
        for (&id, &count) in &self.counts {
            out.extend(core::iter::repeat_n(id, count as usize));
        }
        out
    }
}
