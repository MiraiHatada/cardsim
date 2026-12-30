//! 対局の `Agent` と、探索・評価・自己対局の部品。

pub mod az_mcts;
pub mod az_net;
pub mod mcts;
pub mod plan;
pub mod root;
pub mod selfplay;
pub mod value_net;

use cardsim_core::{
    Action, CardDb, CardId, Evolution, Game, Keywords, Outcome, Phase, Rng, Seat, Unit,
};

use crate::root::Roots;
pub use az_mcts::{AzAgent, AzConfig, TempSchedule};
pub use az_net::{AZ_NET_FORMAT_VERSION, AZ_NET_MAGIC, AzNet, PolicyValueNet};
pub use mcts::{Leaf, MctsAgent, MctsConfig, Rollout};
pub use plan::{
    LeafKind, LeafKinds, MergeProbe, PlanConfig, PlanKey, PlanLeaf, PlanReport, board_key,
    enumerate_plans, replay,
};
pub use root::DeckBelief;
pub use selfplay::{
    AzMatchup, AzSearch, DeckPair, SelfPlayAzData, SelfPlayData, SelfPlayOptions, SelfPlayPhases,
    SelfPlayPolicy, SelfPlayRun, eval_az_matchup, selfplay_az, selfplay_values,
    selfplay_values_with_options,
};
pub use value_net::{NetLeaf, VALUE_NET_FORMAT_VERSION, VALUE_NET_MAGIC, ValueNet};

pub trait Agent {
    fn name(&self) -> &str;
    /// `game.legal_actions(db)` から行動を選ぶ。対局中の盤面を渡すことが前提。
    fn act(&mut self, db: &CardDb, game: &Game) -> Action;
    /// 直前の行動選択で記録した候補・探索回数・評価値。
    /// 探索結果を提供しない `Agent` は既定の `None` を返す。
    fn last_thought(&self) -> Option<Thought> {
        None
    }
    /// 候補が1つも作れず、合法手から一様に選んだ手の数。合法手が1つしかない場合とマリガンは数えない。
    fn blind_moves(&self) -> u32 {
        0
    }
}

/// 行動選択時の候補・探索回数・評価値と補足情報。
///
/// 記録には書かない。対局中の画面の候補にだけ使う。
/// 数値の中身は `Agent` 次第。MCTSはルートの訪問回数と平均値、貪欲法は候補の盤面の平均の点を持つ。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thought {
    pub candidates: Vec<ThoughtCandidate>,
    /// 人向けの短い説明。`Agent` は `None` のまま返す。
    pub summary: Option<String>,
}

/// 候補の行動と探索回数・評価値。
#[derive(Clone, Debug, PartialEq)]
pub struct ThoughtCandidate {
    pub action: Action,
    /// 探索の訪問回数（MCTS）。
    pub visits: Option<u32>,
    /// 候補の値。`Agent` 自身の側から見た値で、MCTSは平均、貪欲法は候補の盤面の平均の点。
    pub value: Option<f32>,
}

/// `Agent` が取るしかなかった行動（強制される手・マリガン）だけを持つ思考。
pub(crate) fn uncompared_thought(action: Action) -> Thought {
    Thought {
        candidates: vec![ThoughtCandidate {
            action,
            visits: None,
            value: None,
        }],
        summary: None,
    }
}

#[derive(Clone, Debug)]
pub struct RandomAgent {
    rng: Rng,
}

impl RandomAgent {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
        }
    }
}

