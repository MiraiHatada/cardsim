//! 素材を選ばない【融合】で、`GreedyAgent` が時間を使う場所。
//!
//! `GreedyAgent` の `lookahead`（`crates/eumenides/src/lib.rs`）は、自分の `Phase::Choosing` の選択をすべて展開する。
//! 【融合】の素材は `Action::Choose(Pick::Hand(i))` で1枚ずつ選び、`Choose(Pick::Done)` で終える。
//! 同じ集合を選ぶ順番はゲームの結果に関わらないので、木構造は候補のすべての部分集合のすべての順列を持つ。
//!
//! この例は `greedy_act` と `lookahead` の写しを持ち、`Game::clone`・`Game::legal_actions`・`lookahead` 自身を数える。
//! 測っている間、`GreedyAgent` 本体は触らない。
//! 写しは `GreedyAgent` と1手ずつ突き合わせる（同じ seed、両方の席）ので、数は本物の `GreedyAgent` のもの。
//!
//! core の合法手は【融合】の素材の選び方を正規化しているので、`exact` も `canonical` と同じ木構造を作る。
//! `--variants` は3つの規則を同じ決定で測り比べる。
//!
//! リポジトリのルートで動かす。
//!
//! ```text
//! cargo run -p cardsim-probe --release --example fusion_probe
//! cargo run -p cardsim-probe --release --example fusion_probe -- --seed 710 --top 40
//! cargo run -p cardsim-probe --release --example fusion_probe -- --seed 710 --variants
//! cargo run -p cardsim-probe --release --example fusion_probe -- --seed 710 --mcts
//! cargo run -p cardsim-probe --release --example fusion_probe -- --sweep 1500
//! cargo run -p cardsim-probe --release --example fusion_probe -- --check-seeds 100
//! ```
//!
//! `--variants` は同じ最も重い決定を3つの規則で測る。
//! そのまま（`exact`）、素材の選択を手札の添え字が増える向きだけに限る（`canonical`。集合ごとに1本のパス）、素材をまったく探索しない（`nosearch`）。
//! `--mcts` は同じ決定をMCTSで、ランダムなロールアウトと貪欲なロールアウトの両方で測る。
//! `--check-seeds N` は写しを `GreedyAgent` と seed 0..N で突き合わせる。
//! 秒数は目安でしかない（ほかの作業が同時に走る）。
//! 根拠は数。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::HashSet;
use std::time::Instant;

use clap::Parser;

use cardsim_belief::{ATTEMPT_LIMIT, Generator, KnownList, PlayerKnowledge, open_decklist};
use cardsim_core::{
    Action, CardDb, CardId, ChoiceFilter, Class, Game, Outcome, Phase, Pick, Rng, Seat, Trigger,
};
use cardsim_eumenides::{
    Agent, GreedyAgent, GreedyConfig, MctsAgent, MctsConfig, RandomAgent, Rollout, Weights,
    evaluate, mulligan_mask,
};
use cardsim_probe::fuzz::{Policy, Setup};

/// 写しの木構造が【融合】の素材の選択をどう扱うか。`exact` は `GreedyAgent` そのまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    /// `GreedyAgent` そのままの写し（基準）。
    Exact,
    /// 直前の選択より後ろの手札だけを選ぶ。素材の集合ごとに1本のパスで届く。
    Canonical,
    /// 素材を探索しない。手札の最も小さい添え字を選び、`lookahead` も分岐せずに同じ規則で進む。
    NoSearch,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Variant::Exact => "exact",
            Variant::Canonical => "canonical",
            Variant::NoSearch => "nosearch",
        }
    }
}

/// 写しが決定1回で行ったこと。
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    clones: u64,
    legal_actions: u64,
    lookahead: u64,
    /// 葉の評価（決着した盤面か対局の終わりで `evaluate` を呼んだ回数）。
    leaves: u64,
    /// この決定で既に評価した盤面の葉（`state_hash` が同じ）。
    repeated: u64,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        self.clones += other.clones;
        self.legal_actions += other.legal_actions;
        self.lookahead += other.lookahead;
        self.leaves += other.leaves;
        self.repeated += other.repeated;
    }

    /// 計測開始時のカウンタを引き、その間のクローン・合法手列挙・探索・評価の回数を返す。
    fn since(&self, before: &Counts) -> Counts {
        Counts {
            clones: self.clones - before.clones,
            legal_actions: self.legal_actions - before.legal_actions,
            lookahead: self.lookahead - before.lookahead,
            leaves: self.leaves - before.leaves,
            repeated: self.repeated - before.repeated,
        }
    }
}

/// 数を取る `GreedyAgent` の写し。
struct CountingGreedy {
    rng: Rng,
    weights: Weights,
    variant: Variant,
    /// ルートにする候補の数。`GreedyAgent` の既定と同じ。
    candidates: usize,
    /// 葉を盤面のハッシュで引き、2度評価した盤面を数える。
    /// 時間を測る掃引では切る（ハッシュの費用が数える対象と同じくらい）。
    hashes: bool,
    counts: Counts,
    /// `counts` のうち `Fuse` の候補の下で使った分。
    fuse: Counts,
    seen: HashSet<u64>,
    /// 候補を1つも作れず、合法手から選んだ決定の数。
    blind: u64,
}

