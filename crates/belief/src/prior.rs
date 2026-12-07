//! 相手のデッキの事前分布 [arch:belief.deck-prior]。
//!
//! 見えたカードを含むデッキを引く。デッキはカードの種類の多重集合。
//! 見えた枚数の尤度も、相手が選んで出した偏りも使わない。尤度は、無作為に引いたなら超幾何になる。見えたカードを「含む」という条件だけで絞る。

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{CardId, EnterSource, Event, Game, Rng, Seat};

/// 初期リストが両者に公開された対局での、`observer` から見た相手のデッキのリスト（昇順）。
/// 読むのは `Trace` の初期リストの、相手の席の分だけ。ほかの隠れた値は返さない。
/// 封をしていない（`Trace` が無い）盤面は `None`。
pub fn open_decklist(game: &Game, observer: Seat) -> Option<Vec<CardId>> {
    let trace = game.trace()?;
    let mut list: Vec<CardId> = trace
        .events()
        .filter_map(|event| match event {
            Event::Enter {
                seat,
                source: EnterSource::Initial { card },
                ..
            } if *seat != observer => Some(card.truth),
            _ => None,
        })
        .collect();
    list.sort_unstable();
    Some(list)
}

/// カードの種類ごとの枚数。
pub type CardCounts = BTreeMap<CardId, usize>;

/// カードの並びから枚数を数える。
pub fn count_cards(cards: impl IntoIterator<Item = CardId>) -> CardCounts {
    let mut counts = CardCounts::new();
    for card in cards {
        *counts.entry(card).or_default() += 1;
    }
    counts
}

/// 相手のデッキの事前分布。差し替えられる。
pub trait DeckPrior {
    /// 見えたカード `seen` をすべて含むデッキ（多重集合）を1つ引く。昇順に並べて返す。含められなければ `None`。
    fn sample(&self, seen: &CardCounts, rng: &mut Rng) -> Option<Vec<CardId>>;
}

/// デッキのリストが分かっている。見えたカードがリストに含まれれば、そのリストを返す。
#[derive(Clone, Debug)]
pub struct KnownList {
    list: Vec<CardId>,
}

impl KnownList {
    pub fn new(mut list: Vec<CardId>) -> Self {
        list.sort_unstable();
        Self { list }
    }
}

impl DeckPrior for KnownList {
    fn sample(&self, seen: &CardCounts, _: &mut Rng) -> Option<Vec<CardId>> {
        let have = count_cards(self.list.iter().copied());
        seen.iter()
            .all(|(card, n)| have.get(card).is_some_and(|h| h >= n))
            .then(|| self.list.clone())
    }
}

/// カードごとの採用枚数の幅とデッキの枚数。見えたカードを含み、幅と枚数を満たすデッキ（枚数の組）の中から一様に引く。
/// 48枚のプールから40枚は、各カードを0〜持っている枚数とする特別な場合。
#[derive(Clone, Debug)]
pub struct CountRanges {
    /// カードごとの (最小, 最大)。
    ranges: Vec<(CardId, usize, usize)>,
    size: usize,
}

impl CountRanges {
    /// 幅だけで数えた組の数が `u128` を超えるなら作れない。見えたカードは幅を狭めるだけなので、作れれば `sample` の数え上げはあふれない。
    pub fn new(
        ranges: impl IntoIterator<Item = (CardId, usize, usize)>,
        size: usize,
    ) -> Result<Self, PriorError> {
        let mut ranges: Vec<_> = ranges.into_iter().collect();
        ranges.sort_unstable_by_key(|r| r.0);
        let bounds: Vec<(CardId, usize, usize)> = ranges.clone();
        count_ways(&bounds, size).ok_or(PriorError::TooManyDecks)?;
        Ok(Self { ranges, size })
    }
}

impl DeckPrior for CountRanges {
    fn sample(&self, seen: &CardCounts, rng: &mut Rng) -> Option<Vec<CardId>> {
        // 見えたカードが幅の外にあれば含められない。
        if seen
            .keys()
            .any(|card| !self.ranges.iter().any(|r| r.0 == *card))
        {
            return None;
        }
        let bounds: Vec<(CardId, usize, usize)> = self
            .ranges
            .iter()
            .map(|&(card, lo, hi)| (card, lo.max(seen.get(&card).copied().unwrap_or(0)), hi))
            .collect();
        if bounds.iter().any(|b| b.1 > b.2) {
            return None;
        }
        let n = bounds.len();
        // 幅を狭めただけなので、`new` が確かめた数え上げの範囲に収まる。
        let ways = count_ways(&bounds, self.size).expect("the ranges were checked by new");
        if ways[0][self.size] == 0 {
            return None;
        }
        let mut deck = Vec::with_capacity(self.size);
        let mut rest = self.size;
        for i in 0..n {
            let (card, lo, hi) = bounds[i];
            // 残りの組の数に比例して枚数を選ぶ。
            let mut pick = below_u128(rng, ways[i][rest]);
            let mut chosen = None;
            for k in lo..=hi.min(rest) {
                let w = ways[i + 1][rest - k];
                if pick < w {
                    chosen = Some(k);
                    break;
                }
                pick -= w;
            }
            let k = chosen.expect("the weights sum to the total");
            deck.extend(core::iter::repeat_n(card, k));
            rest -= k;
        }
        Some(deck)
    }
}

/// 幅（カード, 最小, 最大）の組を数える表：`ways[i][s]` はカード `i` 以降で合計が `s` になる枚数の組の数。
/// 数が `u128` を超えれば `None`。
fn count_ways(bounds: &[(CardId, usize, usize)], size: usize) -> Option<Vec<Vec<u128>>> {
    let n = bounds.len();
    let mut ways = vec![vec![0u128; size + 1]; n + 1];
    ways[n][0] = 1;
    for i in (0..n).rev() {
        let (_, lo, hi) = bounds[i];
        for s in 0..=size {
            let mut total = 0u128;
            for k in lo..=hi.min(s) {
                total = total.checked_add(ways[i + 1][s - k])?;
            }
            ways[i][s] = total;
        }
    }
    Some(ways)
}

/// 事前分布を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriorError {
    /// 幅を満たす枚数の組の数が `u128` を超える。
    TooManyDecks,
}

/// `0..n` の一様な整数。`n` は0でない。
fn below_u128(rng: &mut Rng, n: u128) -> u128 {
    // 棄却して偏りを消す。
    let limit = u128::MAX - u128::MAX % n;
    loop {
        let v = (u128::from(rng.next_u64()) << 64) | u128::from(rng.next_u64());
        if v < limit {
            return v % n;
        }
    }
}
