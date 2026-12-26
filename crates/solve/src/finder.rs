//! 点の高い手から深さ優先で探索し、目標を達成できる手順を1つ探す。
//!
//! 合法手を順に試し、乱数の値ごとに到達した局面に点を付ける（[`crate::score`]）。
//! どの値でも目標を達成できると分かったら、残りの手を試さずにその手を採用する。
//! 目標の達成判定と行動の実行は `solve` と共有する（[`crate::rules`]・[`crate::runner`]）。
//! 手順が見つからなかったときは [`Marks`] の記録から「無い」と言えるかを判定する。

use alloc::vec::Vec;

use cardsim_core::{Action, CardDb, HiddenGame, RandomValue};

use crate::mark::{Marks, Reach, Win};
use crate::plan::{Branch, Next, Node, NodeId, Plan};
use crate::rules::{Rules, action_cost};
use crate::runner::{Ran, Runner};
use crate::score::score;
use crate::{Answer, Question, Solution};

/// `question` の目標を達成する手順を1つ探す。最初に見つけた手順を返し、より短い手順は探さない。
///
/// [`Answer::Found`] の手順なら必ず目標を達成できるが、最短とは限らない。
/// 手順が見つからず、調べ漏れも無いと分かれば「無い」と答える。
/// 探索を打ち切ったか、調べ漏れの可能性があれば [`Answer::Unknown`]。何手まで手順が無いかは分からないので `tested` は常に0。
///
/// 行動を実行する前に毎回 `keep_going` にそれまでの実行回数（乱数の値を追加して再実行した分も含む）を渡す。
/// `false` が返ったら、その行動を実行せずに探索を打ち切る。
/// 同じ入力で同じ回数まで探索すれば答えも同じになる。
pub fn find(db: &CardDb, question: &Question, mut keep_going: impl FnMut(u64) -> bool) -> Solution {
    // 手番があり、見えない札の中身を隠せることは問いの作成時に確認済み。
    let root = question.hide().expect("the question was checked when made");
    let seat = root.active().expect("the question is inside a turn");
    let rules = Rules::new(db, seat, root.turn(), question.goal());
    let mut finder = Finder {
        runner: Runner::new(rules, &mut keep_going),
        marks: Marks::default(),
        nodes: Vec::new(),
    };
    let answer = finder.run(&root);
    finder.runner.solution(answer)
}

/// 局面を調べた結果。
#[derive(Clone, Copy)]
enum Explored {
    Won(Win),
    NotFound,
    /// `keep_going` が `false` を返した。
    Stopped,
}

/// 行動の実行結果。
enum Flowed {
    /// どの値でも目標を達成したか、探索を続けられる局面に到達した。
    Open,
    /// 探索を続けられない分岐があるため、この手を候補から外す。
    Dead,
    Stopped,
}

/// 乱数の値の組と、その値で行動を実行した結果。
struct Leaf {
    values: Vec<RandomValue>,
    /// 目標に達したなら `None`。
    state: Option<HiddenGame>,
}

/// すべての分岐を実行し、続きの探索を待つ行動。
struct Candidate {
    action: Action,
    leaves: Vec<Leaf>,
    score: i64,
}

struct Finder<'a> {
    runner: Runner<'a>,
    marks: Marks,
    nodes: Vec<Node>,
}