impl CountingGreedy {
    fn new(seed: u64, variant: Variant, hashes: bool) -> Self {
        Self {
            rng: Rng::new(seed),
            weights: Weights::default(),
            variant,
            candidates: GreedyConfig::default().candidates,
            hashes,
            counts: Counts::default(),
            fuse: Counts::default(),
            seen: HashSet::new(),
            blind: 0,
        }
    }

    /// 数を取る `Game::clone` の写し。
    fn clone_game(&mut self, game: &Game) -> Game {
        self.counts.clones += 1;
        game.clone()
    }

    fn legal_actions(&mut self, db: &CardDb, game: &Game) -> Vec<Action> {
        self.counts.legal_actions += 1;
        game.legal_actions(db)
    }

    fn step(&mut self, db: &CardDb, game: &mut Game, action: Action) {
        game.step(db, action).expect("legal action must succeed");
    }

    fn value(&mut self, game: &Game, db: &CardDb, me: Seat) -> f32 {
        self.counts.leaves += 1;
        if self.hashes {
            // 計画のマージ（`PlanKey::StateHash`）と同じハッシュで数える。
            let h = game.state_hash_with_internals();
            if !self.seen.insert(h) {
                self.counts.repeated += 1;
            }
        }
        evaluate(game, db, me, &self.weights)
    }

    /// 呼び出し回数を計測する `lookahead` のコピー。
    /// `min_index` は直前に選んだ素材の手札内の添え字。
    /// 素材を選んだ直後の再帰呼び出しで渡す。
    /// `Canonical` では、この添え字より大きい素材候補だけに絞る。
    /// ほかの選択には適用しない。
    fn lookahead(&mut self, db: &CardDb, game: &Game, me: Seat, min_index: Option<usize>) -> f32 {
        self.counts.lookahead += 1;
        match game.phase {
            Phase::Over(Outcome::Win(winner)) => {
                if winner == me {
                    1e9
                } else {
                    -1e9
                }
            }
            Phase::Over(Outcome::Draw) => 0.0,
            Phase::Choosing(seat) if seat == me => {
                let materials = open_material_slot(game);
                let actions = self.legal_actions(db, game);
                let actions: Vec<Action> = match (self.variant, min_index) {
                    (Variant::Canonical, Some(last)) if materials => actions
                        .into_iter()
                        .filter(|a| match a {
                            Action::Choose(Pick::Hand(i)) => *i > last,
                            _ => true,
                        })
                        .collect(),
                    _ => actions,
                };
                if self.variant == Variant::NoSearch && materials {
                    // 素材候補で分岐しない。未選択なら最小の添え字を選び、選択済みなら終了する。
                    let next_action = material_rule(game, &actions);
                    let mut next = self.clone_game(game);
                    self.step(db, &mut next, next_action);
                    return self.lookahead(db, &next, me, None);
                }
                actions
                    .into_iter()
                    .map(|a| {
                        let mut next = self.clone_game(game);
                        self.step(db, &mut next, a);
                        let next_min = match (materials, a) {
                            (true, Action::Choose(Pick::Hand(i))) => Some(i),
                            _ => None,
                        };
                        self.lookahead(db, &next, me, next_min)
                    })
                    .fold(f32::NEG_INFINITY, f32::max)
            }
            _ => self.value(game, db, me),
        }
    }

    /// 行動を選び、この呼び出し全体の計測値と `Fuse` 候補の評価中の計測値を返す。
    fn act(&mut self, db: &CardDb, game: &Game) -> (Action, Counts, Counts) {
        self.counts = Counts::default();
        self.fuse = Counts::default();
        self.seen.clear();
        let action = self.act_agent(db, game);
        (action, self.counts, self.fuse)
    }