impl Agent for RandomAgent {
    fn name(&self) -> &'static str {
        "random"
    }

    fn act(&mut self, db: &CardDb, game: &Game) -> Action {
        let actions = game.legal_actions(db);
        assert!(!actions.is_empty(), "act called with no legal actions");
        let idx = self.rng.below(actions.len());
        actions[idx]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weights {
    pub life: f32,
    pub lethal_threat: f32,
    pub atk: f32,
    pub unit_life: f32,
    pub unit_base: f32,
    pub ward: f32,
    pub bane: f32,
    pub drain: f32,
    pub barrier: f32,
    pub stealth: f32,
    pub super_evolved: f32,
    pub amulet: f32,
    pub hand: f32,
    pub ep: f32,
    pub max_pp: f32,
    pub empty_deck: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            life: 1.0,
            lethal_threat: 6.0,
            atk: 1.0,
            unit_life: 1.0,
            unit_base: 1.0,
            ward: 1.5,
            bane: 2.0,
            drain: 1.0,
            barrier: 1.5,
            stealth: 1.0,
            super_evolved: 1.0,
            amulet: 2.0,
            hand: 0.7,
            ep: 0.8,
            max_pp: 1.5,
            empty_deck: 50.0,
        }
    }
}

/// このターンを越えてユニットが保つ攻撃力。
/// 先のターンに残る強さを評価するため、どちらの席の箱も数えない。
fn lasting_atk(u: &Unit) -> i32 {
    u.atk_parts.permanent().max(0)
}

fn unit_value(u: &Unit, w: &Weights) -> f32 {
    let mut val =
        w.atk * (lasting_atk(u) as f32) + w.unit_life * (u.life.max(0) as f32) + w.unit_base;
    // 攻撃力と同じく、キーワードも永続の分だけを評価する。
    let keywords = u.keyword_parts.permanent();
    if keywords.contains(Keywords::WARD) {
        val += w.ward;
    }
    if keywords.contains(Keywords::BANE) {
        val += w.bane;
    }
    if keywords.contains(Keywords::DRAIN) {
        val += w.drain;
    }
    if keywords.contains(Keywords::BARRIER) {
        val += w.barrier;
    }
    if keywords.contains(Keywords::AMBUSH) {
        val += w.stealth;
    }
    if u.evolution == Evolution::SuperEvolved {
        val += w.super_evolved;
    }
    val
}

pub fn evaluate(game: &Game, _db: &CardDb, me: Seat, w: &Weights) -> f32 {
    let op = me.other();
    let p_me = game.player(me);
    let p_op = game.player(op);

    let life_score = w.life * (p_me.life.min(20) - p_op.life.min(20)) as f32;

    let op_total_atk: i32 = p_op
        .board
        .iter()
        .filter(|u| !u.is_dead() && u.is_follower())
        .map(lasting_atk)
        .sum();
    let lethal_threat = if op_total_atk >= p_me.life { -1.0 } else { 0.0 };
    let lethal_threat_score = w.lethal_threat * lethal_threat;

    let my_followers_value: f32 = p_me
        .board
        .iter()
        .filter(|u| !u.is_dead() && u.is_follower())
        .map(|u| unit_value(u, w))
        .sum();
    let op_followers_value: f32 = p_op
        .board
        .iter()
        .filter(|u| !u.is_dead() && u.is_follower())
        .map(|u| unit_value(u, w))
        .sum();
    let followers_score = my_followers_value - op_followers_value;

    let my_amulets = p_me
        .board
        .iter()
        .filter(|u| !u.is_dead() && !u.is_follower())
        .count() as f32;
    let op_amulets = p_op
        .board
        .iter()
        .filter(|u| !u.is_dead() && !u.is_follower())
        .count() as f32;
    let amulet_score = w.amulet * (my_amulets - op_amulets);

    let my_hand = p_me.hand.len().min(9) as f32;
    let op_hand = p_op.hand.len().min(9) as f32;
    let hand_score = w.hand * (my_hand - op_hand);

    let my_ep = f32::from(p_me.ep) + f32::from(p_me.sep);
    let op_ep = f32::from(p_op.ep) + f32::from(p_op.sep);
    let ep_score = w.ep * my_ep - w.ep * op_ep;

    let max_pp_score = w.max_pp * (f32::from(p_me.max_pp) - f32::from(p_op.max_pp));

    let empty_deck = if p_me.deck.is_empty() { -1.0 } else { 0.0 };
    let empty_deck_score = w.empty_deck * empty_deck;

    life_score
        + lethal_threat_score
        + followers_score
        + amulet_score
        + hand_score
        + ep_score
        + max_pp_score
        + empty_deck_score
}

