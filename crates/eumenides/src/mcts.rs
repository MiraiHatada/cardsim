//! 候補の盤面ごとのUCTの木構造をまとめるMCTS。

use std::sync::Arc;

use cardsim_core::{Action, CardDb, Game, Outcome, Phase, Rng, Seat};

use crate::root::{DeckBelief, Roots};
use crate::{
    Agent, NetLeaf, Thought, ThoughtCandidate, Weights, evaluate, greedy_act, mulligan_mask,
    uncompared_thought,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rollout {
    Random,
    Greedy,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Leaf {
    #[default]
    Heuristic,
    Net(Arc<NetLeaf>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MctsConfig {
    /// ルートにする候補の数（木構造1つに候補1つ）。
    pub candidates: usize,
    pub iterations: usize,
    pub exploration: f32,
    pub rollout: Rollout,
    pub horizon_turns: u32,
    pub eval_scale: f32,
    pub weights: Weights,
    pub leaf: Leaf,
    /// 相手のデッキをどう知るか。
    pub deck_belief: DeckBelief,
}

impl Default for MctsConfig {
    fn default() -> Self {
        Self {
            candidates: 8,
            iterations: 200,
            exploration: 1.0,
            // 既定はランダムなロールアウト。貪欲なロールアウトより、`GreedyAgent` を相手にしたときの勝率が高い。
            rollout: Rollout::Random,
            horizon_turns: 2,
            eval_scale: 10.0,
            weights: Weights::default(),
            leaf: Leaf::Heuristic,
            deck_belief: DeckBelief::default(),
        }
    }
}

#[derive(Clone, Debug)]
struct Node {
    actor: Option<Seat>,
    untried: Vec<Action>,
    children: Vec<(Action, usize)>,
    visits: u32,
    value_sum: f32,
}

impl Node {
    fn new(db: &CardDb, state: &Game) -> Self {
        let actor = state.deciding_seat();
        let untried = if actor.is_some() {
            state.legal_actions(db)
        } else {
            Vec::new()
        };
        Self {
            actor,
            untried,
            children: Vec::new(),
            visits: 0,
            value_sum: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MctsAgent {
    rng: Rng,
    pub config: MctsConfig,
    last_thought: Option<Thought>,
    blind_moves: u32,
}

impl MctsAgent {
    pub fn new(seed: u64, config: MctsConfig) -> Self {
        Self {
            rng: Rng::new(seed),
            config,
            last_thought: None,
            blind_moves: 0,
        }
    }

    fn playout(&mut self, db: &CardDb, state: &mut Game, me: Seat) -> f32 {
        let start_turn = state.turn;
        let stop_turn = start_turn.saturating_add(self.config.horizon_turns);

        for _ in 0..200 {
            if state.is_over() || state.turn >= stop_turn {
                break;
            }
            let action = match self.config.rollout {
                Rollout::Random => {
                    let legal = state.legal_actions(db);
                    legal[self.rng.below(legal.len())]
                }
                Rollout::Greedy => greedy_act(db, state, &self.config.weights, &mut self.rng),
            };
            state
                .step(db, action)
                .expect("legal action in MCTS playout must succeed");
        }

        match state.phase {
            Phase::Over(Outcome::Win(winner)) => {
                if winner == me {
                    1.0
                } else {
                    -1.0
                }
            }
            Phase::Over(Outcome::Draw) => 0.0,
            _ => match &self.config.leaf {
                Leaf::Heuristic => {
                    (evaluate(state, db, me, &self.config.weights) / self.config.eval_scale).tanh()
                }
                Leaf::Net(net_leaf) => net_leaf.eval(db, state, me),
            },
        }
    }
}

impl Agent for MctsAgent {
    fn name(&self) -> &'static str {
        "mcts"
    }

    fn act(&mut self, db: &CardDb, game: &Game) -> Action {
        let (action, thought) = self.act_with_thought(db, game);
        self.last_thought = Some(thought);
        action
    }

    fn last_thought(&self) -> Option<Thought> {
        self.last_thought.clone()
    }

    fn blind_moves(&self) -> u32 {
        self.blind_moves
    }
}

impl MctsAgent {
    /// [`Agent::act`] に、判断の根拠にしたルートの統計を添えたもの。統計は対局中の画面の候補に載る。
    fn act_with_thought(&mut self, db: &CardDb, game: &Game) -> (Action, Thought) {
        let me = game.deciding_seat().expect("act called when game is over");

        let actions = game.legal_actions(db);
        assert!(!actions.is_empty(), "act called with no legal actions");
        if actions.len() == 1 {
            return (actions[0], uncompared_thought(actions[0]));
        }

        if let Phase::Mulligan(_) = game.phase {
            let swap = mulligan_mask(db, game, me);
            let desired = Action::Mulligan { swap };
            let chosen = if actions.contains(&desired) {
                desired
            } else {
                actions
                    .into_iter()
                    .find(|a| matches!(a, Action::Mulligan { .. }))
                    .expect("legal actions in Mulligan phase must contain a Mulligan")
            };
            return (chosen, uncompared_thought(chosen));
        }

        // 観測は1手に1回。ルートはここからだけ作り、真の盤面は探索に渡さない。
        let mut roots = Roots::new(db, game, me, &self.config.deck_belief);
        self.search_on_roots(db, me, &actions, |seed| roots.root(seed))
    }

    /// `root` が種から作る候補で探索し、手を選ぶ。作れなかった候補は飛ばし、1つも作れなければ合法手から一様に選ぶ。
    fn search_on_roots(
        &mut self,
        db: &CardDb,
        me: Seat,
        actions: &[Action],
        mut root: impl FnMut(u64) -> Option<Game>,
    ) -> (Action, Thought) {
        let mut total_visits = vec![0u32; actions.len()];
        let mut total_value = vec![0.0f32; actions.len()];
        let mut nodes: Vec<Node> = Vec::with_capacity(self.config.iterations + 1);
        let mut path: Vec<usize> = Vec::with_capacity(32);
        let mut made = 0usize;

        for _ in 0..self.config.candidates.max(1) {
            let det_seed = self.rng.next_u64();
            let Some(root) = root(det_seed) else {
                continue;
            };
            made += 1;
            debug_assert_eq!(root.legal_actions(db), actions);

            nodes.clear();
            nodes.push(Node {
                actor: Some(me),
                untried: actions.to_vec(),
                children: Vec::with_capacity(actions.len()),
                visits: 0,
                value_sum: 0.0,
            });

            for _ in 0..self.config.iterations {
                let mut node_idx = 0usize;
                let mut state = root.clone();
                path.clear();
                path.push(0);

                // 選択
                while nodes[node_idx].untried.is_empty() && !nodes[node_idx].children.is_empty() {
                    let parent = &nodes[node_idx];
                    let ln_parent = (parent.visits as f32).ln();
                    let mut best_action = parent.children[0].0;
                    let mut best_child = parent.children[0].1;
                    let mut best_ucb = f32::NEG_INFINITY;

                    for &(action, child_idx) in &parent.children {
                        let child = &nodes[child_idx];
                        let visits = child.visits as f32;
                        let mean = child.value_sum / visits;
                        let ucb = mean + self.config.exploration * (ln_parent / visits).sqrt();
                        if ucb > best_ucb {
                            best_ucb = ucb;
                            best_action = action;
                            best_child = child_idx;
                        }
                    }

                    state
                        .step(db, best_action)
                        .expect("legal action in MCTS selection must succeed");
                    node_idx = best_child;
                    path.push(node_idx);
                }

                // 展開
                if !nodes[node_idx].untried.is_empty() {
                    let untried_len = nodes[node_idx].untried.len();
                    let pick_idx = self.rng.below(untried_len);
                    let action = nodes[node_idx].untried.swap_remove(pick_idx);

                    state
                        .step(db, action)
                        .expect("legal action in MCTS expansion must succeed");
                    let child_node = Node::new(db, &state);
                    let child_idx = nodes.len();
                    nodes.push(child_node);
                    nodes[node_idx].children.push((action, child_idx));
                    node_idx = child_idx;
                    path.push(node_idx);
                }

                // シミュレーション
                let v = self.playout(db, &mut state, me);

                // 逆伝播
                nodes[0].visits += 1;
                for i in 1..path.len() {
                    let parent_idx = path[i - 1];
                    let child_idx = path[i];
                    let mover = nodes[parent_idx]
                        .actor
                        .expect("non-leaf node in path must have an actor");
                    let child = &mut nodes[child_idx];
                    child.visits += 1;
                    if mover == me {
                        child.value_sum += v;
                    } else {
                        child.value_sum -= v;
                    }
                }
            }

            for &(act, child_idx) in &nodes[0].children {
                let pos = actions
                    .iter()
                    .position(|&a| a == act)
                    .expect("root child action must be in root legal actions");
                total_visits[pos] += nodes[child_idx].visits;
                total_value[pos] += nodes[child_idx].value_sum;
            }
        }

        // 候補の有無は訪問回数では判定できない。反復回数が0なら候補があっても訪問回数は0になる。
        if made == 0 {
            let chosen = actions[self.rng.below(actions.len())];
            self.blind_moves += 1;
            return (chosen, uncompared_thought(chosen));
        }

        let max_visits = total_visits.iter().copied().max().unwrap_or(0);
        let mut best_actions = Vec::new();
        let mut best_mean = f32::NEG_INFINITY;
        const EPSILON: f32 = 1e-5;

        for (i, &act) in actions.iter().enumerate() {
            if total_visits[i] != max_visits {
                continue;
            }
            let mean = if max_visits > 0 {
                total_value[i] / (max_visits as f32)
            } else {
                0.0
            };
            if mean > best_mean + EPSILON {
                best_mean = mean;
                best_actions.clear();
                best_actions.push(act);
            } else if (mean - best_mean).abs() <= EPSILON {
                if mean > best_mean {
                    best_mean = mean;
                }
                best_actions.push(act);
            }
        }

        let chosen = if best_actions.len() == 1 {
            best_actions[0]
        } else {
            best_actions[self.rng.below(best_actions.len())]
        };

        // 探索がルートで見たもの：木構造をまたいだ訪問回数の和と、行動ごとの平均値。
        let thought = Thought {
            candidates: actions
                .iter()
                .enumerate()
                .map(|(i, &action)| ThoughtCandidate {
                    action,
                    visits: Some(total_visits[i]),
                    value: (total_visits[i] > 0).then(|| total_value[i] / total_visits[i] as f32),
                })
                .collect(),
            summary: None,
        };
        (chosen, thought)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::tests::{db, decision};

    fn agent(candidates: usize) -> MctsAgent {
        MctsAgent::new(
            5,
            MctsConfig {
                candidates,
                iterations: 30,
                ..MctsConfig::default()
            },
        )
    }

    /// 最初の候補だけ作れない場合、乱数を1つ進めて候補数を1つ減らした場合と選んだ手もルートの統計も一致する。
    #[test]
    fn a_candidate_that_cannot_be_made_is_skipped() {
        let db = db();
        let (game, me) = decision(&db);
        let actions = game.legal_actions(&db);
        let mut roots = Roots::new(&db, &game, me, &DeckBelief::OpenList);

        let mut skipping = agent(4);
        let mut calls = 0;
        let chosen = skipping.search_on_roots(&db, me, &actions, |seed| {
            calls += 1;
            (calls > 1).then(|| roots.root(seed)).flatten()
        });
        let mut fewer = agent(3);
        fewer.rng.next_u64();
        let expected = fewer.search_on_roots(&db, me, &actions, |seed| roots.root(seed));

        assert_eq!(calls, 4, "no seed is added to fill the count");
        assert_eq!(chosen, expected, "the action and the root statistics");
        assert_eq!(skipping.blind_moves(), 0);
        assert_eq!(skipping.rng.next_u64(), fewer.rng.next_u64());
    }
}