    /// `GreedyAgent` の写し：観測は1回、候補の盤面ごとにすべての合法手の点を付け、手ごとの平均で選ぶ。
    fn act_agent(&mut self, db: &CardDb, game: &Game) -> Action {
        let me = game.deciding_seat().expect("act called when game is over");

        let actions = self.legal_actions(db, game);
        assert!(!actions.is_empty(), "act called with no legal actions");
        if actions.len() == 1 {
            return actions[0];
        }

        if let Phase::Mulligan(_) = game.phase {
            let swap = mulligan_mask(db, game, me);
            let desired = Action::Mulligan { swap };
            return if actions.contains(&desired) {
                desired
            } else {
                actions
                    .into_iter()
                    .find(|a| matches!(a, Action::Mulligan { .. }))
                    .expect("legal actions in Mulligan phase must contain a Mulligan")
            };
        }

        // `NoSearch` は素材候補を比較しない。未選択なら1枚選び、選択済みなら終了する。
        if self.variant == Variant::NoSearch && open_material_slot(game) {
            return material_rule(game, &actions);
        }

        // 観測と候補の生成は、点を付ける仕事として数えない（`GreedyAgent` と同じ入口）。
        let knowledge =
            PlayerKnowledge::observe(game, me).expect("the agent can observe its decision");
        let prior = KnownList::new(open_decklist(game, me).expect("a sealed game"));
        let generator = Generator::new(db, &knowledge);
        let mut attempts = ATTEMPT_LIMIT;
        let mut total = vec![0.0f32; actions.len()];
        let mut made = 0usize;
        for _ in 0..self.candidates {
            let seed = self.rng.next_u64();
            let Ok(candidate) = generator.generate_within(&prior, seed, &mut attempts) else {
                continue;
            };
            made += 1;
            for (sum, score) in
                total
                    .iter_mut()
                    .zip(self.score_board(db, &candidate.game, me, &actions))
            {
                *sum += score;
            }
        }
        if made == 0 {
            self.blind += 1;
            return actions[self.rng.below(actions.len())];
        }

        let mean: Vec<f32> = total.iter().map(|sum| sum / made as f32).collect();
        const EPSILON: f32 = 1e-5;
        let mut best_actions = Vec::new();
        let mut best_score = f32::NEG_INFINITY;
        for (&action, &score) in actions.iter().zip(&mean) {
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
            let idx = self.rng.below(best_actions.len());
            best_actions[idx]
        }
    }

    /// 盤面のそれぞれの合法手の点。数を取るのはこの中の仕事。
    fn score_board(&mut self, db: &CardDb, game: &Game, me: Seat, actions: &[Action]) -> Vec<f32> {
        let mut scores = Vec::with_capacity(actions.len());
        for &action in actions {
            let score = match action {
                Action::EndTurn => self.value(game, db, me),
                Action::ArmExtraPp => {
                    let mut armed = self.clone_game(game);
                    self.step(db, &mut armed, action);
                    let base = self.value(&armed, db, me);
                    let legal = self.legal_actions(db, &armed);
                    legal
                        .into_iter()
                        .filter(|&a| a != Action::EndTurn)
                        .map(|a| self.score_after(db, &armed, me, a))
                        .fold(base, f32::max)
                }
                _ => self.score_after(db, game, me, action),
            };
            scores.push(score);
        }
        scores
    }

    /// `game` から `Action::ArmExtraPp` 以外の `action` を進め、その結果を `lookahead` の写しで点数にする。
    /// 費用は `Fuse` の候補に付ける。
    fn score_after(&mut self, db: &CardDb, game: &Game, me: Seat, action: Action) -> f32 {
        let before = self.counts;
        let mut next = self.clone_game(game);
        self.step(db, &mut next, action);
        let score = self.lookahead(db, &next, me, None);
        if matches!(action, Action::Fuse { .. }) {
            let delta = self.counts.since(&before);
            self.fuse.add(&delta);
        }
        score
    }
}

/// 開いている選択の枠が【融合】の素材か。
fn open_material_slot(game: &Game) -> bool {
    let Some(pending) = &game.pending else {
        return false;
    };
    pending
        .slots
        .iter()
        .find(|s| !s.is_full())
        .is_some_and(|s| matches!(s.filter, ChoiceFilter::FusionMaterial(_)))
}

/// 素材が選択済みなら終了し、未選択なら手札の添え字が最小の素材候補を選ぶ。
fn material_rule(game: &Game, actions: &[Action]) -> Action {
    let picked = game.pending.as_ref().map_or(0, |p| {
        p.slots
            .iter()
            .find(|s| !s.is_full())
            .map_or(0, |s| s.picked.len())
    });
    if picked > 0 && actions.contains(&Action::Choose(Pick::Done)) {
        return Action::Choose(Pick::Done);
    }
    actions
        .iter()
        .copied()
        .find(|a| matches!(a, Action::Choose(Pick::Hand(_))))
        .expect("a material slot has material candidates")
}

/// 対局中の行動選択の記録。盤面の概要・計測値・選んだ行動を保持する。
struct Step {
    index: usize,
    seat: Seat,
    phase: Phase,
    hand: usize,
    /// 【融合】の素材の候補（開いている枠が素材の枠のとき）。
    materials: usize,
    /// 出ている【融合】の行動（このターンまだ融合できる、手札の【融合】を持つカード）。
    fuses: usize,
    /// 出ている `Fuse` ごとの素材の候補の数（この道具が複製の上で数える）。
    materials_per_fusion: Vec<usize>,
    counts: Counts,
    /// `counts` のうち `Fuse` の候補の下で使った分。
    fuse_counts: Counts,
    ms: f64,
    action: Action,
}

