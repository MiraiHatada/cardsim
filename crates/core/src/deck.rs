//! プレイヤーのデッキ：順の無いカードの集まり。
//!
//! 山札の並びは意味を持たない。
//! 引くカードは乱数で選んで抜く [fact:deck.draw-random] ので、ここでの並びは実装の都合（`Vec` の位置）だけを表す。
//! 抜くときは末尾と入れ替えてよい（[`Deck::remove`]）。
//!
//! 探索では [`Game`] を繰り返しクローンするため、デッキ内カードを [`Arc`] で共有する。
//! [`Deck`] のクローンは参照カウントを増やすだけで、カードをコピーしない。
//! 書き換えでは [`Arc::make_mut`] を通し、共有中ならカードをコピーする。共有していなければその場で書き換える。
//! 読むときは [`Deref`] でスライスを参照する。
//!
//! 等しさ・ハッシュは並びではなく集まりを参照する。同じカードの集まりなら、並びが違っても等しく、同じハッシュになる。
//!
//! [`Game`]: crate::state::Game

use alloc::sync::Arc;
use alloc::vec::Vec;

use alloc::vec::IntoIter;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::ops::{Deref, Index, IndexMut};
use core::slice::IterMut;

use crate::hash::Fnv1a64;
use crate::state::ReserveCard;
use crate::up_to_ids::{HashUpToIds, IdHasher};

/// プレイヤーのデッキ。並びは意味を持たない。
///
/// クローン時はカードを共有し、共有中の書き換えでカードをコピーする（`Arc::make_mut`）。
#[derive(Clone, Default)]
pub struct Deck {
    /// 残っているカード。並びに意味は無い。
    cards: Arc<Vec<ReserveCard>>,
}

impl Deck {
    /// `cards` を集まりとして持つデッキ。並びは意味を持たない。
    pub fn new(cards: Vec<ReserveCard>) -> Deck {
        Deck {
            cards: Arc::new(cards),
        }
    }

    /// 読むためのデッキ内カード。複製しない。
    pub fn cards(&self) -> &[ReserveCard] {
        &self.cards
    }

    /// その場で変えるためのカード（デッキ内カードへのコスト・ステータスの変化）。
    fn cards_mut(&mut self) -> &mut Vec<ReserveCard> {
        Arc::make_mut(&mut self.cards)
    }

    /// カードをデッキに加える。
    pub fn push(&mut self, card: ReserveCard) {
        self.cards_mut().push(card);
    }

    /// `index` のカードを取り出す。末尾のカードをその位置へ移す。並びは意味を持たないので、末尾と入れ替えてよい。
    pub fn remove(&mut self, index: usize) -> ReserveCard {
        let cards = self.cards_mut();
        assert!(index < cards.len(), "Deck::remove(index out of range)");
        cards.swap_remove(index)
    }

    /// デッキを空にする。
    pub fn clear(&mut self) {
        self.cards_mut().clear();
    }

    /// その場で変えるためのカード（デッキ内カードへのコスト・ステータスの変化）。
    pub fn iter_mut(&mut self) -> IterMut<'_, ReserveCard> {
        self.cards_mut().iter_mut()
    }
}

/// カードごとのハッシュを足し合わせるので並びによらない。番号は、ほかの欄から指されている札だけに残す。
impl HashUpToIds for Deck {
    fn hash_up_to_ids(&self, h: &mut IdHasher) {
        // `..` を使わずに分解し、欄が増えたらここで止める。
        let Deck { cards } = self;
        let mut sum = 0u64;
        for card in cards.iter() {
            let outer = core::mem::take(&mut h.hasher);
            h.deck_id(card.id);
            card.hash_contents_up_to_ids(h);
            sum = sum.wrapping_add(h.hasher.finish());
            h.hasher = outer;
        }
        h.hasher.write_usize(cards.len());
        h.hasher.write_u64(sum);
    }
}

impl Deref for Deck {
    type Target = [ReserveCard];

    fn deref(&self) -> &[ReserveCard] {
        self.cards()
    }
}

// 等しさは集まりで決まる。山札の並びは意味を持たない。
impl PartialEq for Deck {
    fn eq(&self, other: &Deck) -> bool {
        if self.len() != other.len() {
            return false;
        }
        // 個体のIDはデッキの中で一意なので、IDで突き合わせれば集まりの等しさになる。
        self.iter().all(|card| {
            other
                .iter()
                .find(|other| other.id == card.id)
                .is_some_and(|other| other == card)
        })
    }
}

impl Eq for Deck {}

impl Hash for Deck {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // `..` を使わずに分解し、欄が増えたらここで止める。足した欄は、このハッシュと記録の盤面の文字列 [kamo:hash] の両方で、入れるかを決める。
        let Deck { cards } = self;
        // 並びによらないハッシュ：カードごとのハッシュを足し合わせる。
        let mut sum = 0u64;
        for card in cards.iter() {
            let mut hasher = Fnv1a64::default();
            card.hash(&mut hasher);
            sum = sum.wrapping_add(hasher.finish());
        }
        cards.len().hash(state);
        sum.hash(state);
    }
}

impl fmt::Debug for Deck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Deck").field(&self.cards()).finish()
    }
}

impl Index<usize> for Deck {
    type Output = ReserveCard;

    fn index(&self, index: usize) -> &ReserveCard {
        &self.cards()[index]
    }
}

