//! 深さを1つずつ広げる探索。見えない札の中身を抜いた盤面（[`HiddenGame`]）だけを見る。

use alloc::vec::Vec;

use cardsim_core::{Action, HiddenGame, RandomValue, UnordMap};

use crate::mark::MAX_LINE;
use crate::plan::{Branch, Next, Node, NodeId, Plan};
use crate::rules::action_cost;
use crate::runner::{Ran, Runner};
use crate::{Answer, Solution};

/// 手順がいつまでも続く局面で再帰が際限なく深くならないように、調べる手数に上限を設ける。
/// `find` は対象の選択も含めて経路を最大 [`MAX_LINE`] 節に限るので、`MAX_LINE` 手まで調べれば `find` が見つける手順を除外せずに済む。
const MAX_DEPTH: u32 = 64;
const _: () = assert!(MAX_DEPTH as usize >= MAX_LINE);

/// 表に持つ、ある局面で分かったこと。
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    /// `length` 手以内に目標を達成できる手順と、その節。
    win: Option<(u32, NodeId)>,
    /// `n` 手以内には達成できない。
    none_through: Option<u32>,
    /// 何手かけても達成できない。
    never: bool,
}

/// 局面を調べた結果。
enum SearchOutcome {
    Win { length: u32, node: NodeId },
    NoWin { complete: bool },
    Stopped,
}

/// 行動を調べた結果。
enum ActionOutcome {
    Win { length: u32 },
    NoWin { complete: bool },
    Stopped,
}

pub(crate) struct Search<'a> {
    runner: Runner<'a>,
    memo: UnordMap<u64, Known>,
    nodes: Vec<Node>,
}

impl<'a> Search<'a> {
    pub(crate) fn new(runner: Runner<'a>) -> Self {
        Self {
            runner,
            memo: UnordMap::new(),
            nodes: Vec::new(),
        }
    }

    pub(crate) fn run(&mut self, root: &HiddenGame) -> Solution {
        // 最初から目標を達成している問いは、0手の手順を「見つかった」として返す。
        // 選ぶ途中の局面は行動を処理し終えていないので、`reaches_goal` は達成と数えない。
        if self.runner.rules.reaches_goal(root) {
            return self.runner.solution(Answer::Found(Plan::empty()));
        }
        for depth in 0..=MAX_DEPTH {
            match self.search(root, depth) {
                SearchOutcome::Win { length, node } => {
                    let nodes = core::mem::take(&mut self.nodes);
                    let plan = Plan::finish(&nodes, node, length);
                    return self.runner.solution(Answer::Found(plan));
                }
                SearchOutcome::NoWin { complete: true } => {
                    return self.runner.solution(self.runner.no_win());
                }
                SearchOutcome::NoWin { complete: false } => {}
                // 途中で止めたので、調べ切ったのは1手前まで。
                SearchOutcome::Stopped => {
                    return self.runner.solution(Answer::Unknown {
                        tested: depth.saturating_sub(1),
                    });
                }
            }
        }
        // 上限を超える手順があるかもしれないので「無い」とは答えない。
        self.runner.solution(Answer::Unknown { tested: MAX_DEPTH })
    }

    fn search(&mut self, game: &HiddenGame, depth: u32) -> SearchOutcome {
        let key = game.state_hash_up_to_ids();
        if let Some(known) = self.memo.get(&key).copied() {
            if known.never {
                return SearchOutcome::NoWin { complete: true };
            }
            if let Some((length, node)) = known.win
                && length <= depth
            {
                return SearchOutcome::Win { length, node };
            }
            if let Some(none) = known.none_through
                && depth <= none
            {
                return SearchOutcome::NoWin { complete: false };
            }
        }
        let result = self.visit(game, depth);
        if !matches!(result, SearchOutcome::Stopped) {
            self.remember(key, depth, &result);
        }
        result
    }

    fn remember(&mut self, key: u64, depth: u32, result: &SearchOutcome) {
        let mut known = self.memo.get(&key).copied().unwrap_or_default();
        match *result {
            SearchOutcome::Win { length, node } => {
                debug_assert!(!known.never, "a state cannot be both won and never won");
                if known.win.is_none_or(|(old, _)| length < old) {
                    known.win = Some((length, node));
                }
            }
            SearchOutcome::NoWin { complete: true } => known.never = true,
            SearchOutcome::NoWin { complete: false } => {
                known.none_through = Some(known.none_through.map_or(depth, |old| old.max(depth)));
            }
            SearchOutcome::Stopped => return,
        }
        self.memo.insert(key, known);
    }