struct GameReport {
    seed: u64,
    classes: [Class; 2],
    policies: [Policy; 2],
    decks: [Vec<CardId>; 2],
    steps: Vec<Step>,
    total: Counts,
    /// `total` のうち `Fuse` の候補の下で使った分。
    total_fuse: Counts,
    outcome: Option<Outcome>,
    fusions: usize,
    /// 写しの `act` の中の時間（貪欲法自身の時間。写しの突き合わせは入らない）。
    act_secs: f64,
    /// ループ全体の時間。写しの突き合わせも入る。
    wall_secs: f64,
    /// どの決定でも、写しは `GreedyAgent` と同じ行動を選んだ。
    copy_matches: bool,
    /// 写しと `GreedyAgent` が初めて違った決定。
    mismatch_at: Option<usize>,
    /// 写しが候補を1つも作れず、合法手から選んだ決定の数。
    blind: u64,
}

impl GameReport {
    fn worst(&self) -> Option<&Step> {
        self.steps
            .iter()
            .max_by_key(|s| s.counts.clones.max(s.counts.lookahead))
    }
}

/// fuzz の1局（`crates/probe/src/fuzz.rs` と同じ準備）を写しでプレイする。
/// `check` を立てると、どの決定でも本物の `GreedyAgent` も走らせて比べる（貪欲法の仕事が倍になるので、掃引では切る）。
fn probe_game(db: &CardDb, seed: u64, variant: Variant, hashes: bool, check: bool) -> GameReport {
    let setup = Setup::from_seed(db, seed);
    let mut game = Game::new(db, setup.decks.clone(), seed).expect("valid decks");
    let mut counted: [Option<CountingGreedy>; 2] = [None, None];
    let mut checked: [Option<GreedyAgent>; 2] = [None, None];
    let mut randoms: [Option<RandomAgent>; 2] = [None, None];
    for i in 0..2u64 {
        let agent_seed = seed.wrapping_mul(2) + i;
        match setup.policies[i as usize] {
            Policy::Random => randoms[i as usize] = Some(RandomAgent::new(agent_seed)),
            Policy::Greedy => {
                counted[i as usize] = Some(CountingGreedy::new(agent_seed, variant, hashes));
                if check {
                    checked[i as usize] = Some(GreedyAgent::new(agent_seed));
                }
            }
            Policy::Mcts => unreachable!("the setup comes from from_seed"),
        }
    }

    let start = Instant::now();
    let mut steps = Vec::new();
    let mut total = Counts::default();
    let mut total_fuse = Counts::default();
    let mut act_secs = 0.0;
    let mut fusions = 0usize;
    let mut copy_matches = true;
    let mut mismatch_at = None;
    const MAX_STEPS: usize = 5000;
    let mut index = 0usize;
    while index < MAX_STEPS {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        let hand = game.player(seat).hand.len();
        // この道具自身も合法手を取る（`GreedyAgent` の数には入らない）。
        let legal = game.legal_actions(db);
        let materials = if open_material_slot(&game) {
            legal
                .iter()
                .filter(|a| matches!(a, Action::Choose(Pick::Hand(_))))
                .count()
        } else {
            0
        };
        let fuses = legal
            .iter()
            .filter(|a| matches!(a, Action::Fuse { .. }))
            .count();
        let materials_per_fusion: Vec<usize> = legal
            .iter()
            .filter_map(|&a| match a {
                Action::Fuse { .. } => {
                    let mut after = game.clone();
                    after.step(db, a).expect("legal action must succeed");
                    Some(
                        after
                            .legal_actions(db)
                            .iter()
                            .filter(|a| matches!(a, Action::Choose(Pick::Hand(_))))
                            .count(),
                    )
                }
                _ => None,
            })
            .collect();

        let before = Instant::now();
        let (action, counts, fuse_counts) =
            match (&mut counted[seat.index()], &mut randoms[seat.index()]) {
                (Some(agent), _) => agent.act(db, &game),
                (None, Some(agent)) => (agent.act(db, &game), Counts::default(), Counts::default()),
                _ => unreachable!("every seat has an agent"),
            };
        let ms = before.elapsed().as_secs_f64() * 1e3;
        act_secs += ms / 1e3;

        if let Some(check) = &mut checked[seat.index()] {
            let expected = check.act(db, &game);
            if expected != action && copy_matches {
                copy_matches = false;
                mismatch_at = Some(index);
            }
        }

        if matches!(action, Action::Fuse { .. }) {
            fusions += 1;
        }
        total.add(&counts);
        total_fuse.add(&fuse_counts);
        steps.push(Step {
            index,
            seat,
            phase: game.phase,
            hand,
            materials,
            fuses,
            materials_per_fusion,
            counts,
            fuse_counts,
            ms,
            action,
        });
        game.step(db, action).expect("legal action must succeed");
        index += 1;
    }
    let wall_secs = start.elapsed().as_secs_f64();
    let outcome = match game.phase {
        Phase::Over(o) => Some(o),
        _ => None,
    };
    GameReport {
        seed,
        classes: setup.classes,
        policies: setup.policies,
        decks: setup.decks,
        steps,
        total,
        total_fuse,
        outcome,
        fusions,
        act_secs,
        wall_secs,
        copy_matches,
        mismatch_at,
        blind: counted.iter().flatten().map(|agent| agent.blind).sum(),
    }
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Mulligan(_) => "Mulligan",
        Phase::Main(_) => "Main",
        Phase::Choosing(_) => "Choosing",
        Phase::Over(_) => "Over",
    }
}