pub fn mulligan_mask(db: &CardDb, game: &Game, seat: Seat) -> u8 {
    let mut swap: u8 = 0;
    for (i, hc) in game.player(seat).hand.iter().enumerate() {
        if db.get(hc.card()).cost >= 4 {
            swap |= 1 << i;
        }
    }
    swap
}

fn lookahead(db: &CardDb, game_after: &Game, me: Seat, weights: &Weights) -> f32 {
    match game_after.phase {
        Phase::Over(Outcome::Win(winner)) => {
            if winner == me {
                1e9
            } else {
                -1e9
            }
        }
        Phase::Over(Outcome::Draw) => 0.0,
        Phase::Choosing(s) if s == me => game_after
            .legal_actions(db)
            .into_iter()
            .map(|a| {
                let mut next = game_after.clone();
                next.step(db, a).expect("legal action must succeed");
                lookahead(db, &next, me, weights)
            })
            .fold(f32::NEG_INFINITY, f32::max),
        _ => evaluate(game_after, db, me, weights),
    }
}

/// 決定点の手番のプレイヤー。
fn actor_of(game: &Game) -> Seat {
    game.deciding_seat().expect("act called when game is over")
}

/// 探索しない手：合法手が1つ、またはマリガン。自分の手札しか読まない。
fn forced_action(db: &CardDb, game: &Game, me: Seat, actions: &[Action]) -> Option<Action> {
    if actions.len() == 1 {
        return Some(actions[0]);
    }
    if let Phase::Mulligan(_) = game.phase {
        let swap = mulligan_mask(db, game, me);
        let desired = Action::Mulligan { swap };
        return Some(if actions.contains(&desired) {
            desired
        } else {
            actions
                .iter()
                .copied()
                .find(|a| matches!(a, Action::Mulligan { .. }))
                .expect("legal actions in Mulligan phase must contain a Mulligan")
        });
    }
    None
}

/// `actions` のそれぞれの手を1手進めた点。並びは `actions` と同じ。
fn score_actions(
    db: &CardDb,
    game: &Game,
    me: Seat,
    weights: &Weights,
    actions: &[Action],
) -> Vec<f32> {
    actions
        .iter()
        .map(|&action| match action {
            Action::EndTurn => evaluate(game, db, me, weights),
            Action::ArmExtraPp => {
                let mut armed = game.clone();
                armed.step(db, action).expect("legal action must succeed");
                let base = evaluate(&armed, db, me, weights);
                armed
                    .legal_actions(db)
                    .into_iter()
                    .filter(|&a| a != Action::EndTurn)
                    .map(|a| {
                        let mut next = armed.clone();
                        next.step(db, a).expect("legal action must succeed");
                        lookahead(db, &next, me, weights)
                    })
                    .fold(base, f32::max)
            }
            _ => {
                let mut next = game.clone();
                next.step(db, action).expect("legal action must succeed");
                lookahead(db, &next, me, weights)
            }
        })
        .collect()
}

/// 点が最大の手。同じ点の手が複数あれば `rng` で選ぶ。
fn choose_scored(actions: &[Action], scores: &[f32], rng: &mut Rng) -> Action {
    const EPSILON: f32 = 1e-5;
    let mut best_actions = Vec::new();
    let mut best_score = f32::NEG_INFINITY;
    for (&action, &score) in actions.iter().zip(scores) {
        if score > best_score + EPSILON {
            best_score = score;
            best_actions.clear();
            best_actions.push(action);
        } else if (score - best_score).abs() <= EPSILON {
            if score > best_score {
                best_score = score;
            }
            best_actions.push(action);
        }
    }
    if best_actions.len() == 1 {
        best_actions[0]
    } else {
        let idx = rng.below(best_actions.len());
        best_actions[idx]
    }
}