impl IndexMut<usize> for Deck {
    fn index_mut(&mut self, index: usize) -> &mut ReserveCard {
        &mut self.cards_mut()[index]
    }
}

impl Extend<ReserveCard> for Deck {
    fn extend<T: IntoIterator<Item = ReserveCard>>(&mut self, cards: T) {
        self.cards_mut().extend(cards);
    }
}

impl From<Vec<ReserveCard>> for Deck {
    fn from(cards: Vec<ReserveCard>) -> Deck {
        Deck::new(cards)
    }
}

impl FromIterator<ReserveCard> for Deck {
    fn from_iter<T: IntoIterator<Item = ReserveCard>>(cards: T) -> Deck {
        Deck::new(cards.into_iter().collect())
    }
}

impl IntoIterator for Deck {
    type Item = ReserveCard;
    type IntoIter = IntoIter<ReserveCard>;

    fn into_iter(self) -> IntoIter<ReserveCard> {
        // デッキをたどりつつカードを取り出す。ほかのゲームが共有していなければ複製しない。
        Arc::unwrap_or_clone(self.cards).into_iter()
    }
}

impl<'a> IntoIterator for &'a Deck {
    type Item = &'a ReserveCard;
    type IntoIter = core::slice::Iter<'a, ReserveCard>;

    fn into_iter(self) -> core::slice::Iter<'a, ReserveCard> {
        self.cards().iter()
    }
}

impl<'a> IntoIterator for &'a mut Deck {
    type Item = &'a mut ReserveCard;
    type IntoIter = IterMut<'a, ReserveCard>;

    fn into_iter(self) -> IterMut<'a, ReserveCard> {
        self.iter_mut()
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests read the cards of boards they build with contents"
)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;
    use core::hash::{Hash, Hasher};

    use super::*;
    use crate::Timed;
    use crate::card::CardId;
    use crate::hash::Fnv1a64;
    use crate::state::InstanceId;

    /// テストが手で書くIDの下限。
    const TEST_ID_BASE: u32 = 1 << 31;

    /// テストの番号 `n` の個体ID。`Game::alloc_id` が1回の対局の中で振るIDは `1 << 31` に届かないので、エンジンのIDと重ならない。
    fn test_id(n: u32) -> InstanceId {
        InstanceId(TEST_ID_BASE + n)
    }

    fn card(id: u32) -> ReserveCard {
        ReserveCard::new(test_id(id), CardId::new(id))
    }

    fn cards(from: u32, to: u32) -> Vec<ReserveCard> {
        (from..to).map(card).collect()
    }

    #[test]
    fn a_write_after_a_copy_leaves_the_original_alone() {
        let original = Deck::from(cards(1, 3));
        let mut copy = original.clone();
        copy.push(card(3));
        assert_eq!((original.len(), copy.len()), (2, 3));
        copy[0] = card(9);
        assert_eq!(
            (original[0].card(), copy[0].card()),
            (CardId::new(1), CardId::new(9))
        );
        copy.clear();
        assert_eq!((original.len(), copy.len()), (2, 0));
        let mut copy = original.clone();
        assert_eq!(copy.remove(0).card(), CardId::new(1));
        assert_eq!(copy.remove(0).card(), CardId::new(2));
        assert!(copy.is_empty());
        assert_eq!(original.len(), 2);
    }

    #[test]
    fn a_removal_after_a_copy_leaves_the_original_alone() {
        let original = Deck::from(cards(1, 5));
        let mut copy = original.clone();
        assert_eq!(copy.remove(1).card(), CardId::new(2));
        // 末尾のカードが抜いた位置へ移る（並びは意味を持たない）。
        assert_eq!(
            copy.cards()
                .iter()
                .map(ReserveCard::card)
                .collect::<Vec<_>>(),
            vec![CardId::new(1), CardId::new(4), CardId::new(3)]
        );
        assert_eq!(original.len(), 4);
        assert_eq!(copy.len(), 3);
        assert_eq!(original, Deck::from(cards(1, 5)));
    }

    #[test]
    fn a_deck_compares_the_cards_not_the_order() {
        let forward = Deck::from(cards(1, 5));
        let reversed = Deck::from(cards(1, 5).into_iter().rev().collect::<Vec<_>>());
        assert_eq!(forward, reversed);
        let hash = |value: &Deck| {
            let mut hasher = Fnv1a64::default();
            value.hash(&mut hasher);
            hasher.finish()
        };
        assert_eq!(hash(&forward), hash(&reversed));
        // 枚数が違えば等しくない。
        assert_ne!(forward, Deck::from(cards(1, 4)));
        // 同じ枚数でも、カードが違えば等しくない。
        let mut swapped = forward.clone();
        swapped[0] = card(9);
        assert_ne!(forward, swapped);
        // 同じカードでも、状態が違えば等しくない。
        let mut changed_state = forward.clone();
        changed_state[0].state_mut().cost = Timed::settled(1);
        assert_ne!(forward, changed_state);
    }

    #[test]
    fn walking_the_deck_gives_its_cards() {
        let deck = Deck::from(cards(1, 4));
        let seen: Vec<CardId> = (&deck).into_iter().map(ReserveCard::card).collect();
        assert_eq!(seen, vec![CardId::new(1), CardId::new(2), CardId::new(3)]);
        let owned: Vec<CardId> = deck.into_iter().map(|c| c.card()).collect();
        assert_eq!(owned, vec![CardId::new(1), CardId::new(2), CardId::new(3)]);
    }
}
