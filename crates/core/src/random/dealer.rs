//! 運の結果を決める進行役、進行役への問い合わせ、進行役を預かる欄。

use alloc::boxed::Box;
use core::any::Any;

use super::{Halt, RandomValue, deck_card_value};
use crate::moments::{Notice, Stage, ViewEvent};
use crate::state::{Game, ReserveCard, ReserveState, Seat};
use crate::trace::{RandomClass, SeatSet};

/// 運の結果を決める側。
pub trait Dealer: Any + Send + Sync {
    /// 候補の中の番号を返す。`None` なら、この手をやめる。
    fn deal(&mut self, question: &Question<'_>) -> Option<usize>;

    /// 起きたことを知らせてほしいか。合法な手の初めに1回だけ聞く。
    ///
    /// [`Game::new_with`] と [`crate::HiddenGame::step_with`] では聞かない。
    fn listens(&self) -> bool {
        false
    }

    /// 出来事をその場で知らせる。[`Dealer::deal`] と `notice` は、問い合わせと出来事が発生した順に呼ばれる。
    ///
    /// `notice` では手を止められない。止めたい場合は次の `deal` で `None` を返すか、[`Dealer::finish`] で `false` を返す。
    /// 手が途中で止まっても、それまでに知らせた出来事の取り消しは通知しない。
    fn notice(&mut self, _notice: &Notice<'_>) {}

    /// 手の解決が最後まで成功したときだけ、最後の知らせの後に1回呼ぶ。`false` なら、この手を無かったことにする。
    fn finish(&mut self) -> bool {
        true
    }
}

/// 進行役への1回の問い合わせ。
///
/// 候補は借りて見せる。進行役が調べられるのは候補の数、`i` 番目の値、`i` 番目の値が指定した値と等しいかの3つだけ。
/// [`crate::HiddenGame`] の進行役が札そのものを持ち出せないように、山札も札も外へ渡さない。
pub struct Question<'a> {
    pub(super) class: RandomClass,
    pub(super) seat: Seat,
    pub(super) turn: u32,
    pub(super) candidates: Candidates<'a>,
}

#[derive(Clone, Copy)]
pub(super) enum Candidates<'a> {
    /// 値で並べた候補。
    Values(&'a [RandomValue]),
    /// `seat` の山札で `indices` が指すカード。`None` なら山札全体が候補。
    Deck {
        seat: Seat,
        deck: &'a [ReserveCard],
        indices: Option<&'a [usize]>,
    },
}

impl Question<'_> {
    /// 乱数の区分。結果を誰が知るか。
    pub fn class(&self) -> RandomClass {
        self.class
    }

    /// 乱数を引く側の席。山札から引くなら山札の持ち主。
    pub fn seat(&self) -> Seat {
        self.seat
    }

    /// 乱数を引く時点の通算ターン番号。
    pub fn turn(&self) -> u32 {
        self.turn
    }

    /// 重複を含む候補の数。必ず1以上。
    pub fn count(&self) -> usize {
        match self.candidates {
            Candidates::Values(values) => values.len(),
            Candidates::Deck { deck, indices, .. } => indices.map_or(deck.len(), <[usize]>::len),
        }
    }

    /// `i` 番目の候補の値。
    ///
    /// # Panics
    ///
    /// `i` が [`Question::count`] 以上のとき。
    pub fn value(&self, i: usize) -> RandomValue {
        match self.candidates {
            Candidates::Values(values) => values[i].clone(),
            Candidates::Deck {
                seat,
                deck,
                indices,
            } => deck_card_value(seat, &deck[indices.map_or(i, |indices| indices[i])]),
        }
    }

    /// `i` 番目の候補の値が `value` と等しいか。`self.value(i) == *value` と同じで、山札の候補では値を作らない。
    ///
    /// # Panics
    ///
    /// `i` が [`Question::count`] 以上のとき。
    pub fn equals(&self, i: usize, value: &RandomValue) -> bool {
        match self.candidates {
            Candidates::Values(values) => values[i] == *value,
            Candidates::Deck {
                seat,
                deck,
                indices,
            } => {
                let card = &deck[indices.map_or(i, |indices| indices[i])];
                match value {
                    RandomValue::DeckCard {
                        seat: at,
                        card: id,
                        state,
                    } => {
                        *at == seat
                            && card.seen().is_ok_and(|(held, own)| {
                                held == *id && is_state_value(state.as_deref(), own)
                            })
                    }
                    RandomValue::UnseenDeckCard { seat: at } => *at == seat && card.is_unseen(),
                    _ => false,
                }
            }
        }
    }
}

