//! 指定した値を順に答える進行役。

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::{Dealer, Question, RandomValue};
use crate::state::Seat;
use crate::trace::RandomClass;

/// 与えた値を先頭から順に答える進行役。1手（[`crate::Game::new_with`] では初手）ごとに作る。
///
/// 次の値に当たる最初の候補を答える。答えられなければやめ、値が余れば [`Dealer::finish`] で断る。
/// どちらの理由も [`Values::failure`] に残る。
#[derive(Clone, Debug)]
pub struct Values {
    values: Vec<RandomValue>,
    /// 使用済みの値の数。
    used: usize,
    failure: Option<ValuesFailure>,
}

/// [`Values`] が手を止めた理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValuesFailure {
    /// 値を使い切った後に次の値を求められた。
    Exhausted(Box<Unanswered>),
    /// 次の値に当たる候補が無い。
    Mismatch,
    /// 手が終わっても値が余った。
    Leftover,
}

/// [`Values`] が値を使い切った後に受けた最初の問い合わせ。呼び出し側はこの候補から次に与える値を選ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unanswered {
    /// 乱数の区分。結果を誰が知るか。
    pub class: RandomClass,
    /// 乱数を引く側の席。山札から引くなら山札の持ち主。
    pub seat: Seat,
    /// 乱数を引く時点の通算ターン番号。
    pub turn: u32,
    /// 問い合わせの順序と重複を保った候補の並び。同じ値の出現回数がその値の重みになる。
    pub candidates: Vec<RandomValue>,
}

impl Values {
    pub fn new(values: Vec<RandomValue>) -> Self {
        Self {
            values,
            used: 0,
            failure: None,
        }
    }

    /// 値が原因で手が止まった理由。成功したときや、値以外の理由で止まったときは `None`。
    pub fn failure(&self) -> Option<&ValuesFailure> {
        self.failure.as_ref()
    }

    /// 問い合わせの控えを複製せずに [`Values::failure`] の結果を取り出す。
    pub fn into_failure(self) -> Option<ValuesFailure> {
        self.failure
    }
}

impl Dealer for Values {
    fn deal(&mut self, question: &Question<'_>) -> Option<usize> {
        let Some(next) = self.values.get(self.used) else {
            self.failure = Some(ValuesFailure::Exhausted(Box::new(Unanswered {
                class: question.class(),
                seat: question.seat(),
                turn: question.turn(),
                candidates: (0..question.count()).map(|i| question.value(i)).collect(),
            })));
            return None;
        };
        let found = (0..question.count()).find(|&i| question.equals(i, next));
        match found {
            Some(_) => self.used += 1,
            None => self.failure = Some(ValuesFailure::Mismatch),
        }
        found
    }

    fn finish(&mut self) -> bool {
        let all_used = self.used == self.values.len();
        if !all_used {
            self.failure = Some(ValuesFailure::Leftover);
        }
        all_used
    }
}
