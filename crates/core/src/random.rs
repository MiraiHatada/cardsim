//! 対局の乱数。引く側は結果を誰が知るかの区分を名指しする。
//!
//! `GameRng` の中身はこのモジュールの外から触れないので、区分を書かずに乱数を引けない。
//!
//! 乱数の結果は [`RandomValue`] で表し、候補の並びを受け取って選ばれた値を返す。値は番号ではなく中身なので、候補の並べ方が変わっても同じものを指す。
//! `Game` は値の出どころを2つ持てる：seed から引く乱数と、外から与えた値の列（[`Game::give_values`]）。

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::action::ActionError;
use crate::card::CardId;
use crate::occurrence::Occurrence;
use crate::rng::Rng;
use crate::state::{DeckBottom, Game, InstanceId, ReserveCard, ReserveState, Seat, Unseen};
use crate::trace::RandomClass;

/// ランダムに決まった値。記録の値の行の中身になる。
/// 候補の並びの中の番号ではなく中身で表すので、候補の並べ方が変わっても同じものを指す。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RandomValue {
    /// 山札のカード。`state` は選んだカードの状態で、印刷されたままの状態なら `None`。
    DeckCard {
        seat: Seat,
        card: CardId,
        state: Option<Box<ReserveState>>,
    },
    /// 山札が0枚のときに引いたデッキの下のカード [rule:zones.deck-out]。
    DeckOut { seat: Seat, bottom: DeckBottom },
    /// 生成・変身の候補から選んだカードの種類。
    Card(CardId),
    /// 手札のカード。`position` は選んだ時点の手札の位置（0から）。
    HandCard {
        seat: Seat,
        position: u8,
        card: CardId,
    },
    /// 場のユニット。`position` は選んだ時点の場の位置（0から）。
    Unit {
        seat: Seat,
        position: u8,
        card: CardId,
    },
    /// リーダー。
    Leader(Seat),
    /// 選んだ選択肢の番号（0から、文面の順）。
    Choice(u8),
    /// 【信仰】の分配先（0から、3つのどれか）。
    Faith(u8),
    /// 中身の無い札だけの山札から選んだ札。どれを選んでも同じ値になる。
    UnseenDeckCard { seat: Seat },
    /// 手札から選んだ中身の無い札。`position` は選んだ時点の手札の位置（0オリジン）。
    UnseenHandCard { seat: Seat, position: u8 },
}

impl RandomValue {
    /// 場の0から数えた位置 `index` のユニット。
    pub(crate) fn unit(seat: Seat, index: usize, card: CardId) -> Self {
        Self::Unit {
            seat,
            position: index as u8,
            card,
        }
    }

    /// この値が実際に出た値 `actual` に当てはまるか。
    /// 中身の無い札ならカードの種類を問わず、山札では席、手札では席と位置で照合する。
    pub fn matches(&self, actual: &Self) -> bool {
        match (self, actual) {
            (Self::UnseenDeckCard { seat }, Self::DeckCard { seat: drawn, .. }) => seat == drawn,
            (
                Self::UnseenHandCard { seat, position },
                Self::HandCard {
                    seat: held,
                    position: at,
                    ..
                },
            ) => seat == held && position == at,
            _ => self == actual,
        }
    }
}

/// 与えた値の列が尽きた所の引き。呼ぶ側はその候補から次に与える値を選ぶ。
///
/// 値の列が尽きた後の最初の引きだけを表す（1回目の値が決まらないと、2回目の候補は決まらない）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RandomRequest {
    /// 乱数の区分。結果を誰が知るか。
    pub class: RandomClass,
    /// 乱数を引く側の席。`trace_random` に渡す席で、山札から引くなら山札の持ち主。
    pub seat: Seat,
    /// この引きが起きた通しのターン番号。
    pub turn: u32,
    /// 山札の全部から1枚引くだけの引きか（`take_deck_card_any` から来たか）。
    /// 条件つきの引き・山札から場に出す・写す・捨てるは偽。
    pub any_deck_card: bool,
    /// その引きの候補。core が並べたままの順で、同じ値は重なった数だけ並ぶ。重みはこの重なりで表す。
    pub candidates: Vec<RandomValue>,
}

