//! 対局の乱数。乱数を引く側が、結果を誰が知るかに応じて区分を指定する。
//!
//! `GameRng` の中身はこのモジュールの外から触れないので、区分を書かずに乱数を引けない。
//!
//! 乱数の結果は、候補の中の位置ではなく選んだ値そのものを表す [`RandomValue`] で記録する。
//! 乱数の種から結果を決めるか、手を進める間だけ預かる進行役（[`Dealer`]）に尋ねる。
//! 結果をあらかじめ指定するときは、与えた値を順に答える進行役 [`Values`] を使う。

mod dealer;
mod values;

use alloc::boxed::Box;
use alloc::vec::Vec;

use dealer::Candidates;
pub(crate) use dealer::DealerSlot;
pub use dealer::{Dealer, Question};
pub use values::{Unanswered, Values, ValuesFailure};

use crate::card::CardId;
use crate::occurrence::Occurrence;
use crate::rng::Rng;
use crate::state::{DeckBottom, Game, InstanceId, ReserveCard, ReserveState, Seat, Unseen};
use crate::trace::RandomClass;

/// ランダムに決まった値。対局記録では値の行に書く。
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
    /// 生成・変身の候補などから選んだカードのID。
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

/// 盤面を変更する処理が途中で止まった理由。
///
/// 受け取った側は、残りの効果・次の問い合わせ・決着・記録の追加をせずに `?` で上へ返す。
/// 評価とそのための仮の実行は [`Unseen`] を返す。`Halt` から `Unseen` への変換を定義せず、評価中に進行役の停止を見落とすのを防ぐ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Halt {
    /// 進行役がやめた。[`Dealer::finish`] が断ったときも含む。
    Stopped,
    /// 進行役の答えた番号が候補の外。
    OutOfRange,
    /// 中身の無い札が要った。
    Unseen,
}

impl From<Unseen> for Halt {
    fn from(_: Unseen) -> Self {
        Self::Unseen
    }
}

/// [`Game::ask`] に渡す候補。山札は `ask` の中で借りるので、山札内の位置だけを渡す。
#[derive(Clone, Copy)]
enum Pool<'a> {
    Values(&'a [RandomValue]),
    /// 山札の位置。`None` は山札の全部。
    Deck(Option<&'a [usize]>),
}

/// 対局の乱数。`Game` が持つ。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GameRng(Rng);

impl GameRng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(Rng::new(seed))
    }
}

impl Game {
    /// 公開：結果を両者が知る。場のユニットをランダムに選ぶなど。
    pub(crate) fn random_public(
        &mut self,
        candidates: &[RandomValue],
    ) -> Result<RandomValue, Halt> {
        let seat = self.active().unwrap_or(Seat::First);
        self.random(RandomClass::Public, seat, candidates)
    }

    /// 候補が秘密：山札から引く場合など、乱数の出来事では候補も結果も両者に知らせない。`seat` は候補を持つプレイヤー。
    pub(crate) fn random_constrained(
        &mut self,
        seat: Seat,
        candidates: &[RandomValue],
    ) -> Result<RandomValue, Halt> {
        self.random(RandomClass::Constrained, seat, candidates)
    }

    /// 本人だけ：引いたプレイヤーだけが知る。`seat` は結果を知るプレイヤー。
    pub(crate) fn random_private(
        &mut self,
        seat: Seat,
        candidates: &[RandomValue],
    ) -> Result<RandomValue, Halt> {
        self.random(RandomClass::Private, seat, candidates)
    }

    /// 候補から1つ選び、候補の中の位置を返す。`candidates` は空でないこと。
    pub(crate) fn pick_public(&mut self, candidates: &[RandomValue]) -> Result<usize, Halt> {
        let chosen = self.random_public(candidates)?;
        Ok(Self::position_of(candidates, &chosen))
    }

    /// [`Game::random_constrained`] の候補の位置。
    pub(crate) fn pick_constrained(
        &mut self,
        seat: Seat,
        candidates: &[RandomValue],
    ) -> Result<usize, Halt> {
        let chosen = self.random_constrained(seat, candidates)?;
        Ok(Self::position_of(candidates, &chosen))
    }

    /// [`Game::random_private`] の候補の位置。
    pub(crate) fn pick_private(
        &mut self,
        seat: Seat,
        candidates: &[RandomValue],
    ) -> Result<usize, Halt> {
        let chosen = self.random_private(seat, candidates)?;
        Ok(Self::position_of(candidates, &chosen))
    }