/// 渡された盤面のすべての合法手の点で手を選ぶ。MCTSのロールアウトと葉が使う（渡される盤面は候補）。
pub(crate) fn greedy_act(db: &CardDb, game: &Game, weights: &Weights, rng: &mut Rng) -> Action {
    let me = actor_of(game);
    let actions = game.legal_actions(db);
    assert!(!actions.is_empty(), "act called with no legal actions");
    if let Some(forced) = forced_action(db, game, me, &actions) {
        return forced;
    }
    let scores = score_actions(db, game, me, weights, &actions);
    choose_scored(&actions, &scores, rng)
}

/// 貪欲法の設定。
#[derive(Clone, Debug, PartialEq)]
pub struct GreedyConfig {
    /// ルートにする候補の数。
    pub candidates: usize,
    pub weights: Weights,
    /// 相手のデッキをどう知るか。
    pub deck_belief: DeckBelief,
}

impl Default for GreedyConfig {
    fn default() -> Self {
        Self {
            candidates: 4,
            weights: Weights::default(),
            deck_belief: DeckBelief::default(),
        }
    }
}

/// 候補の盤面ごとにすべての合法手の点を付け、手ごとの平均で選ぶ貪欲法。
/// 作れなかった候補は飛ばし、1つも作れなければ合法手から一様に選ぶ。
#[derive(Clone, Debug)]
pub struct GreedyAgent {
    rng: Rng,
    pub config: GreedyConfig,
    last_thought: Option<Thought>,
    blind_moves: u32,
}

impl GreedyAgent {
    pub fn new(seed: u64) -> Self {
        Self::with_config(seed, GreedyConfig::default())
    }

    pub fn with_config(seed: u64, config: GreedyConfig) -> Self {
        Self {
            rng: Rng::new(seed),
            config,
            last_thought: None,
            blind_moves: 0,
        }
    }

    /// `root` が種から作った候補ごとに各手を評価し、平均点で手を選ぶ。
    fn act_on_roots(
        &mut self,
        db: &CardDb,
        me: Seat,
        actions: &[Action],
        mut root: impl FnMut(u64) -> Option<Game>,
    ) -> Action {
        let mut total = vec![0.0f32; actions.len()];
        let mut made = 0usize;
        for _ in 0..self.config.candidates.max(1) {
            let seed = self.rng.next_u64();
            let Some(root) = root(seed) else {
                continue;
            };
            made += 1;
            debug_assert_eq!(root.legal_actions(db), actions);
            for (sum, score) in
                total
                    .iter_mut()
                    .zip(score_actions(db, &root, me, &self.config.weights, actions))
            {
                *sum += score;
            }
        }
        if made == 0 {
            let chosen = actions[self.rng.below(actions.len())];
            self.blind_moves += 1;
            self.last_thought = Some(uncompared_thought(chosen));
            return chosen;
        }

        let mean: Vec<f32> = total.iter().map(|sum| sum / made as f32).collect();
        let chosen = choose_scored(actions, &mean, &mut self.rng);
        self.last_thought = Some(Thought {
            candidates: actions
                .iter()
                .zip(&mean)
                .map(|(&action, &value)| ThoughtCandidate {
                    action,
                    visits: None,
                    value: Some(value),
                })
                .collect(),
            summary: None,
        });
        chosen
    }
}

impl Agent for GreedyAgent {
    fn name(&self) -> &'static str {
        "greedy"
    }

    fn act(&mut self, db: &CardDb, game: &Game) -> Action {
        let me = actor_of(game);
        let actions = game.legal_actions(db);
        assert!(!actions.is_empty(), "act called with no legal actions");
        if let Some(forced) = forced_action(db, game, me, &actions) {
            self.last_thought = Some(uncompared_thought(forced));
            return forced;
        }

        // 観測は1手に1回。ルートはここからだけ作り、真の盤面は点を付ける側に渡さない。
        let mut roots = Roots::new(db, game, me, &self.config.deck_belief);
        self.act_on_roots(db, me, &actions, |seed| roots.root(seed))
    }

    fn last_thought(&self) -> Option<Thought> {
        self.last_thought.clone()
    }

    fn blind_moves(&self) -> u32 {
        self.blind_moves
    }
}

