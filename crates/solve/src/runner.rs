//! 行動の実行、探索量の集計、探索の打ち切り。
//!
//! [`solve`](crate::solve) と [`find`](crate::find) はどちらも [`Runner`] を1つ持つ。
//! `keep_going` で続行を確認し、[`Solution`] に記録する探索量を集計するのは [`Runner`] だけ。

use alloc::vec::Vec;

use cardsim_core::{Action, HiddenGame, RandomClass, RandomRequest, RandomValue};

use crate::rules::{Refusal, Rules, Stepped};
use crate::{Answer, Solution};

/// 乱数の値を列挙して行動を試した結果。
pub(crate) enum Spread {
    /// すべての分岐で `leaf` が `true` を返した。
    Open,
    /// 見えない情報が必要な分岐か、`leaf` が `false` を返した分岐がある。
    Dead,
    /// `keep_going` が `false` を返した。
    Stopped,
}

/// 行動を流そうとした結果。
pub(crate) enum Ran {
    /// `keep_going` が `false` を返したので、行動を流していない。
    Stopped,
    /// 行動を流し終えた局面。
    Reached(HiddenGame),
    /// 乱数の値が尽きた。値を1つ足して流し直すときの候補（重複を除く）。
    Values(Vec<RandomValue>),
    /// 見えない情報が必要になったため、この分岐の探索を打ち切った。この行動は達成と数えない。
    Refused,
}

pub(crate) struct Runner<'a> {
    pub(crate) rules: Rules<'a>,
    keep_going: &'a mut dyn FnMut(u64) -> bool,
    steps: u64,
    replays: u64,
    deck_requests: u64,
    hidden_branches: u64,
}

impl<'a> Runner<'a> {
    pub(crate) fn new(rules: Rules<'a>, keep_going: &'a mut dyn FnMut(u64) -> bool) -> Self {
        Self {
            rules,
            keep_going,
            steps: 0,
            replays: 0,
            deck_requests: 0,
            hidden_branches: 0,
        }
    }

    /// `game` の合法手。見えない札の中身が必要な候補を除外した場合は、候補の数によらず呼び出しごとに1回と数える。
    pub(crate) fn legal_actions(&mut self, game: &HiddenGame) -> Vec<Action> {
        let (actions, dropped) = game.legal_actions_with_dropped(self.rules.db);
        if dropped {
            self.hidden_branches += 1;
        }
        actions
    }

    /// `values` を乱数の結果として `action` を流す。流す前に、それまでに流した回数を `keep_going` に渡す。
    pub(crate) fn run(&mut self, game: &HiddenGame, action: Action, values: &[RandomValue]) -> Ran {
        if !(self.keep_going)(self.steps) {
            return Ran::Stopped;
        }
        self.steps += 1;
        match self.rules.step(game, action, values) {
            Stepped::Reached(trial) => Ran::Reached(trial),
            Stepped::Refused(refusal) => self.refuse(refusal),
            Stepped::Asked { request, choices } => {
                self.replays += 1;
                // 相手のターンに入ってから相手だけが知る乱数を要求された場合は、値を試さずに打ち切るので数えない。
                if choices != Err(Refusal::AfterTurn) {
                    self.count_deck_request(&request);
                }
                match choices {
                    Ok(distinct) => Ran::Values(distinct),
                    Err(refusal) => self.refuse(refusal),
                }
            }
        }
    }

    /// 乱数の値の組ごとに `action` を実行し、値の組と実行後の局面を `leaf` に渡す。
    /// `leaf` が `false` を返すか、行動を実行できない分岐があれば、残りの値は試さない。
    pub(crate) fn spread(
        &mut self,
        game: &HiddenGame,
        action: Action,
        leaf: &mut impl FnMut(&Rules<'a>, &[RandomValue], HiddenGame) -> bool,
    ) -> Spread {
        self.spread_from(game, action, &mut Vec::new(), leaf)
    }

    fn spread_from(
        &mut self,
        game: &HiddenGame,
        action: Action,
        values: &mut Vec<RandomValue>,
        leaf: &mut impl FnMut(&Rules<'a>, &[RandomValue], HiddenGame) -> bool,
    ) -> Spread {
        match self.run(game, action, values) {
            Ran::Stopped => Spread::Stopped,
            Ran::Refused => Spread::Dead,
            Ran::Reached(trial) => {
                if leaf(&self.rules, values, trial) {
                    Spread::Open
                } else {
                    Spread::Dead
                }
            }
            Ran::Values(choices) => {
                for value in choices {
                    values.push(value);
                    let spread = self.spread_from(game, action, values, leaf);
                    values.pop();
                    if !matches!(spread, Spread::Open) {
                        return spread;
                    }
                }
                Spread::Open
            }
        }
    }

    /// ここまでに行動を実行した回数。
    pub(crate) fn steps(&self) -> u64 {
        self.steps
    }

    /// 調べ切って手順が無かったときの答え。
    pub(crate) fn no_win(&self) -> Answer {
        Answer::NoWin {
            hidden_branches: self.hidden_branches > 0,
        }
    }

    /// `answer` にここまでの探索量を添える。
    pub(crate) fn solution(&self, answer: Answer) -> Solution {
        Solution {
            answer,
            steps: self.steps,
            replays: self.replays,
            deck_requests: self.deck_requests,
            hidden_branches: self.hidden_branches,
        }
    }

    fn refuse(&mut self, refusal: Refusal) -> Ran {
        if refusal == Refusal::Hidden {
            self.hidden_branches += 1;
        }
        Ran::Refused
    }

    fn count_deck_request(&mut self, request: &RandomRequest) {
        if request.class == RandomClass::Constrained
            && request.candidates.iter().any(|value| {
                matches!(
                    value,
                    RandomValue::DeckCard { seat, .. } | RandomValue::UnseenDeckCard { seat }
                        if *seat == self.rules.seat
                )
            })
        {
            self.deck_requests += 1;
        }
    }
}