    fn visit(&mut self, game: &HiddenGame, depth: u32) -> SearchOutcome {
        debug_assert!(
            !self.runner.rules.reaches_goal(game),
            "a position that reaches the goal is handled by the caller"
        );
        if self.runner.rules.is_terminal(game) {
            return SearchOutcome::NoWin { complete: true };
        }
        // 中身の無い札を尋ねて落とした候補は、深さを広げても調べられない。残りの合法手は調べる。
        let actions = self.runner.legal_actions(game);
        let mut any_cut = false;
        for action in actions {
            let cost = action_cost(action);
            if cost > depth {
                any_cut = true;
                continue;
            }
            match self.action(game, action, depth - cost, cost) {
                outcome @ SearchOutcome::Win { .. } => return outcome,
                SearchOutcome::NoWin { complete } => {
                    if !complete {
                        any_cut = true;
                    }
                }
                SearchOutcome::Stopped => return SearchOutcome::Stopped,
            }
        }
        SearchOutcome::NoWin { complete: !any_cut }
    }

    /// 行動を調べる。乱数の分岐はすべて試し、どの値でも達成できるときだけ達成できるとする。
    fn action(
        &mut self,
        game: &HiddenGame,
        action: Action,
        remaining: u32,
        cost: u32,
    ) -> SearchOutcome {
        let mut values = Vec::new();
        let mut branches = Vec::new();
        let mut longest = cost;
        let outcome = self.explore(
            game,
            action,
            &mut values,
            remaining,
            cost,
            &mut branches,
            &mut longest,
        );
        match outcome {
            ActionOutcome::Win { length } => {
                let id = NodeId::new(self.nodes.len());
                self.nodes.push(Node { action, branches });
                SearchOutcome::Win { length, node: id }
            }
            ActionOutcome::NoWin { complete } => SearchOutcome::NoWin { complete },
            ActionOutcome::Stopped => SearchOutcome::Stopped,
        }
    }

    /// 値を足しながら行動を流し、乱数の分岐をたどる。`values` は流し直しに与える値で、手順の分岐にもそのまま残す。
    #[expect(
        clippy::too_many_arguments,
        reason = "the recursion carries the action, the values so far and where the tree is built"
    )]
    fn explore(
        &mut self,
        game: &HiddenGame,
        action: Action,
        values: &mut Vec<RandomValue>,
        remaining: u32,
        cost: u32,
        branches: &mut Vec<Branch>,
        longest: &mut u32,
    ) -> ActionOutcome {
        let distinct = match self.runner.run(game, action, values) {
            Ran::Stopped => return ActionOutcome::Stopped,
            Ran::Reached(trial) => {
                if self.runner.rules.reaches_goal(&trial) {
                    branches.push(Branch {
                        values: values.clone(),
                        next: Next::Win,
                    });
                    *longest = (*longest).max(cost);
                    return ActionOutcome::Win { length: *longest };
                }
                return match self.search(&trial, remaining) {
                    SearchOutcome::Win { length, node } => {
                        branches.push(Branch {
                            values: values.clone(),
                            next: Next::Node(node),
                        });
                        *longest = (*longest).max(cost.saturating_add(length));
                        ActionOutcome::Win { length: *longest }
                    }
                    SearchOutcome::NoWin { complete } => ActionOutcome::NoWin { complete },
                    SearchOutcome::Stopped => ActionOutcome::Stopped,
                };
            }
            // 打ち切った分岐は、深さを広げても達成と数えられない。
            Ran::Refused => return ActionOutcome::NoWin { complete: true },
            Ran::Values(distinct) => distinct,
        };
        let mut cut = false;
        for value in distinct {
            values.push(value);
            let outcome = self.explore(game, action, values, remaining, cost, branches, longest);
            values.pop();
            match outcome {
                ActionOutcome::Win { .. } => {}
                // 何手かけても達成できない値が1つでもあれば、この行動では達成できない。残りの値は試さない。
                ActionOutcome::NoWin { complete: true } => {
                    return ActionOutcome::NoWin { complete: true };
                }
                ActionOutcome::NoWin { complete: false } => cut = true,
                ActionOutcome::Stopped => return ActionOutcome::Stopped,
            }
        }
        if cut {
            return ActionOutcome::NoWin { complete: false };
        }
        ActionOutcome::Win { length: *longest }
    }
}