/// 対局の乱数。`Game` が持つ。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GameRng(Rng);

impl GameRng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(Rng::new(seed))
    }
}

/// 外から与えた値の列。対局の状態ではないので、等値比較とハッシュに入らない。
///
/// `Game` を小さく保つために、中身は箱に入れる（与えた値で流すときだけ使う）。
#[derive(Clone, Debug, Default)]
pub(crate) struct GivenValues(Option<alloc::boxed::Box<GivenQueue>>);

#[derive(Clone, Debug, Default)]
struct GivenQueue {
    /// 前から順に使う値。
    queue: Vec<RandomValue>,
    /// 最初に起きた失敗。尽きたのと候補に無いのが両方起きたら、流れの中で先に起きた方を残す。
    failure: Option<GivenFailure>,
}

/// 与えた値で流したときの失敗。
#[derive(Clone, Debug)]
enum GivenFailure {
    /// 与えた値が候補に無い・種類が違う。
    Value,
    /// 与えた値の列が尽きた所の引き。
    NeedsValue(RandomRequest),
}

impl GivenQueue {
    /// 最初の失敗だけを残す。
    fn fail(&mut self, failure: GivenFailure) {
        if self.failure.is_none() {
            self.failure = Some(failure);
        }
    }
}

impl GivenValues {
    /// 与えた値の列で流す。
    pub(crate) fn new(values: Vec<RandomValue>) -> Self {
        Self(Some(alloc::boxed::Box::new(GivenQueue {
            queue: values,
            failure: None,
        })))
    }

    /// 与えられた値の列を置き換える。
    pub(crate) fn give(&mut self, values: Vec<RandomValue>) {
        self.0 = Some(alloc::boxed::Box::new(GivenQueue {
            queue: values,
            failure: None,
        }));
    }

    /// 与えた値で流しているか。
    pub(crate) fn is_given(&self) -> bool {
        self.0.is_some()
    }

    /// 次の値を使う。候補に無い・種類が違う・尽きたなら失敗にして候補の先頭を返す（呼んだ側の解決は続くが、`Game::step` が盤面ごと捨てる）。
    /// 尽きたときは、その引きの `class`・`seat`・`turn`・`any_deck_card`・候補を [`RandomRequest`] に残す。
    fn take(
        &mut self,
        class: RandomClass,
        seat: Seat,
        turn: u32,
        any_deck_card: bool,
        candidates: &[RandomValue],
    ) -> RandomValue {
        let Some(given) = self.0.as_mut() else {
            unreachable!("take is called only in the given-value mode")
        };
        if given.queue.is_empty() {
            // 残るのは最初の失敗だけなので、候補を写すのもそのときだけ（流し直すたびに通る道）。
            if given.failure.is_none() {
                given.fail(GivenFailure::NeedsValue(RandomRequest {
                    class,
                    seat,
                    turn,
                    any_deck_card,
                    candidates: candidates.to_vec(),
                }));
            }
            return candidates[0].clone();
        }
        let next = given.queue[0].clone();
        if candidates.contains(&next) {
            given.queue.remove(0);
            return next;
        }
        given.fail(GivenFailure::Value);
        candidates[0].clone()
    }

    /// 与えた値で流せなかったか（失敗したか、値が余った）。
    pub(crate) fn failed(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|given| given.failure.is_some() || !given.queue.is_empty())
    }

    /// 値を引くときに起きた最初の失敗。余った値は数えない。
    pub(crate) fn failure(&self) -> Option<ActionError> {
        match self.0.as_ref()?.failure.as_ref()? {
            GivenFailure::Value => Some(ActionError::RandomValue),
            GivenFailure::NeedsValue(request) => {
                Some(ActionError::NeedsValue(Box::new(request.clone())))
            }
        }
    }

    /// 試した指し手の結果。失敗していれば最初の失敗を返す。
    /// 失敗が無く値が余っていれば、指し手に与えた値が多すぎるので `ActionError::RandomValue`。
    pub(crate) fn outcome(&self) -> Result<(), ActionError> {
        if let Some(error) = self.failure() {
            return Err(error);
        }
        match self.0.as_ref() {
            Some(given) if !given.queue.is_empty() => Err(ActionError::RandomValue),
            _ => Ok(()),
        }
    }
}

