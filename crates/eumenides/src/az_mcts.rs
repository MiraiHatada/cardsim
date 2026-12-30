//! 方策価値ネットワークを使って候補の盤面ごとにPUCT探索を行うMCTS。
//!
//! 訪問の無い子の辺は `Q = parent.value` を使う。親の状態をネットワークが評価した値で、親の手番の側から見たもの（親の節点を展開したときに評価する）。
//! 逆伝播では葉の値をルートの手番の側の値 `v_me` に直し、`mover == me` の節点では `+v_me`、`mover != me` の節点では `-v_me` を足す。
//! これで、同じプレイヤーが続けて行動する場合（`Main -> Choosing -> Main`）も、手番が交互に来るとは仮定せずに扱える。

use std::sync::Arc;

use cardsim_core::{ACTION_SPACE, Action, CardDb, Game, Outcome, Phase, Rng, Seat};

use crate::root::{DeckBelief, Roots};
use crate::{Agent, AzNet, mulligan_mask};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TempSchedule {
    /// プレイヤーごとの最初の `warmup_decisions` 回の行動選択で使う温度。
    pub initial_temp: f32,
    /// argmax（`T = 0`）へ切り替えるまでのプレイヤーごとの行動選択回数。
    /// `Phase::Main` と `Phase::Choosing` で数え、合法手が1つでも数える。マリガンは除く。
    pub warmup_decisions: u32,
}

impl Default for TempSchedule {
    fn default() -> Self {
        Self::eval()
    }
}

impl TempSchedule {
    /// 評価用の温度設定（`T = 0`）。訪問回数が最大の行動を選ぶ。
    pub const fn eval() -> Self {
        Self {
            initial_temp: 0.0,
            warmup_decisions: 0,
        }
    }

    /// 自己対戦用の温度設定。プレイヤーごとに最初の10回は `T = 1.0`、以後は `T = 0`。
    pub const fn selfplay() -> Self {
        Self {
            initial_temp: 1.0,
            warmup_decisions: 10,
        }
    }