impl Finder<'_> {
    fn run(&mut self, root: &HiddenGame) -> Answer {
        // 最初から目標を達成している問いは、`solve` と同じく空の手順。
        if self.runner.rules.reaches_goal(root) {
            return Answer::Found(Plan::empty());
        }
        self.marks.open(root.state_hash());
        match self.explore(root, 0) {
            Explored::Won(win) => Answer::Found(Plan::finish(&self.nodes, win.node, win.length)),
            Explored::NotFound if self.marks.proves_no_win() => self.runner.no_win(),
            Explored::NotFound | Explored::Stopped => Answer::Unknown { tested: 0 },
        }
    }

    /// `game` から勝ち筋を探す。`depth` はここまでの節の数。
    fn explore(&mut self, game: &HiddenGame, depth: usize) -> Explored {
        if self.runner.rules.is_terminal(game) {
            return Explored::NotFound;
        }
        let mut actions = self.runner.legal_actions(game);
        // ターン終了は最後に試す。ほかは合法手の順のまま。
        actions.sort_by_key(|&action| action == Action::EndTurn);
        let mut candidates = Vec::new();
        for action in actions {
            let mut leaves = Vec::new();
            match self.flow(game, action, &mut Vec::new(), &mut leaves) {
                Flowed::Open => {}
                Flowed::Dead => continue,
                Flowed::Stopped => return Explored::Stopped,
            }
            // どの値でも目標を達成できると分かっていれば、残りの手は試さない。
            if let Some(win) = self.known(action, &leaves, depth) {
                return Explored::Won(win);
            }
            let score = leaves
                .iter()
                .filter_map(|leaf| leaf.state.as_ref())
                .map(|state| score(&self.runner.rules, state))
                .min()
                .unwrap_or(i64::MAX);
            candidates.push(Candidate {
                action,
                leaves,
                score,
            });
        }
        // 節の数が上限に達したら、次の局面には進まない。
        if self.marks.stops_at_limit(depth, !candidates.is_empty()) {
            return Explored::NotFound;
        }
        // 安定ソートで同点の手を合法手の順に保つ。ターン終了は点にかかわらず最後。
        candidates.sort_by_key(|candidate| {
            (
                candidate.action == Action::EndTurn,
                core::cmp::Reverse(candidate.score),
            )
        });
        for candidate in candidates {
            let joined = self.join(
                candidate.action,
                &candidate.leaves,
                |finder, state| match finder.reach(state, depth + 1) {
                    Explored::Won(win) => Ok(win),
                    missed @ (Explored::NotFound | Explored::Stopped) => Err(missed),
                },
            );
            match joined {
                Ok(win) => return Explored::Won(win),
                Err(Explored::Stopped) => return Explored::Stopped,
                // 手順の無い分岐がある手は使えないので、次の手を試す。
                Err(Explored::NotFound | Explored::Won(_)) => {}
            }
        }
        Explored::NotFound
    }

    /// `state` が未探索なら探索し、探索済みなら長さの上限内で手順を再利用する。
    fn reach(&mut self, state: &HiddenGame, depth: usize) -> Explored {
        let key = state.state_hash();
        match self.marks.reach(key, depth) {
            Reach::Won(win) => return Explored::Won(win),
            Reach::NotWon => return Explored::NotFound,
            Reach::Unexplored => {}
        }
        let explored = self.explore(state, depth);
        match explored {
            Explored::Won(win) => self.marks.close(key, Some(win)),
            Explored::NotFound => self.marks.close(key, None),
            // 打ち切った探索は「無い」と答えないので、印はそのままでよい。
            Explored::Stopped => {}
        }
        explored
    }

    /// `leaves` のどの分岐でも目標を達成できると分かっていれば、`action` の節を作る。
    fn known(&mut self, action: Action, leaves: &[Leaf], depth: usize) -> Option<Win> {
        self.join(action, leaves, |finder, state| {
            finder
                .marks
                .usable_win(state.state_hash(), depth + 1)
                .ok_or(())
        })
        .ok()
    }

    /// `leaves` の分岐をつないで `action` の節を作る。
    /// 目標に達していない分岐では `win_of` で続きの手順を求める。`Err` が返ったら節を作らずに戻る。
    fn join<E>(
        &mut self,
        action: Action,
        leaves: &[Leaf],
        mut win_of: impl FnMut(&mut Self, &HiddenGame) -> Result<Win, E>,
    ) -> Result<Win, E> {
        let mut branches = Vec::with_capacity(leaves.len());
        let mut length = 0;
        let mut height = 0;
        for leaf in leaves {
            let next = match &leaf.state {
                None => Next::Win,
                Some(state) => {
                    let win = win_of(self, state)?;
                    length = length.max(win.length);
                    height = height.max(win.height);
                    Next::Node(win.node)
                }
            };
            branches.push(Branch {
                values: leaf.values.clone(),
                next,
            });
        }
        let node = NodeId::new(self.nodes.len());
        self.nodes.push(Node { action, branches });
        Ok(Win {
            node,
            length: action_cost(action) + length,
            height: height + 1,
        })
    }

    /// 乱数の値の組ごとに `action` を実行し、結果を `leaves` に追加する。
    fn flow(
        &mut self,
        game: &HiddenGame,
        action: Action,
        values: &mut Vec<RandomValue>,
        leaves: &mut Vec<Leaf>,
    ) -> Flowed {
        match self.runner.run(game, action, values) {
            Ran::Stopped => Flowed::Stopped,
            Ran::Refused => Flowed::Dead,
            Ran::Reached(trial) => {
                let state = if self.runner.rules.reaches_goal(&trial) {
                    None
                } else if self.runner.rules.is_terminal(&trial)
                    || self.marks.rules_out(trial.state_hash())
                {
                    return Flowed::Dead;
                } else {
                    Some(trial)
                };
                leaves.push(Leaf {
                    values: values.clone(),
                    state,
                });
                Flowed::Open
            }
            Ran::Values(choices) => {
                for value in choices {
                    values.push(value);
                    let flowed = self.flow(game, action, values, leaves);
                    values.pop();
                    if !matches!(flowed, Flowed::Open) {
                        return flowed;
                    }
                }
                Flowed::Open
            }
        }
    }
}