impl PartialEq for GivenValues {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for GivenValues {}

impl core::hash::Hash for GivenValues {
    fn hash<H: core::hash::Hasher>(&self, _: &mut H) {}
}

impl Game {
    /// 公開：結果を両者が知る。場のユニットをランダムに選ぶなど。
    pub fn random_public(&mut self, candidates: &[RandomValue]) -> RandomValue {
        let seat = self.active().unwrap_or(Seat::First);
        self.random(RandomClass::Public, seat, candidates)
    }

    /// 候補が秘密：選んだ値は後で見えるが、候補の集まりと候補の中の並びは誰も知らない。山札から引くなど。`seat` は候補を持つプレイヤー。
    pub fn random_constrained(&mut self, seat: Seat, candidates: &[RandomValue]) -> RandomValue {
        self.random(RandomClass::Constrained, seat, candidates)
    }

    /// 本人だけ：引いたプレイヤーだけが知る。`seat` は結果を知るプレイヤー。
    pub fn random_private(&mut self, seat: Seat, candidates: &[RandomValue]) -> RandomValue {
        self.random(RandomClass::Private, seat, candidates)
    }

    /// 候補から1つ選び、候補の中の位置を返す。`candidates` は空でないこと。
    pub(crate) fn pick_public(&mut self, candidates: &[RandomValue]) -> usize {
        let chosen = self.random_public(candidates);
        Self::position_of(candidates, &chosen)
    }

    /// [`Game::random_constrained`] の候補の位置。
    pub(crate) fn pick_constrained(&mut self, seat: Seat, candidates: &[RandomValue]) -> usize {
        let chosen = self.random_constrained(seat, candidates);
        Self::position_of(candidates, &chosen)
    }

    /// [`Game::random_private`] の候補の位置。
    pub(crate) fn pick_private(&mut self, seat: Seat, candidates: &[RandomValue]) -> usize {
        let chosen = self.random_private(seat, candidates);
        Self::position_of(candidates, &chosen)
    }

    fn position_of(candidates: &[RandomValue], chosen: &RandomValue) -> usize {
        candidates
            .iter()
            .position(|candidate| candidate == chosen)
            .expect("the chosen value is one of the candidates")
    }

    /// 値の出どころで選ぶ。与えた値で流しているときは乱数を引かない。
    fn random(
        &mut self,
        class: RandomClass,
        seat: Seat,
        candidates: &[RandomValue],
    ) -> RandomValue {
        assert!(
            !candidates.is_empty(),
            "a random pick needs at least one candidate"
        );
        let value = if self.given.is_given() {
            self.given.take(class, seat, self.turn, false, candidates)
        } else {
            let index = self.rng.0.below(candidates.len());
            candidates[index].clone()
        };
        self.commit(Occurrence::Random {
            class,
            seat,
            n: candidates.len(),
            value: &value,
            drew: false,
        });
        value
    }

    /// 手札の `index` 番のカードの値。
    pub(crate) fn hand_value(&self, seat: Seat, index: usize) -> RandomValue {
        let position = index as u8;
        match self.player(seat).hand[index].seen() {
            Ok((card, _)) => RandomValue::HandCard {
                seat,
                position,
                card,
            },
            Err(Unseen) => RandomValue::UnseenHandCard { seat, position },
        }
    }

    /// 山札の `indices` の候補の値。席・カードID・状態（印刷されたままなら `None`）を持つ。`indices` はその時点の山札の位置。
    pub(crate) fn deck_values(&self, seat: Seat, indices: &[usize]) -> Vec<RandomValue> {
        indices
            .iter()
            .map(|&index| self.deck_value(seat, index))
            .collect()
    }

    /// 山札の `indices` から1枚選んで抜く。候補が空なら None（値も出さない）。
    /// `drew` は山札から引いたカードとして選んだか（`false` なら山札からそれ以外で選んだ）。
    pub(crate) fn take_deck_card(
        &mut self,
        seat: Seat,
        indices: &[usize],
        drew: bool,
    ) -> Option<ReserveCard> {
        if indices.is_empty() {
            return None;
        }
        let (value, position) = self.pick_deck_card(RandomClass::Constrained, seat, indices, false);
        self.commit(Occurrence::Random {
            class: RandomClass::Constrained,
            seat,
            n: indices.len(),
            value: &value,
            drew,
        });
        let index = indices[position];
        Some(self.player_mut(seat).deck.remove(index))
    }