fn action_text(action: Action) -> String {
    match action {
        Action::Fuse { hand } => format!("Fuse({hand})"),
        Action::Choose(pick) => format!("Choose({pick:?})"),
        other => format!("{other:?}"),
    }
}

fn print_game(db: &CardDb, report: &GameReport, top: usize) {
    println!(
        "seed {}: {:?} vs {:?}, policies {:?}, {} actions, {} fusions, {:.3} s in the greedy's \
         act ({:.3} s wall with the copy check), outcome {:?}",
        report.seed,
        report.classes[0],
        report.classes[1],
        report.policies,
        report.steps.len(),
        report.fusions,
        report.act_secs,
        report.wall_secs,
        report.outcome
    );
    println!("moves without a candidate: {}", report.blind);
    println!(
        "copy vs GreedyAgent: {}",
        if report.copy_matches {
            "same action at every decision".to_string()
        } else {
            format!("DIFFERENT at step {:?}", report.mismatch_at)
        }
    );

    // 複製の多い決定から順に。
    let mut order: Vec<&Step> = report.steps.iter().collect();
    order.sort_by_key(|s| std::cmp::Reverse(s.counts.clones.max(s.counts.lookahead)));
    println!();
    println!("worst decisions by clones (top {top}):");
    println!(
        "{:>4} {:>6} {:>8} {:>4} {:>4} {:>12} {:>10} {:>13} {:>11} {:>8} {:>9} {:>7} {:>8}  action",
        "step",
        "seat",
        "phase",
        "hand",
        "mats",
        "fuse(mats)",
        "clones",
        "legal_actions",
        "lookahead",
        "leaves",
        "repeated",
        "fuse%",
        "ms"
    );
    for step in order.iter().take(top) {
        let c = &step.counts;
        println!(
            "{:>4} {:>6} {:>8} {:>4} {:>4} {:>12} {:>10} {:>13} {:>11} {:>8} {:>9} {:>7} {:>8.2}  {}",
            step.index,
            format!("{:?}", step.seat),
            phase_name(step.phase),
            step.hand,
            step.materials,
            fuse_text(step),
            c.clones,
            c.legal_actions,
            c.lookahead,
            c.leaves,
            c.repeated,
            format!(
                "{:.2}%",
                100.0 * step.fuse_counts.clones as f64 / c.clones.max(1) as f64
            ),
            step.ms,
            action_text(step.action)
        );
    }

    let t = &report.total;
    let repeated_share = if t.leaves > 0 {
        100.0 * t.repeated as f64 / t.leaves as f64
    } else {
        0.0
    };
    println!();
    println!(
        "total: {} decisions, {} clones, {} legal_actions, {} lookahead, {} leaves \
         ({} repeated, {:.1}%), {:.3} s",
        report.steps.len(),
        t.clones,
        t.legal_actions,
        t.lookahead,
        t.leaves,
        t.repeated,
        repeated_share,
        report.act_secs
    );
    let clone_sum: u64 = report.steps.iter().map(|s| s.counts.clones).sum();
    let lookahead_sum: u64 = report.steps.iter().map(|s| s.counts.lookahead).sum();
    for (name, sum) in [("clones", clone_sum), ("lookahead", lookahead_sum)] {
        if let Some(worst) = report.worst() {
            let worst_value = if name == "clones" {
                worst.counts.clones
            } else {
                worst.counts.lookahead
            };
            println!(
                "  {name}: worst step {} = {} ({:.1}% of the game)",
                worst.index,
                worst_value,
                100.0 * worst_value as f64 / (sum.max(1)) as f64
            );
        }
    }
    println!(
        "  under Fuse candidates: {} clones ({:.2}%), {} lookahead ({:.2}%), {} leaves",
        report.total_fuse.clones,
        100.0 * report.total_fuse.clones as f64 / t.clones.max(1) as f64,
        report.total_fuse.lookahead,
        100.0 * report.total_fuse.lookahead as f64 / t.lookahead.max(1) as f64,
        report.total_fuse.leaves
    );

    // 最も重い決定の手札。素材のカードを名指しできるように。
    if let Some(worst) = report.worst() {
        let game = replay_to(db, report, worst.index);
        let seat = worst.seat;
        let me = game.player(seat);
        let names: Vec<String> = me
            .hand
            .iter()
            .map(|h| {
                let tail = if h.state().fused.is_empty() {
                    ""
                } else {
                    " +fused"
                };
                format!("{}{tail}", db.get(h.card()).name)
            })
            .collect();
        println!(
            "  worst step {} is {:?} {:?}; hand ({}): {}",
            worst.index,
            seat,
            phase_name(worst.phase),
            me.hand.len(),
            names.join(" / ")
        );
    }
}