impl core::fmt::Debug for Question<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // 山札全体が出力されないよう、候補は数だけを表示する。
        f.debug_struct("Question")
            .field("class", &self.class)
            .field("seat", &self.seat)
            .field("turn", &self.turn)
            .field("count", &self.count())
            .finish_non_exhaustive()
    }
}

/// `value` が `state_value(state)` と等しいか。値を作らずに比べる。
fn is_state_value(value: Option<&ReserveState>, state: &ReserveState) -> bool {
    match value {
        None => state == &ReserveState::default(),
        Some(value) => value == state && state != &ReserveState::default(),
    }
}

/// 手を進める間だけ預かる進行役の欄。対局の状態ではないので、複製では空になり、等値比較に入らない。
///
/// `Game` を小さく保つために、箱を二重にする（`Box<dyn Dealer>` を裸で持つと2語になる）。
#[derive(Default)]
pub(crate) struct DealerSlot(pub(super) Option<Box<Box<dyn Dealer>>>);

impl DealerSlot {
    /// 預けた進行役を、同じ型で取り戻す。欄は空になる。
    fn take_back<D: Dealer>(&mut self) -> D {
        let Some(dealer) = self.0.take() else {
            unreachable!("the slot holds the lent dealer until it is taken back")
        };
        let dealer: Box<dyn Any> = *dealer;
        *dealer
            .downcast()
            .unwrap_or_else(|_| unreachable!("the dealer comes back as it was lent"))
    }
}

impl Clone for DealerSlot {
    fn clone(&self) -> Self {
        Self(None)
    }
}

impl core::fmt::Debug for DealerSlot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(if self.0.is_some() { "Dealer" } else { "None" })
    }
}

impl PartialEq for DealerSlot {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for DealerSlot {}

impl Game {
    /// 進行役を預かって `run` を実行し、預かった型のまま返す。`run` が成功したときだけ [`Dealer::finish`] を呼ぶ。
    pub(crate) fn with_dealer<D: Dealer>(
        &mut self,
        dealer: D,
        run: impl FnOnce(&mut Self) -> Result<(), Halt>,
    ) -> (D, Result<(), Halt>) {
        self.dealer = DealerSlot(Some(Box::new(Box::new(dealer))));
        // ここから取り戻すまで、`?` で抜けない。
        let result = run(self);
        let mut dealer: D = self.dealer.take_back();
        let result = result.and_then(|()| {
            if dealer.finish() {
                Ok(())
            } else {
                Err(Halt::Stopped)
            }
        });
        (dealer, result)
    }

    /// 進行役に盤面への参照を渡すため、`notice` を呼ぶ間だけ進行役を欄から取り出す。
    pub(crate) fn tell_dealer(
        &mut self,
        event: ViewEvent,
        known_to: SeatSet,
        stage: Option<Stage>,
    ) {
        let Some(mut dealer) = self.dealer.0.take() else {
            unreachable!("a listening dealer is in the slot while the action is applied")
        };
        dealer.notice(&Notice {
            event,
            known_to,
            stage,
            game: self,
        });
        self.dealer.0 = Some(dealer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardId;

    const FOLLOWER: u32 = 1;

    #[test]
    fn an_unseen_hand_candidate_matches_a_content_value_but_does_not_equal_it() {
        let (seat, position) = (Seat::Second, 1);
        let unseen = RandomValue::UnseenHandCard { seat, position };
        let actual = RandomValue::HandCard {
            seat,
            position,
            card: CardId::new(FOLLOWER),
        };
        let question = Question {
            class: RandomClass::Private,
            seat,
            turn: 1,
            candidates: Candidates::Values(core::slice::from_ref(&unseen)),
        };
        assert!(question.equals(0, &unseen));
        assert!(!question.equals(0, &actual));
        assert!(question.value(0).matches(&actual));
    }
}