    /// 山札のすべてのカードから1枚選んで抜く（引く）。候補の一覧を割り当てずに選ぶ（引くたびに呼ばれる）。
    pub(crate) fn take_deck_card_any(&mut self, seat: Seat) -> Option<ReserveCard> {
        let len = self.player(seat).deck.len();
        if len == 0 {
            return None;
        }
        let (value, position) = if self.given.is_given() {
            let indices: Vec<usize> = (0..len).collect();
            self.pick_deck_card(RandomClass::Constrained, seat, &indices, true)
        } else {
            let chosen = self.rng.0.below(len);
            let value = self.deck_value(seat, chosen);
            (value, self.first_equivalent_in_range(seat, len, chosen))
        };
        self.commit(Occurrence::Random {
            class: RandomClass::Constrained,
            seat,
            n: len,
            value: &value,
            drew: true,
        });
        Some(self.player_mut(seat).deck.remove(position))
    }

    /// 候補から1枚選び、その値と候補の中の位置を返す。乱数の記録は呼ぶ側が積む。
    fn pick_deck_card(
        &mut self,
        class: RandomClass,
        seat: Seat,
        indices: &[usize],
        any_deck_card: bool,
    ) -> (RandomValue, usize) {
        if self.given.is_given() {
            let candidates = self.deck_values(seat, indices);
            let value = self
                .given
                .take(class, seat, self.turn, any_deck_card, &candidates);
            let position = Self::position_of(&candidates, &value);
            (value, position)
        } else {
            let chosen = self.rng.0.below(indices.len());
            let value = self.deck_value(seat, indices[chosen]);
            (value, self.first_equivalent(seat, indices, chosen))
        }
    }

    /// 候補 `indices` の中から、`position` 番と同じカード・同じ状態の最初の位置。
    ///
    /// 同じ値になるカードが複数あるときは先頭の1枚を抜く。
    /// 乱数で流した対局と、その値を与えて流し直した対局が同じ個体を抜くため（同じ値のカードは入れ替えても同じ結果になる）。
    fn first_equivalent(&self, seat: Seat, indices: &[usize], position: usize) -> usize {
        let deck = &self.player(seat).deck;
        let chosen = &deck[indices[position]];
        indices
            .iter()
            .position(|&index| deck[index].deck_order(chosen).is_eq())
            .expect("the chosen candidate is in the list")
    }

    /// 山札の `0..len` の中から、`position` 番と同じカード・同じ状態の最初の位置。
    fn first_equivalent_in_range(&self, seat: Seat, len: usize, position: usize) -> usize {
        let deck = &self.player(seat).deck;
        let chosen = &deck[position];
        (0..len)
            .find(|&index| deck[index].deck_order(chosen).is_eq())
            .expect("the chosen candidate is in the range")
    }

    /// 山札の `index` 番のカードの値。
    fn deck_value(&self, seat: Seat, index: usize) -> RandomValue {
        match self.player(seat).deck[index].seen() {
            Ok((card, state)) => RandomValue::DeckCard {
                seat,
                card,
                state: state_value(state),
            },
            Err(Unseen) => RandomValue::UnseenDeckCard { seat },
        }
    }

    /// 場のユニットの値。
    pub(crate) fn unit_value(&self, id: InstanceId) -> Option<RandomValue> {
        let (seat, index) = self.find_unit(id)?;
        let unit = &self.player(seat).board[index];
        Some(RandomValue::unit(seat, index, unit.card))
    }

    /// 場のユニットの値の並び。
    pub(crate) fn unit_values(&self, ids: &[InstanceId]) -> Vec<RandomValue> {
        ids.iter()
            .map(|&id| self.unit_value(id).expect("a unit in the pool"))
            .collect()
    }
}

/// 値に持たせる状態。印刷されたままの状態は `None`（記録には変わった欄だけを書く）。
fn state_value(state: &ReserveState) -> Option<Box<ReserveState>> {
    (state != &ReserveState::default()).then(|| Box::new(state.clone()))
}