/// `Fuse` の行動と、その素材の候補の数（`2(8,8)`）。
fn fuse_text(step: &Step) -> String {
    if step.fuses == 0 {
        return "0".to_string();
    }
    let counts: Vec<String> = step
        .materials_per_fusion
        .iter()
        .map(std::string::ToString::to_string)
        .collect();
    format!("{}({})", step.fuses, counts.join(","))
}

/// `step_index` の始まりの盤面（それまでの行動を再生する）。
fn replay_to(db: &CardDb, report: &GameReport, step_index: usize) -> Game {
    let mut game = Game::new(db, report.decks.clone(), report.seed).expect("valid decks");
    for step in report.steps.iter().take(step_index) {
        game.step(db, step.action)
            .expect("legal action must succeed");
    }
    game
}

/// 最も重い決定で `Game::clone` 1回にかかる時間。複製の回数と突き合わせる数。
fn probe_clone_cost(db: &CardDb, report: &GameReport, step: usize) {
    let game = replay_to(db, report, step);
    const N: usize = 200_000;
    let start = Instant::now();
    for _ in 0..N {
        let copy = std::hint::black_box(game.clone());
        std::hint::black_box(&copy);
    }
    let secs = start.elapsed().as_secs_f64();
    let us = secs * 1e6 / N as f64;
    println!();
    println!(
        "one Game::clone at this decision: {us:.3} us ({N} clones in {secs:.3} s); the decision's \
         clones would be {:.3} s at that price",
        report.steps[step].counts.clones as f64 * us / 1e6
    );
}

/// 素材の枠が開いた `base` から `set` を2通りの順番のどちらかで選び、選択を終える。
/// 決着した盤面を返す。
fn play_picks(db: &CardDb, base: &Game, set: &[usize], descending: bool) -> Game {
    let mut game = base.clone();
    let mut order: Vec<usize> = set.to_vec();
    if descending {
        order.reverse();
    }
    for &i in &order {
        // 選んでいる間、手札の添え字は変わらない。素材が手札を離れるのは決着のとき。
        game.step(db, Action::Choose(Pick::Hand(i)))
            .expect("a material pick is legal");
    }
    if matches!(game.phase, Phase::Choosing(_)) {
        game.step(db, Action::Choose(Pick::Done))
            .expect("Done is legal after one pick");
    }
    game
}

/// 同じ素材の集合は選ぶ順番で何も変わらない（`canonical` はこれに頼る）。
/// 候補の空でない部分集合ごとに、昇順と降順で選んで比べる。
fn check_material_order(
    db: &CardDb,
    report: &GameReport,
    worst: &Step,
) -> Option<(usize, usize, usize)> {
    let game = replay_to(db, report, worst.index);
    let fuse = game
        .legal_actions(db)
        .into_iter()
        .find(|a| matches!(a, Action::Fuse { .. }))?;
    let mut base = game;
    base.step(db, fuse).expect("legal action must succeed");
    let candidates: Vec<usize> = base
        .legal_actions(db)
        .iter()
        .filter_map(|a| match a {
            Action::Choose(Pick::Hand(i)) => Some(*i),
            _ => None,
        })
        .collect();
    let mut tested = 0;
    let mut differ = 0;
    for mask in 1u32..(1 << candidates.len()) {
        let set: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(bit, _)| mask & (1 << bit) != 0)
            .map(|(_, &i)| i)
            .collect();
        let ascending = play_picks(db, &base, &set, false);
        let descending = play_picks(db, &base, &set, true);
        tested += 1;
        if ascending.state_hash() != descending.state_hash() {
            differ += 1;
        }
    }
    Some((tested, differ, candidates.len()))
}

fn measure_at(db: &CardDb, game: &Game, variant: Variant, rng_seed: u64) -> (Counts, Action, f64) {
    let mut agent = CountingGreedy::new(rng_seed, variant, false);
    let start = Instant::now();
    let (action, counts, _) = agent.act(db, game);
    (counts, action, start.elapsed().as_secs_f64() * 1e3)
}

fn measure_decision(
    db: &CardDb,
    report: &GameReport,
    step_index: usize,
    variant: Variant,
) -> (Counts, Action, f64) {
    let game = replay_to(db, report, step_index);
    let seat = report.steps[step_index].seat;
    measure_at(db, &game, variant, report.seed * 2 + seat.index() as u64)
}

/// 素材が `m` 枚あるときの、順番のある選び方の数。
fn permutations(m: usize) -> u64 {
    // 下降階乗 `P(m, k)` を `k = 1..=m` で足す。順番を区別した選び方の数。
    (1..=m).fold(0u64, |acc, k| {
        acc + (m - k + 1..=m).fold(1u64, |p, x| p * x as u64)
    })
}