    fn position_of(candidates: &[RandomValue], chosen: &RandomValue) -> usize {
        candidates
            .iter()
            .position(|candidate| candidate == chosen)
            .expect("the chosen value is one of the candidates")
    }

    /// 候補から1つ選び、候補の中の番号を返す。進行役を預かっていれば尋ね、無ければ種から引く。
    fn ask(&mut self, class: RandomClass, seat: Seat, pool: Pool<'_>) -> Result<usize, Halt> {
        // 進行役の欄と `players` は別の欄として借りる。
        let candidates = match pool {
            Pool::Values(values) => Candidates::Values(values),
            Pool::Deck(indices) => Candidates::Deck {
                seat,
                deck: self.players[seat.index()].deck.cards(),
                indices,
            },
        };
        let question = Question {
            class,
            seat,
            turn: self.turn,
            candidates,
        };
        let count = question.count();
        assert!(count > 0, "a random pick needs at least one candidate");
        match self.dealer.0.as_deref_mut() {
            Some(dealer) => match dealer.deal(&question) {
                Some(chosen) if chosen < count => Ok(chosen),
                Some(_) => Err(Halt::OutOfRange),
                None => Err(Halt::Stopped),
            },
            None => {
                assert!(self.seeded.0, "a draw needs a seed or a dealer");
                Ok(self.rng.0.below(count))
            }
        }
    }