    pub fn temp_at(&self, player_decisions: u32) -> f32 {
        if player_decisions < self.warmup_decisions {
            self.initial_temp
        } else {
            0.0
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AzConfig {
    /// ルートにする候補の数（木構造1つに候補1つ）。
    pub candidates: usize,
    pub sims: usize,
    pub c_puct: f32,
    pub dirichlet_noise: bool,
    pub dirichlet_alpha: f32,
    pub dirichlet_eps: f32,
    pub temp_schedule: TempSchedule,
    pub net: Arc<AzNet>,
    /// 相手のデッキをどう知るか。
    pub deck_belief: DeckBelief,
}

impl AzConfig {
    pub fn new(net: Arc<AzNet>) -> Self {
        Self {
            candidates: 4,
            sims: 100,
            c_puct: 1.5,
            dirichlet_noise: false,
            dirichlet_alpha: 0.3,
            dirichlet_eps: 0.25,
            temp_schedule: TempSchedule::eval(),
            net,
            deck_belief: DeckBelief::default(),
        }
    }

    pub fn selfplay(net: Arc<AzNet>, candidates: usize, sims: usize) -> Self {
        Self {
            candidates,
            sims,
            c_puct: 1.5,
            dirichlet_noise: true,
            dirichlet_alpha: 0.3,
            dirichlet_eps: 0.25,
            temp_schedule: TempSchedule::selfplay(),
            net,
            deck_belief: DeckBelief::default(),
        }
    }
}

#[derive(Clone, Debug)]
struct Edge {
    action: Action,
    prior: f32,
    visits: u32,
    /// 親の節点の手番の側から見た、葉の値の累積。
    value_sum: f32,
    child: Option<usize>,
}

#[derive(Clone, Debug)]
struct AzNode {
    actor: Option<Seat>,
    /// この節点の状態を `actor` の側から見たネットワークの値。訪問の無い子の `Q` に使う。
    value: f32,
    edges: Vec<Edge>,
    visits: u32,
}

impl AzNode {
    fn expand(db: &CardDb, state: &Game, net: &AzNet, me: Seat) -> (Self, f32) {
        match state.phase {
            Phase::Over(Outcome::Win(winner)) => {
                let v_me = if winner == me { 1.0 } else { -1.0 };
                (
                    Self {
                        actor: None,
                        value: 0.0,
                        edges: Vec::new(),
                        visits: 0,
                    },
                    v_me,
                )
            }
            Phase::Over(Outcome::Draw) => (
                Self {
                    actor: None,
                    value: 0.0,
                    edges: Vec::new(),
                    visits: 0,
                },
                0.0,
            ),
            // 局面の種類で分岐を分けるので、新しい種類をコンパイルで見つけられるよう網羅のままにする。
            Phase::Mulligan(s) | Phase::Main(s) | Phase::Choosing(s) => {
                let legal = state.legal_actions(db);
                let (v_s, logits) = net.eval(db, state, s);
                let priors = masked_softmax(&logits, &legal);
                let edges = legal
                    .into_iter()
                    .zip(priors)
                    .map(|(action, prior)| Edge {
                        action,
                        prior,
                        visits: 0,
                        value_sum: 0.0,
                        child: None,
                    })
                    .collect();
                let v_me = if s == me { v_s } else { -v_s };
                (
                    Self {
                        actor: Some(s),
                        value: v_s,
                        edges,
                        visits: 0,
                    },
                    v_me,
                )
            }
        }
    }
}

fn masked_softmax(logits: &[f32; ACTION_SPACE], legal: &[Action]) -> Vec<f32> {
    if legal.is_empty() {
        return Vec::new();
    }
    let max_logit = legal
        .iter()
        .map(|a| logits[a.index()])
        .fold(f32::NEG_INFINITY, f32::max);
    let mut probs = Vec::with_capacity(legal.len());
    let mut sum = 0.0f32;
    for a in legal {
        let w = (logits[a.index()] - max_logit).exp();
        probs.push(w);
        sum += w;
    }
    if sum > 0.0 && sum.is_finite() {
        let inv = 1.0 / sum;
        for p in &mut probs {
            *p *= inv;
        }
    } else {
        let unif = 1.0 / (legal.len() as f32);
        probs.fill(unif);
    }
    probs
}

fn uniform_open01(rng: &mut Rng) -> f64 {
    // 開区間 (0, 1) の f64。精度は53ビット。
    ((rng.next_u64() >> 11) as f64 + 0.5) * (1.0 / ((1u64 << 53) as f64))
}

fn sample_standard_normal(rng: &mut Rng) -> f64 {
    let u1 = uniform_open01(rng);
    let u2 = uniform_open01(rng);
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

/// Marsaglia & Tsang (2000) の Gamma(alpha, 1) の標本器。`0 < alpha < 1` は底上げして扱う。
fn sample_gamma(rng: &mut Rng, alpha: f64) -> f64 {
    debug_assert!(alpha > 0.0);
    if alpha < 1.0 {
        let u = uniform_open01(rng);
        return sample_gamma(rng, alpha + 1.0) * u.powf(1.0 / alpha);
    }
    let d = alpha - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let z = sample_standard_normal(rng);
        let v_root = 1.0 + c * z;
        if v_root <= 0.0 {
            continue;
        }
        let v = v_root * v_root * v_root;
        let u = uniform_open01(rng);
        if u < 1.0 - 0.0331 * (z * z) * (z * z) {
            return d * v;
        }
        if u.ln() < 0.5 * z * z + d * (1.0 - v + v.ln()) {
            return d * v;
        }
    }
}

fn sample_dirichlet(rng: &mut Rng, k: usize, alpha: f32) -> Vec<f32> {
    if k == 0 {
        return Vec::new();
    }
    let alpha_f64 = f64::from(alpha.max(1e-4));
    let mut gammas = Vec::with_capacity(k);
    let mut sum = 0.0f64;
    for _ in 0..k {
        let g = sample_gamma(rng, alpha_f64);
        gammas.push(g);
        sum += g;
    }
    if sum > 0.0 && sum.is_finite() {
        let inv = 1.0 / sum;
        gammas.into_iter().map(|g| (g * inv) as f32).collect()
    } else {
        vec![1.0 / (k as f32); k]
    }
}

#[derive(Clone, Debug)]
pub struct AzAgent {
    rng: Rng,
    pub config: AzConfig,
    /// この対局で行動を選んだ回数（`Phase::Main` と `Phase::Choosing`）の、席ごとの合計。
    /// `Phase::Mulligan` は数えない。
    decisions: [u32; 2],
    /// 候補が1つも作れず、一様に選んだ手の数。
    blind_moves: u32,
}

impl AzAgent {
    pub fn new(seed: u64, config: AzConfig) -> Self {
        Self {
            rng: Rng::new(seed),
            config,
            decisions: [0, 0],
            blind_moves: 0,
        }
    }

    pub fn reset_game(&mut self) {
        self.decisions = [0, 0];
        self.blind_moves = 0;
    }

    /// 候補ごとのPUCT探索で行動を選び、方策分布 `pi` とともに返す。
    /// 分布の添え字は `Action::index`。ルートの訪問回数を正規化する。
    /// マリガンや合法手が1つの場合は選んだ行動の確率を1にする。
    /// 候補が1つも作れなければ合法手から一様に選び、分布は `None`。教師データには使えない。
    pub fn search_and_act(
        &mut self,
        db: &CardDb,
        game: &Game,
    ) -> (Action, Option<[f32; ACTION_SPACE]>) {
        let me = game.deciding_seat().expect("act called when game is over");

        let actions = game.legal_actions(db);
        assert!(!actions.is_empty(), "act called with no legal actions");

        let mut pi = [0.0f32; ACTION_SPACE];

        if let Phase::Mulligan(_) = game.phase {
            self.decisions[me.index()] = 0;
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
            pi[chosen.index()] = 1.0;
            return (chosen, Some(pi));
        }

        let decision_idx = self.decisions[me.index()];
        self.decisions[me.index()] += 1;
        let temp = self.config.temp_schedule.temp_at(decision_idx);

        if actions.len() == 1 {
            let only = actions[0];
            pi[only.index()] = 1.0;
            return (only, Some(pi));
        }

        // 観測は1手に1回。ルートとルートの評価はここからだけ作り、真の盤面は探索にもネットにも渡さない。
        let mut roots = Roots::new(db, game, me, &self.config.deck_belief);
        self.search_on_roots(db, me, &actions, temp, |seed| roots.root(seed))
    }

    /// `root` が種から作る候補で探索し、手と分布を返す。作れなかった候補は飛ばす。
    fn search_on_roots(
        &mut self,
        db: &CardDb,
        me: Seat,
        actions: &[Action],
        temp: f32,
        mut root: impl FnMut(u64) -> Option<Game>,
    ) -> (Action, Option<[f32; ACTION_SPACE]>) {
        // ノイズは1手に1回だけ引き、どのルートにも同じものを使う。
        let noise = (self.config.dirichlet_noise && self.config.dirichlet_eps > 0.0)
            .then(|| sample_dirichlet(&mut self.rng, actions.len(), self.config.dirichlet_alpha));

        let mut total_visits = vec![0u32; actions.len()];
        let mut total_value = vec![0.0f32; actions.len()];
        let mut nodes: Vec<AzNode> = Vec::with_capacity(self.config.sims + 1);
        let mut path: Vec<(usize, usize)> = Vec::with_capacity(32);

        let candidates = self.config.candidates.max(1);
        let sims = self.config.sims.max(1);
        let mut made = 0usize;

        for _ in 0..candidates {
            let det_seed = self.rng.next_u64();
            let Some(root) = root(det_seed) else {
                continue;
            };
            made += 1;
            debug_assert_eq!(root.legal_actions(db), actions);
            let (root_v, root_logits) = self.config.net.eval(db, &root, me);
            let mut root_priors = masked_softmax(&root_logits, actions);
            if let Some(noise) = &noise {
                let eps = self.config.dirichlet_eps.clamp(0.0, 1.0);
                for (p, n) in root_priors.iter_mut().zip(noise) {
                    *p = (1.0 - eps) * (*p) + eps * n;
                }
            }

            nodes.clear();
            let root_edges = actions
                .iter()
                .copied()
                .zip(root_priors.iter().copied())
                .map(|(action, prior)| Edge {
                    action,
                    prior,
                    visits: 0,
                    value_sum: 0.0,
                    child: None,
                })
                .collect();
            nodes.push(AzNode {
                actor: Some(me),
                value: root_v,
                edges: root_edges,
                visits: 0,
            });

            for _ in 0..sims {
                let mut node_idx = 0usize;
                let mut state = root.clone();
                path.clear();

                let v_me = loop {
                    if nodes[node_idx].edges.is_empty() {
                        break match state.phase {
                            Phase::Over(Outcome::Win(winner)) => {
                                if winner == me {
                                    1.0
                                } else {
                                    -1.0
                                }
                            }
                            Phase::Over(Outcome::Draw) => 0.0,
                            _ => unreachable!("non-over node with no legal actions"),
                        };
                    }

                    let parent = &nodes[node_idx];
                    let sqrt_parent = (parent.visits.max(1) as f32).sqrt();
                    let mut best_edge_idx = 0usize;
                    let mut best_score = f32::NEG_INFINITY;

                    for (e_idx, edge) in parent.edges.iter().enumerate() {
                        let q = if edge.visits > 0 {
                            edge.value_sum / (edge.visits as f32)
                        } else {
                            parent.value
                        };
                        let u = self.config.c_puct * edge.prior * sqrt_parent
                            / (1.0 + edge.visits as f32);
                        let score = q + u;
                        if score > best_score {
                            best_score = score;
                            best_edge_idx = e_idx;
                        }
                    }

                    let action = nodes[node_idx].edges[best_edge_idx].action;
                    let existing_child = nodes[node_idx].edges[best_edge_idx].child;
                    path.push((node_idx, best_edge_idx));

                    state
                        .step(db, action)
                        .expect("legal action in AzAgent selection must succeed");

                    if let Some(child_idx) = existing_child {
                        node_idx = child_idx;
                    } else {
                        let (child_node, leaf_v_me) =
                            AzNode::expand(db, &state, &self.config.net, me);
                        let child_idx = nodes.len();
                        nodes.push(child_node);
                        nodes[node_idx].edges[best_edge_idx].child = Some(child_idx);
                        break leaf_v_me;
                    }
                };

                for &(parent_idx, edge_idx) in &path {
                    let parent = &mut nodes[parent_idx];
                    parent.visits += 1;
                    let mover = parent.actor.expect("path parent must have actor");
                    let edge = &mut parent.edges[edge_idx];
                    edge.visits += 1;
                    if mover == me {
                        edge.value_sum += v_me;
                    } else {
                        edge.value_sum -= v_me;
                    }
                }
            }

            for (i, edge) in nodes[0].edges.iter().enumerate() {
                total_visits[i] += edge.visits;
                total_value[i] += edge.value_sum;
            }
        }

        if made == 0 {
            self.blind_moves += 1;
            return (actions[self.rng.below(actions.len())], None);
        }

        // `sims` は1以上なので、候補があれば訪問回数の合計は正になる。
        let sum_visits: u32 = total_visits.iter().sum();
        let inv = 1.0 / (sum_visits as f32);
        let mut pi = [0.0f32; ACTION_SPACE];
        for (i, &act) in actions.iter().enumerate() {
            pi[act.index()] = (total_visits[i] as f32) * inv;
        }

        let chosen = if temp <= 1e-3 {
            select_argmax(actions, &total_visits, &total_value, &mut self.rng)
        } else {
            select_proportional(actions, &total_visits, temp, &mut self.rng)
        };

        (chosen, Some(pi))
    }
}

fn select_argmax(
    actions: &[Action],
    total_visits: &[u32],
    total_value: &[f32],
    rng: &mut Rng,
) -> Action {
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

    if best_actions.len() == 1 {
        best_actions[0]
    } else {
        best_actions[rng.below(best_actions.len())]
    }
}

fn select_proportional(
    actions: &[Action],
    total_visits: &[u32],
    temp: f32,
    rng: &mut Rng,
) -> Action {
    let inv_temp = 1.0 / f64::from(temp.max(1e-3));
    let mut weights = Vec::with_capacity(actions.len());
    let mut sum = 0.0f64;
    for &v in total_visits {
        let w = if v == 0 {
            0.0
        } else if (inv_temp - 1.0).abs() < 1e-6 {
            f64::from(v)
        } else {
            f64::from(v).powf(inv_temp)
        };
        weights.push(w);
        sum += w;
    }

    if !(sum > 0.0 && sum.is_finite()) {
        return actions[rng.below(actions.len())];
    }

    let u = uniform_open01(rng) * sum;
    let mut acc = 0.0f64;
    for (act, w) in actions.iter().copied().zip(weights) {
        acc += w;
        if u <= acc {
            return act;
        }
    }
    *actions.last().expect("actions is non-empty")
}

impl Agent for AzAgent {
    fn name(&self) -> &'static str {
        "az"
    }

    fn act(&mut self, db: &CardDb, game: &Game) -> Action {
        self.search_and_act(db, game).0
    }

    fn blind_moves(&self) -> u32 {
        self.blind_moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::tests::{db, decision};

    fn agent(net: &Arc<AzNet>, candidates: usize) -> AzAgent {
        let mut config = AzConfig::new(Arc::clone(net));
        config.candidates = candidates;
        config.sims = 30;
        AzAgent::new(5, config)
    }

    /// 最初の候補だけ作れない場合、乱数を1つ進めて候補数を1つ減らした場合と手も方策分布も一致する。
    #[test]
    fn a_candidate_that_cannot_be_made_is_skipped() {
        let db = db();
        let (game, me) = decision(&db);
        let actions = game.legal_actions(&db);
        let mut roots = Roots::new(&db, &game, me, &DeckBelief::OpenList);
        let net = Arc::new(AzNet::random(&db, 9));

        let mut skipping = agent(&net, 4);
        let mut calls = 0;
        let chosen = skipping.search_on_roots(&db, me, &actions, 0.0, |seed| {
            calls += 1;
            (calls > 1).then(|| roots.root(seed)).flatten()
        });
        let mut fewer = agent(&net, 3);
        fewer.rng.next_u64();
        let expected = fewer.search_on_roots(&db, me, &actions, 0.0, |seed| roots.root(seed));

        assert_eq!(calls, 4, "no seed is added to fill the count");
        assert_eq!(chosen, expected, "the action and the distribution");
        assert_eq!(skipping.blind_moves(), 0);
        assert_eq!(skipping.rng.next_u64(), fewer.rng.next_u64());
    }
}