pub fn play_game(
    db: &CardDb,
    decks: [Vec<CardId>; 2],
    seed: u64,
    agents: &mut [&mut dyn Agent; 2],
    max_steps: usize,
) -> Option<(Outcome, usize, u32)> {
    let mut game = Game::new(db, decks, seed).expect("valid decks");
    for step in 0..max_steps {
        if let Phase::Over(outcome) = game.phase {
            return Some((outcome, step, game.turn));
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("legal action must succeed");
    }
    if let Phase::Over(outcome) = game.phase {
        Some((outcome, max_steps, game.turn))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use cardsim_belief::{Generator, KnownList, PlayerKnowledge, open_decklist};

    use super::*;
    use crate::root::tests::{db, decision};

    fn agent(candidates: usize) -> GreedyAgent {
        GreedyAgent::with_config(
            5,
            GreedyConfig {
                candidates,
                ..GreedyConfig::default()
            },
        )
    }

    /// 最初の候補だけ作れない場合、乱数を1つ進めて候補数を1つ減らした場合と選んだ手も各手の平均点も一致する。
    #[test]
    fn a_candidate_that_cannot_be_made_is_skipped() {
        let db = db();
        let (game, me) = decision(&db);
        let actions = game.legal_actions(&db);
        let mut roots = Roots::new(&db, &game, me, &DeckBelief::OpenList);

        let mut skipping = agent(4);
        let mut calls = 0;
        let chosen = skipping.act_on_roots(&db, me, &actions, |seed| {
            calls += 1;
            (calls > 1).then(|| roots.root(seed)).flatten()
        });
        let mut fewer = agent(3);
        fewer.rng.next_u64();
        let expected = fewer.act_on_roots(&db, me, &actions, |seed| roots.root(seed));

        assert_eq!(calls, 4, "no seed is added to fill the count");
        assert_eq!(chosen, expected);
        assert_eq!(skipping.last_thought(), fewer.last_thought());
        assert_eq!(skipping.blind_moves(), 0);
        assert_eq!(skipping.rng.next_u64(), fewer.rng.next_u64());
    }

    #[test]
    fn candidates_made_before_the_attempts_run_out_are_averaged() {
        let db = db();
        let (game, me) = decision(&db);
        let actions = game.legal_actions(&db);

        // この盤面の候補は1回で作れるので、残り2回では2つ作れる。
        let mut roots = Roots::new(&db, &game, me, &DeckBelief::OpenList);
        roots.attempts = 2;
        let mut limited = agent(4);
        let mut made = 0;
        limited.act_on_roots(&db, me, &actions, |seed| {
            let root = roots.root(seed);
            made += usize::from(root.is_some());
            root
        });
        let mut roots = Roots::new(&db, &game, me, &DeckBelief::OpenList);
        let mut two = agent(2);
        two.act_on_roots(&db, me, &actions, |seed| roots.root(seed));

        assert_eq!(made, 2);
        assert_eq!(
            limited.last_thought(),
            two.last_thought(),
            "the mean values"
        );
        assert_eq!(limited.blind_moves(), 0);
    }

    #[test]
    fn a_shared_attempt_limit_that_does_not_run_out_does_not_change_the_move() {
        let db = db();
        let (game, me) = decision(&db);
        let actions = game.legal_actions(&db);

        // 候補ごとに上限の全部を使える作り方と比べる。
        let knowledge = PlayerKnowledge::observe(&game, me).expect("knowledge");
        let prior = KnownList::new(open_decklist(&game, me).expect("sealed"));
        let generator = Generator::new(&db, &knowledge);
        let mut separate = agent(4);
        let expected = separate.act_on_roots(&db, me, &actions, |seed| {
            let candidate = generator.generate(&prior, seed);
            candidate.ok().map(|c| c.game)
        });

        let mut roots = Roots::new(&db, &game, me, &DeckBelief::OpenList);
        let mut shared = agent(4);
        let chosen = shared.act_on_roots(&db, me, &actions, |seed| roots.root(seed));

        assert_eq!(chosen, expected);
        assert_eq!(shared.last_thought(), separate.last_thought());
    }
}