    /// 値の候補から選ぶ。
    fn random(
        &mut self,
        class: RandomClass,
        seat: Seat,
        candidates: &[RandomValue],
    ) -> Result<RandomValue, Halt> {
        let chosen = self.ask(class, seat, Pool::Values(candidates))?;
        let value = candidates[chosen].clone();
        self.commit(Occurrence::Random {
            class,
            seat,
            n: candidates.len(),
            value: &value,
            drew: false,
        });
        Ok(value)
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

    /// 山札で `indices` が指すカードから1枚選んで抜く。候補が空なら乱数を引かずに `None` を返す。
    /// `drew` はそのカードを引いたときだけ `true`。
    pub(crate) fn take_deck_card(
        &mut self,
        seat: Seat,
        indices: &[usize],
        drew: bool,
    ) -> Result<Option<ReserveCard>, Halt> {
        if indices.is_empty() {
            return Ok(None);
        }
        let position = self.pick_deck(RandomClass::Constrained, seat, Some(indices), drew)?;
        Ok(Some(self.player_mut(seat).deck.remove(indices[position])))
    }

    /// 山札全体から1枚引く。引くたびに候補の `Vec` を作らずに済むよう、山札を直接参照する。
    pub(crate) fn take_deck_card_any(&mut self, seat: Seat) -> Result<Option<ReserveCard>, Halt> {
        if self.player(seat).deck.is_empty() {
            return Ok(None);
        }
        let position = self.pick_deck(RandomClass::Constrained, seat, None, true)?;
        Ok(Some(self.player_mut(seat).deck.remove(position)))
    }

    /// 山札の `indices`（`None` は全部）の候補から1枚選び、候補の中の位置を返す。
    /// 山札は変えない。
    pub(crate) fn pick_deck(
        &mut self,
        class: RandomClass,
        seat: Seat,
        indices: Option<&[usize]>,
        drew: bool,
    ) -> Result<usize, Halt> {
        let chosen = self.ask(class, seat, Pool::Deck(indices))?;
        let len = self.player(seat).deck.len();
        let (n, position, index) = match indices {
            Some(indices) => {
                let position = self.first_equivalent(seat, indices, chosen);
                (indices.len(), position, indices[position])
            }
            None => {
                let position = self.first_equivalent_in_range(seat, len, chosen);
                (len, position, position)
            }
        };
        let value = deck_card_value(seat, &self.player(seat).deck[index]);
        self.commit(Occurrence::Random {
            class,
            seat,
            n,
            value: &value,
            drew,
        });
        Ok(position)
    }

    /// 候補 `indices` の中から、`position` 番と同じカード・同じ状態の最初の位置。
    ///
    /// 同じ値の候補が複数あれば、進行役がどれを選んでも候補の並びで最初の個体を使う。
    /// 乱数で進めた対局と、その結果を順に与えて再生した対局で同じ個体を選ぶため。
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

/// 山札のカード `card` の値。`seat` は山札の持ち主。
fn deck_card_value(seat: Seat, card: &ReserveCard) -> RandomValue {
    match card.seen() {
        Ok((card, state)) => RandomValue::DeckCard {
            seat,
            card,
            state: state_value(state),
        },
        Err(Unseen) => RandomValue::UnseenDeckCard { seat },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{CardDb, CardDef, CardKind};
    use crate::trace::{Event, SeatSet};

    const FOLLOWER: u32 = 1;

    /// 1種類のフォロワーだけのデッキで始めた対局。
    fn game(seed: u64) -> (CardDb, Game) {
        let mut db = CardDb::new();
        db.insert(CardDef {
            id: CardId::new(FOLLOWER),
            kind: CardKind::Follower,
            cost: 1,
            atk: 1,
            life: 1,
            ..Default::default()
        });
        let deck = alloc::vec![CardId::new(FOLLOWER); 40];
        let game = Game::new(&db, [deck.clone(), deck], seed).expect("a valid deck");
        (db, game)
    }

    fn cards<const N: usize>() -> [RandomValue; N] {
        core::array::from_fn(|i| RandomValue::Card(CardId::new(FOLLOWER + i as u32)))
    }

    /// 記録に積まれた乱数の区分。
    fn random_classes(game: &Game) -> Vec<RandomClass> {
        game.trace()
            .expect("the game is sealed")
            .events()
            .filter_map(|event| match event {
                Event::Random { class, .. } => Some(*class),
                _ => None,
            })
            .collect()
    }

    /// 乱数の列は区分によらず1本で、区分と席は選ぶ値を変えない。
    /// 区分を混ぜて続けて引いた値の並びが、同じ盤面から区分を固定して同じ回数引いた値の並びと等しいことを確かめる。
    #[test]
    fn the_seat_and_the_class_do_not_change_the_random_stream() {
        let (_, game) = game(7);
        let start = random_classes(&game).len();
        let candidates = cards::<4>();
        const DRAWS: usize = 5;
        // 区分と席を混ぜて引く。
        let mut mixed = game.clone();
        let mixed_values: Vec<RandomValue> = (0..DRAWS)
            .map(|index| match index % 4 {
                0 => mixed.random_public(&candidates),
                1 => mixed.random_constrained(Seat::First, &candidates),
                2 => mixed.random_constrained(Seat::Second, &candidates),
                _ => mixed.random_private(Seat::Second, &candidates),
            })
            .collect::<Result<_, _>>()
            .expect("a seeded game draws");
        // 同じ盤面から、区分を固定して同じ回数引く。
        let mut public = game.clone();
        let public_values: Vec<RandomValue> = (0..DRAWS)
            .map(|_| public.random_public(&candidates))
            .collect::<Result<_, _>>()
            .expect("a seeded game draws");
        let mut constrained = game.clone();
        let constrained_values: Vec<RandomValue> = (0..DRAWS)
            .map(|_| constrained.random_constrained(Seat::Second, &candidates))
            .collect::<Result<_, _>>()
            .expect("a seeded game draws");
        let mut private = game.clone();
        let private_values: Vec<RandomValue> = (0..DRAWS)
            .map(|_| private.random_private(Seat::Second, &candidates))
            .collect::<Result<_, _>>()
            .expect("a seeded game draws");
        assert_eq!(
            mixed_values, public_values,
            "the class does not change the stream"
        );
        assert_eq!(
            mixed_values, constrained_values,
            "the class does not change the stream"
        );
        assert_eq!(
            mixed_values, private_values,
            "the class does not change the stream"
        );
        let expected_classes: Vec<RandomClass> = (0..DRAWS)
            .map(|index| match index % 4 {
                0 => RandomClass::Public,
                1 | 2 => RandomClass::Constrained,
                _ => RandomClass::Private,
            })
            .collect();
        assert_eq!(&random_classes(&mixed)[start..], &expected_classes[..]);
    }

    #[test]
    fn the_random_classes_record_who_knows_the_result() {
        let (db, mut g) = game(1);
        // 初手を引く値が混ざらないように、封を解いてから今の盤面で封をする。
        g.detach_with_seed(1);
        g.seal_setup(&db).expect("the setup seals");
        let candidates = cards::<5>();
        g.random_public(&candidates).expect("a seeded game draws");
        g.random_constrained(Seat::First, &candidates)
            .expect("a seeded game draws");
        g.random_private(Seat::Second, &candidates)
            .expect("a seeded game draws");
        let random: Vec<_> = g
            .trace()
            .expect("the game is sealed")
            .events()
            .filter_map(|event| match event {
                Event::Random {
                    class,
                    seat,
                    n,
                    value,
                    ..
                } => Some((*class, *seat, n.truth, n.known_to, value.known_to)),
                _ => None,
            })
            .collect();
        assert_eq!(
            random,
            alloc::vec![
                (
                    RandomClass::Public,
                    Seat::First,
                    5,
                    SeatSet::ALL,
                    SeatSet::ALL
                ),
                (
                    RandomClass::Constrained,
                    Seat::First,
                    5,
                    SeatSet::NONE,
                    SeatSet::NONE
                ),
                (
                    RandomClass::Private,
                    Seat::Second,
                    5,
                    SeatSet::of(Seat::Second),
                    SeatSet::of(Seat::Second)
                ),
            ],
            "the count is known to the same player as the value"
        );
    }

    /// 種も進行役も無い対局で乱数を引こうとするとパニックする。
    #[test]
    #[should_panic(expected = "a draw needs a seed or a dealer")]
    fn a_draw_without_a_seed_or_a_dealer_panics() {
        let (_, mut g) = game(1);
        g.seeded = crate::state::Seeded(false);
        let _ = g.random_public(&cards::<2>());
    }

    /// 問い合わせごとに区分・席・ターンを控え、先頭の候補を答える進行役。
    #[derive(Default)]
    struct Noted(Vec<(RandomClass, Seat, u32)>);

    impl Dealer for Noted {
        fn deal(&mut self, question: &Question<'_>) -> Option<usize> {
            self.0
                .push((question.class(), question.seat(), question.turn()));
            Some(0)
        }
    }

    /// 結果を知る席は手番の席と違うことがある。
    #[test]
    fn a_dealer_is_told_the_class_and_the_seat_that_knows_the_result() {
        let (_, mut game) = game(1);
        game.phase = crate::state::Phase::Main(Seat::First);
        game.turn = 5;
        let values = cards::<2>();
        let (noted, result) = game.with_dealer(Noted::default(), |game| {
            game.pick_public(&values)?;
            game.pick_private(Seat::Second, &values)?;
            game.pick_constrained(Seat::Second, &values)?;
            Ok(())
        });
        assert_eq!(result, Ok(()));
        assert_eq!(
            noted.0,
            [
                (RandomClass::Public, Seat::First, 5),
                (RandomClass::Private, Seat::Second, 5),
                (RandomClass::Constrained, Seat::Second, 5),
            ]
        );
    }

    /// いつも同じ答えを返す進行役。
    struct Always(Option<usize>);

    impl Dealer for Always {
        fn deal(&mut self, _: &Question<'_>) -> Option<usize> {
            self.0
        }
    }

    /// 運を引く関数はどれも、進行役の停止を上へ返し、同じ値の候補は先頭を選び、乱数の状態を変えない。
    #[test]
    fn every_pick_returns_the_halt_and_leaves_the_random_untouched() {
        type Pick = fn(&mut Game, &[RandomValue]) -> Result<Option<usize>, Halt>;
        let picks: [(&str, Pick); 5] = [
            ("public", |g, values| g.pick_public(values).map(Some)),
            ("constrained", |g, values| {
                g.pick_constrained(Seat::First, values).map(Some)
            }),
            ("private", |g, values| {
                g.pick_private(Seat::First, values).map(Some)
            }),
            ("some deck cards", |g, _| {
                g.take_deck_card(Seat::First, &[0, 1, 2], true)
                    .map(|_| None)
            }),
            ("any deck card", |g, _| {
                g.take_deck_card_any(Seat::First).map(|_| None)
            }),
        ];
        let (_, game) = game(3);
        let [a, b] = cards::<2>();
        let values = [a.clone(), b, a];
        for (name, pick) in picks {
            let run = |answer| {
                let mut board = game.clone();
                let mut picked = None;
                let (_, result) = board.with_dealer(Always(answer), |board| {
                    picked = pick(board, &values)?;
                    Ok(())
                });
                assert_eq!(board.rng, game.rng, "{name}");
                result.map(|()| picked)
            };
            assert_eq!(run(None), Err(Halt::Stopped), "{name}");
            assert_eq!(run(Some(99)), Err(Halt::OutOfRange), "{name}");
            let last = run(Some(2)).expect("the answer is a candidate");
            assert!(matches!(last, None | Some(0)), "{name}: {last:?}");
        }
    }
}