fn subsets(m: usize) -> u64 {
    (1u64 << m) - 1
}

/// 最も重い決定から見た最大の【融合】で、素材の選択のたびに貪欲法が1手打ったときの費用。
/// 素材を選んでいる間、貪欲なロールアウトが1手ごとに払うもの。
fn probe_material_cost(db: &CardDb, report: &GameReport, worst: &Step) {
    let game = replay_to(db, report, worst.index);
    let Some(fuse) = game
        .legal_actions(db)
        .into_iter()
        .find(|a| matches!(a, Action::Fuse { .. }))
    else {
        return;
    };
    let mut state = game.clone();
    state.step(db, fuse).expect("legal action must succeed");
    let materials = state
        .legal_actions(db)
        .iter()
        .filter(|a| matches!(a, Action::Choose(Pick::Hand(_))))
        .count();
    let rng_seed = report.seed * 2 + worst.seat.index() as u64;
    let (counts, action, ms) = measure_at(db, &state, Variant::Exact, rng_seed);
    println!();
    println!("one greedy act at a material choice ({materials} materials, {fuse:?}):");
    println!(
        "  {} clones, {} lookahead, {} leaves, {:.2} ms, chose {}",
        counts.clones,
        counts.lookahead,
        counts.leaves,
        ms,
        action_text(action)
    );
}

#[derive(Parser)]
#[command(
    about = "Measures where `GreedyAgent` spends its time on a fusion that does not choose its materials"
)]
struct Cli {
    #[arg(
        long,
        value_name = "N",
        default_value_t = 710,
        help = "Seed of the game to probe"
    )]
    seed: u64,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 0,
        help = "Probe seeds 0..N, one game each, and print the heaviest"
    )]
    sweep: usize,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 0,
        help = "Check the copy against `GreedyAgent` with seeds 0..N"
    )]
    check_seeds: usize,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 20,
        help = "Number of rows of the tables"
    )]
    top: usize,
    #[arg(long, help = "Measure the heaviest decision under the three rules")]
    variants: bool,
    #[arg(
        long = "mcts",
        help = "Measure the same decision with MCTS, with random and greedy rollouts"
    )]
    with_mcts: bool,
}

fn main() {
    let Cli {
        seed,
        sweep,
        check_seeds,
        top,
        variants,
        with_mcts,
    } = Cli::parse();
    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &cardsim_files::DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .expect("load cards.json");
    let mut db = cardsim_cards::card_db_at(None, &table).expect("the card ID table builds");
    catalog.overlay(&mut db);

    if check_seeds > 0 {
        // 写しは `GreedyAgent` と同じ行動を選ばなければならない。
        // 選ばなければ数は本物の `GreedyAgent` のものではない。
        // 両方の席、すべての決定、seed 0..N。
        println!("copy check: seeds 0..{check_seeds}, both seats, every decision");
        let start = Instant::now();
        let mut games = 0usize;
        let mut decisions = 0usize;
        let mut mismatches = Vec::new();
        let mut blind = 0;
        for s in 0..check_seeds as u64 {
            let report = probe_game(&db, s, Variant::Exact, false, true);
            games += 1;
            decisions += report.steps.len();
            blind += report.blind;
            if !report.copy_matches {
                mismatches.push((s, report.mismatch_at));
            }
        }
        println!(
            "{games} games, {decisions} greedy decisions ({blind} without a candidate), {} games with a \
             difference, {:.1} s",
            mismatches.len(),
            start.elapsed().as_secs_f64()
        );
        for (seed, at) in mismatches.iter().take(20) {
            println!("  seed {seed}: first difference at step {at:?}");
        }
        return;
    }

    if sweep > 0 {
        println!("sweep: seeds 0..{sweep}, one game each, single-threaded, no leaf hashes");
        let start = Instant::now();
        let mut games: Vec<(f64, GameReport)> = Vec::with_capacity(sweep);
        for s in 0..sweep as u64 {
            let report = probe_game(&db, s, Variant::Exact, false, false);
            games.push((report.act_secs, report));
        }
        let wall = start.elapsed().as_secs_f64();
        let total_s: f64 = games.iter().map(|(s, _)| s).sum();
        let steps: usize = games.iter().map(|(_, r)| r.steps.len()).sum();
        let clones: u64 = games.iter().map(|(_, r)| r.total.clones).sum();
        let lookahead: u64 = games.iter().map(|(_, r)| r.total.lookahead).sum();
        let fuse_clones: u64 = games.iter().map(|(_, r)| r.total_fuse.clones).sum();
        let fusion_games = games.iter().filter(|(_, r)| r.fusions > 0).count();
        let blind: u64 = games.iter().map(|(_, r)| r.blind).sum();
        println!(
            "{sweep} games: {} actions, {clones} clones, {lookahead} lookahead, \
             {fuse_clones} clones under Fuse candidates ({:.2}%), {fusion_games} games played a \
             fusion, {blind} moves without a candidate, {total_s:.1} s in games ({wall:.1} s wall)",
            steps,
            100.0 * fuse_clones as f64 / clones.max(1) as f64
        );
        // 複製の多い対局から並べる。問題の形を確かめるためで、時間の順位ではない（秒数は端末の負荷で動く）。
        games.sort_by_key(|(_, r)| std::cmp::Reverse(r.total.clones));
        println!();
        println!(
            "{:>6} {:>12} {:>8} {:>8} {:>8} {:>11} {:>10}  classes / policies",
            "seed", "clones", "fuse", "fusions", "fuse+", "lookahead", "worst"
        );
        for (_, r) in games.iter().take(top) {
            let worst = r.worst().map_or(0, |s| s.counts.clones);
            let fuse_share = 100.0 * r.total_fuse.clones as f64 / r.total.clones.max(1) as f64;
            let fusion_cards: usize = r
                .decks
                .iter()
                .flatten()
                .filter(|&&c| db.get(c).abilities(Trigger::Fused).next().is_some())
                .count();
            println!(
                "{:>6} {:>12} {:>7.2}% {:>8} {:>8} {:>11} {:>10}  {:?} vs {:?} / {:?}",
                r.seed,
                r.total.clones,
                fuse_share,
                r.fusions,
                fusion_cards,
                r.total.lookahead,
                worst,
                r.classes[0],
                r.classes[1],
                r.policies
            );
        }
        let over = games.iter().filter(|(s, _)| *s > 1.0).count();
        println!();
        println!(
            "the top 4 games are {:.1}% of all clones; {over} games took over 1.0 s",
            100.0
                * games
                    .iter()
                    .take(4)
                    .map(|(_, r)| r.total.clones)
                    .sum::<u64>() as f64
                / clones.max(1) as f64
        );
        return;
    }

    let report = probe_game(&db, seed, Variant::Exact, true, true);
    print_game(&db, &report, top);

    if variants {
        let Some(worst) = report.worst() else {
            return;
        };
        let index = worst.index;
        println!();
        println!("variants of the worst decision (step {index}):");
        println!(
            "{:>9} {:>10} {:>13} {:>11} {:>8} {:>8} {:>10}  note",
            "variant", "clones", "legal_actions", "lookahead", "leaves", "ms", "action"
        );
        let materials: Vec<usize> = worst.materials_per_fusion.clone();
        let orders: u64 = materials.iter().map(|&m| permutations(m)).sum();
        let paths: u64 = materials.iter().map(|&m| subsets(m)).sum();
        for variant in [Variant::Exact, Variant::Canonical, Variant::NoSearch] {
            let (counts, action, ms) = measure_decision(&db, &report, index, variant);
            let note = match variant {
                Variant::Exact if !materials.is_empty() => format!(
                    "{} fusions x {} materials: {orders} orders of {paths} sets",
                    materials.len(),
                    materials
                        .iter()
                        .map(std::string::ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("+"),
                ),
                Variant::Canonical if !materials.is_empty() => {
                    format!("one path per set: {paths} paths")
                }
                Variant::NoSearch => "one path per fusion".to_string(),
                _ => String::new(),
            };
            println!(
                "{:>9} {:>10} {:>13} {:>11} {:>8} {:>8.2} {:>10}  {}",
                variant.name(),
                counts.clones,
                counts.legal_actions,
                counts.lookahead,
                counts.leaves,
                ms,
                action_text(action),
                note
            );
        }
        probe_material_cost(&db, &report, worst);
        probe_clone_cost(&db, &report, worst.index);
        if let Some((tested, differ, materials)) = check_material_order(&db, &report, worst) {
            println!(
                "nothing depends on the pick order: {tested} subsets of {materials} materials \
                 picked ascending vs descending, {differ} ended in a different board"
            );
        }
    }

    if with_mcts {
        // 最も複製回数の多かった局面でMCTSを比較する。
        // 探索の節点は行動ごとに展開する。
        // 貪欲なロールアウトは行動選択のたびに `greedy_act` を呼んで再び行動を列挙・評価する。
        // この計測は2反復、候補1つ、1ターンのホライズンで行う。
        let Some(worst) = report.worst() else {
            return;
        };
        let game = replay_to(&db, &report, worst.index);
        let seat = worst.seat;
        println!();
        println!(
            "MCTS at the worst decision (step {}, iters 2, candidates 1, horizon 1):",
            worst.index
        );
        for rollout in [Rollout::Random, Rollout::Greedy] {
            let config = MctsConfig {
                iterations: 2,
                candidates: 1,
                horizon_turns: 1,
                rollout,
                ..MctsConfig::default()
            };
            let mut agent = MctsAgent::new(report.seed * 2 + seat.index() as u64, config);
            let start = Instant::now();
            let action = agent.act(&db, &game);
            println!(
                "  rollout {:?}: {:.3} s, chose {}",
                rollout,
                start.elapsed().as_secs_f64(),
                action_text(action)
            );
        }
    }
}
