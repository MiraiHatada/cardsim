//! 価値ネットワークと AlphaZero の方策価値ネットワークを訓練するための、並列の自己対局データ生成。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cardsim_core::{ACTION_SPACE, CardDb, CardId, Game, Outcome, Phase, Rng, Seat};
use cardsim_encode::Encoder;

use crate::{
    Agent, AzAgent, AzConfig, AzNet, MctsAgent, MctsConfig, Weights, greedy_act, play_game,
};

const MAX_STEPS_PER_GAME: usize = 20_000;

/// MCTSで自己対局するときに対局の種から `MctsAgent` の種を作るための定数。
const MCTS_SEED_MIX: u64 = 0x5A5A_A5A5_0F0F_F0F0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelfPlayPhases {
    Main,
    #[default]
    All,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SelfPlayPolicy {
    #[default]
    Greedy,
    Mcts(MctsConfig),
}

#[derive(Clone, Debug)]
pub struct SelfPlayOptions {
    pub games: usize,
    pub seed: u64,
    pub epsilon: f32,
    pub samples_per_game: usize,
    pub threads: usize,
    pub both_views: bool,
    pub phases: SelfPlayPhases,
    pub policy: SelfPlayPolicy,
}

impl Default for SelfPlayOptions {
    fn default() -> Self {
        Self {
            games: 0,
            seed: 0,
            epsilon: 0.1,
            samples_per_game: 8,
            threads: 0,
            both_views: true,
            phases: SelfPlayPhases::All,
            policy: SelfPlayPolicy::Greedy,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SelfPlayData {
    pub floats: Vec<f32>,
    pub cards: Vec<i32>,
    pub values: Vec<f32>,
    pub samples: usize,
    pub float_len: usize,
    pub card_slots: usize,
    /// `MctsAgent` が候補なしで指したために標本の候補から除いた決定点の数。
    pub blind_dropped: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SelfPlayAzData {
    pub floats: Vec<f32>,
    pub cards: Vec<i32>,
    pub masks: Vec<bool>,
    pub pis: Vec<f32>,
    pub values: Vec<f32>,
    pub samples: usize,
    pub float_len: usize,
    pub card_slots: usize,
    /// `AzAgent` が候補なしで指したために教師データから除いた決定点の数。
    pub blind_dropped: usize,
}

/// 対戦するデッキの組。
#[derive(Clone, Copy, Debug)]
pub struct DeckPair<'a> {
    pub a: &'a [CardId],
    pub b: &'a [CardId],
}

/// 自己対局の回し方。
#[derive(Clone, Copy, Debug)]
pub struct SelfPlayRun {
    pub games: usize,
    pub seed: u64,
    pub threads: usize,
}

/// AZの探索の設定。
#[derive(Clone, Copy, Debug)]
pub struct AzSearch {
    pub candidates: usize,
    pub sims: usize,
}

/// `GreedyAgent` どうしを `games` 局、ε-貪欲法で戦わせ、対局の番号で先攻のデッキを入れ替え、1局につき `samples_per_game` 個まで状態を抜き出す。
///
/// `both_views` が真なら、抜き出した状態を両方の席の側から1度ずつ数値化する。
/// `phases` が `SelfPlayPhases::All` なら `Phase::Main` と `Phase::Choosing` の両方が候補になる。
/// `Phase::Mulligan` は飛ばす。
///
/// `(seed, games, epsilon, samples_per_game, both_views, phases)` が同じなら、出力は `threads` によらず同じになる。
pub fn selfplay_values(
    db: &CardDb,
    encoder: &Encoder,
    decks: DeckPair<'_>,
    run: SelfPlayRun,
    epsilon: f32,
    samples_per_game: usize,
    both_views: bool,
    phases: SelfPlayPhases,
) -> SelfPlayData {
    selfplay_values_with_options(
        db,
        encoder,
        decks.a,
        decks.b,
        &SelfPlayOptions {
            games: run.games,
            seed: run.seed,
            epsilon,
            samples_per_game,
            threads: run.threads,
            both_views,
            phases,
            policy: SelfPlayPolicy::Greedy,
        },
    )
}

/// `options` のとおりに自己対局を `options.games` 局行い、数値化した観測と結果のラベルを返す。
/// 方策は `Greedy` と `Mcts` から選べる。
pub fn selfplay_values_with_options(
    db: &CardDb,
    encoder: &Encoder,
    deck_a: &[CardId],
    deck_b: &[CardId],
    options: &SelfPlayOptions,
) -> SelfPlayData {
    let spec = encoder.spec();
    let float_len = spec.float_len;
    let card_slots = spec.card_slots;

    if options.games == 0 || options.samples_per_game == 0 {
        return SelfPlayData {
            floats: Vec::new(),
            cards: Vec::new(),
            values: Vec::new(),
            samples: 0,
            float_len,
            card_slots,
            blind_dropped: 0,
        };
    }

    let n_threads = if options.threads == 0 {
        std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(1)
    } else {
        options.threads
    }
    .min(options.games.max(1));

    let mut chunks: Vec<SelfPlayData> = Vec::with_capacity(n_threads);
    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(n_threads);
        for worker_idx in 0..n_threads {
            let start = worker_idx * options.games / n_threads;
            let end = (worker_idx + 1) * options.games / n_threads;
            handles.push(
                s.spawn(move || run_game_range(db, encoder, deck_a, deck_b, start, end, options)),
            );
        }
        for h in handles {
            chunks.push(h.join().expect("selfplay worker panicked"));
        }
    });

    let total_samples: usize = chunks.iter().map(|c| c.samples).sum();
    let blind_dropped: usize = chunks.iter().map(|c| c.blind_dropped).sum();
    let mut floats = Vec::with_capacity(total_samples * float_len);
    let mut cards = Vec::with_capacity(total_samples * card_slots);
    let mut values = Vec::with_capacity(total_samples);

    for chunk in chunks {
        floats.extend_from_slice(&chunk.floats);
        cards.extend_from_slice(&chunk.cards);
        values.extend_from_slice(&chunk.values);
    }

    SelfPlayData {
        floats,
        cards,
        values,
        samples: total_samples,
        float_len,
        card_slots,
        blind_dropped,
    }
}

fn run_game_range(
    db: &CardDb,
    encoder: &Encoder,
    deck_a: &[CardId],
    deck_b: &[CardId],
    start: usize,
    end: usize,
    options: &SelfPlayOptions,
) -> SelfPlayData {
    let spec = encoder.spec();
    let float_len = spec.float_len;
    let card_slots = spec.card_slots;
    let views_per_state = if options.both_views { 2 } else { 1 };
    let cap = (end.saturating_sub(start)) * options.samples_per_game * views_per_state;

    let mut floats = Vec::with_capacity(cap * float_len);
    let mut cards = Vec::with_capacity(cap * card_slots);
    let mut values = Vec::with_capacity(cap);
    let mut samples = 0usize;
    let mut blind_dropped = 0usize;

    let weights = Weights::default();
    let mut candidate_states: Vec<(Game, Seat)> = Vec::with_capacity(64);
    let mut indices: Vec<usize> = Vec::with_capacity(64);

    for game_idx in start..end {
        let game_seed = options.seed.wrapping_add(game_idx as u64);
        let a_first = game_idx % 2 == 0;
        let decks = if a_first {
            [deck_a.to_vec(), deck_b.to_vec()]
        } else {
            [deck_b.to_vec(), deck_a.to_vec()]
        };

        let mut game = Game::new(db, decks, game_seed).expect("valid decks in selfplay");
        let mut rng = Rng::new(game_seed ^ 0xA5A5_5A5A_F0F0_0F0F);
        let mut mcts_agent = match &options.policy {
            SelfPlayPolicy::Greedy => None,
            SelfPlayPolicy::Mcts(cfg) => {
                Some(MctsAgent::new(game_seed ^ MCTS_SEED_MIX, cfg.clone()))
            }
        };
        candidate_states.clear();
        let mut dropped_in_game = 0usize;

        for _ in 0..MAX_STEPS_PER_GAME {
            let candidate = match game.phase {
                Phase::Over(_) => break,
                Phase::Main(seat) => Some(seat),
                Phase::Choosing(seat) => (options.phases == SelfPlayPhases::All).then_some(seat),
                Phase::Mulligan(_) => None,
            };
            if let Some(seat) = candidate {
                candidate_states.push((game.clone(), seat));
            }

            let use_random = if options.epsilon <= 0.0 {
                false
            } else if options.epsilon >= 1.0 {
                true
            } else {
                let u = (rng.next_u64() >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
                u < f64::from(options.epsilon)
            };

            let action = if use_random {
                let legal = game.legal_actions(db);
                legal[rng.below(legal.len())]
            } else {
                match &mut mcts_agent {
                    Some(agent) => {
                        let blind_before = agent.blind_moves();
                        let action = agent.act(db, &game);
                        // 候補なしで指した決定点は、標本の候補に入れない。対局はそのまま続ける。
                        if agent.blind_moves() > blind_before && candidate.is_some() {
                            candidate_states.pop();
                            dropped_in_game += 1;
                        }
                        action
                    }
                    None => greedy_act(db, &game, &weights, &mut rng),
                }
            };
            game.step(db, action)
                .expect("legal action in selfplay must succeed");
        }

        let Phase::Over(outcome) = game.phase else {
            continue;
        };
        blind_dropped += dropped_in_game;

        let k = options.samples_per_game.min(candidate_states.len());
        if k == 0 {
            continue;
        }

        indices.clear();
        indices.extend(0..candidate_states.len());
        for i in 0..k {
            let j = i + rng.below(indices.len() - i);
            indices.swap(i, j);
        }
        indices.truncate(k);
        indices.sort_unstable();

        for &idx in &indices {
            let (ref state, to_move) = candidate_states[idx];
            let seats: &[Seat] = if options.both_views {
                &[to_move, to_move.other()]
            } else {
                std::slice::from_ref(&to_move)
            };
            for &viewer in seats {
                let f_start = floats.len();
                floats.resize(f_start + float_len, 0.0);
                let c_start = cards.len();
                cards.resize(c_start + card_slots, 0);

                encoder.encode_into(
                    db,
                    state,
                    viewer,
                    &mut floats[f_start..f_start + float_len],
                    &mut cards[c_start..c_start + card_slots],
                );

                let label = match outcome {
                    Outcome::Win(winner) => {
                        if winner == viewer {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                    Outcome::Draw => 0.0,
                };
                values.push(label);
                samples += 1;
            }
        }
    }

    SelfPlayData {
        floats,
        cards,
        values,
        samples,
        float_len,
        card_slots,
        blind_dropped,
    }
}

struct SingleGameAz {
    floats: Vec<f32>,
    cards: Vec<i32>,
    masks: Vec<bool>,
    pis: Vec<f32>,
    values: Vec<f32>,
    samples: usize,
    blind_dropped: usize,
}

/// 対局の結果が出るまで決定点ごとのデータを保持する。
struct AzRows {
    floats: Vec<f32>,
    cards: Vec<i32>,
    masks: Vec<bool>,
    pis: Vec<f32>,
    movers: Vec<Seat>,
    blind_dropped: usize,
}

impl AzRows {
    fn with_capacity(steps: usize, float_len: usize, card_slots: usize) -> Self {
        Self {
            floats: Vec::with_capacity(steps * float_len),
            cards: Vec::with_capacity(steps * card_slots),
            masks: Vec::with_capacity(steps * ACTION_SPACE),
            pis: Vec::with_capacity(steps * ACTION_SPACE),
            movers: Vec::with_capacity(steps),
            blind_dropped: 0,
        }
    }

    /// `mover` が指す前の盤面 `game` と方策分布 `pi` から教師データを1行作る。
    /// 候補がなく方策分布を得られなかった場合は観測・マスク・分布・値のどれも残さず、除いた決定点の数だけ増やす。
    fn push(
        &mut self,
        db: &CardDb,
        encoder: &Encoder,
        game: &Game,
        mover: Seat,
        pi: Option<&[f32; ACTION_SPACE]>,
    ) {
        let Some(pi) = pi else {
            self.blind_dropped += 1;
            return;
        };
        let spec = encoder.spec();
        let f_start = self.floats.len();
        self.floats.resize(f_start + spec.float_len, 0.0);
        let c_start = self.cards.len();
        self.cards.resize(c_start + spec.card_slots, 0);
        encoder.encode_into(
            db,
            game,
            mover,
            &mut self.floats[f_start..],
            &mut self.cards[c_start..],
        );

        let m_start = self.masks.len();
        self.masks.resize(m_start + ACTION_SPACE, false);
        for a in game.legal_actions(db) {
            self.masks[m_start + a.index()] = true;
        }
        self.pis.extend_from_slice(pi);
        self.movers.push(mover);
    }

    /// 対局の結果を各決定点の手番の側から見た値に変換する。
    fn finish(self, outcome: Outcome) -> SingleGameAz {
        let values: Vec<f32> = self
            .movers
            .iter()
            .map(|&mover| match outcome {
                Outcome::Win(winner) => {
                    if winner == mover {
                        1.0
                    } else {
                        -1.0
                    }
                }
                Outcome::Draw => 0.0,
            })
            .collect();
        SingleGameAz {
            floats: self.floats,
            cards: self.cards,
            masks: self.masks,
            pis: self.pis,
            samples: values.len(),
            values,
            blind_dropped: self.blind_dropped,
        }
    }
}

fn run_single_az_game(
    db: &CardDb,
    net: &Arc<AzNet>,
    decks: DeckPair<'_>,
    game_idx: usize,
    seed: u64,
    search: AzSearch,
) -> Option<SingleGameAz> {
    let spec = net.encoder.spec();
    let game_seed = seed.wrapping_add(game_idx as u64);
    let a_first = game_idx.is_multiple_of(2);
    let decks = if a_first {
        [decks.a.to_vec(), decks.b.to_vec()]
    } else {
        [decks.b.to_vec(), decks.a.to_vec()]
    };

    let mut game = Game::new(db, decks, game_seed).expect("valid decks in selfplay_az");
    let config = AzConfig::selfplay(Arc::clone(net), search.candidates, search.sims);
    let mut agent = AzAgent::new(game_seed ^ 0x5A5A_A5A5_0F0F_F0F0, config);

    let mut rows = AzRows::with_capacity(48, spec.float_len, spec.card_slots);

    for _ in 0..MAX_STEPS_PER_GAME {
        match game.phase {
            Phase::Over(_) => break,
            Phase::Mulligan(_) => {
                let (action, _) = agent.search_and_act(db, &game);
                game.step(db, action)
                    .expect("legal action in selfplay_az must succeed");
            }
            Phase::Main(mover) | Phase::Choosing(mover) => {
                let (action, pi) = agent.search_and_act(db, &game);
                rows.push(db, &net.encoder, &game, mover, pi.as_ref());
                game.step(db, action)
                    .expect("legal action in selfplay_az must succeed");
            }
        }
    }

    let Phase::Over(outcome) = game.phase else {
        return None;
    };
    Some(rows.finish(outcome))
}

/// `AzAgent` どうしの自己対局を `games` 局行う。
/// ルートには Dirichlet のノイズを振り、各プレイヤーの最初の10回の決定は温度 `T = 1`、その後は argmax で選ぶ。
///
/// 行動を選ぶ決定（`Phase::Main` と `Phase::Choosing`。`Phase::Mulligan` は除く）ごとに、手番の側の観測・合法手のマスク・ルートの訪問回数を正規化した分布 `pi`・その側から見た最終結果 `z` を残す。
/// 候補が作れず合法手から一様に選んだ決定点は除き、その数を `blind_dropped` に記録する。
///
/// `(seed, games, candidates, sims)` が同じなら、出力は `threads` によらず同じになる。
pub fn selfplay_az(
    db: &CardDb,
    net: &Arc<AzNet>,
    decks: DeckPair<'_>,
    run: SelfPlayRun,
    search: AzSearch,
) -> SelfPlayAzData {
    let spec = net.encoder.spec();
    let float_len = spec.float_len;
    let card_slots = spec.card_slots;

    if run.games == 0 {
        return SelfPlayAzData {
            floats: Vec::new(),
            cards: Vec::new(),
            masks: Vec::new(),
            pis: Vec::new(),
            values: Vec::new(),
            samples: 0,
            float_len,
            card_slots,
            blind_dropped: 0,
        };
    }

    let n_threads = if run.threads == 0 {
        std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(1)
    } else {
        run.threads
    }
    .min(run.games.max(1));

    let next_game = AtomicUsize::new(0);
    let next_game_ref = &next_game;
    let mut worker_lists: Vec<Vec<(usize, SingleGameAz)>> = Vec::with_capacity(n_threads);

    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(n_threads);
        for _ in 0..n_threads {
            handles.push(s.spawn(move || {
                let mut local = Vec::new();
                loop {
                    let game_idx = next_game_ref.fetch_add(1, Ordering::Relaxed);
                    if game_idx >= run.games {
                        break;
                    }
                    if let Some(g) = run_single_az_game(db, net, decks, game_idx, run.seed, search)
                    {
                        local.push((game_idx, g));
                    }
                }
                local
            }));
        }
        for h in handles {
            worker_lists.push(h.join().expect("selfplay_az worker panicked"));
        }
    });

    let mut all_games: Vec<(usize, SingleGameAz)> = worker_lists.into_iter().flatten().collect();
    all_games.sort_unstable_by_key(|(idx, _)| *idx);

    let total_samples: usize = all_games.iter().map(|(_, g)| g.samples).sum();
    let blind_dropped: usize = all_games.iter().map(|(_, g)| g.blind_dropped).sum();
    let mut floats = Vec::with_capacity(total_samples * float_len);
    let mut cards = Vec::with_capacity(total_samples * card_slots);
    let mut masks = Vec::with_capacity(total_samples * ACTION_SPACE);
    let mut pis = Vec::with_capacity(total_samples * ACTION_SPACE);
    let mut values = Vec::with_capacity(total_samples);

    for (_, g) in all_games {
        floats.extend_from_slice(&g.floats);
        cards.extend_from_slice(&g.cards);
        masks.extend_from_slice(&g.masks);
        pis.extend_from_slice(&g.pis);
        values.extend_from_slice(&g.values);
    }

    SelfPlayAzData {
        floats,
        cards,
        masks,
        pis,
        values,
        samples: total_samples,
        float_len,
        card_slots,
        blind_dropped,
    }
}

/// [`eval_az_matchup`] の結果。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AzMatchup {
    pub wins_new: u64,
    pub wins_prev: u64,
    /// 引き分けの対局数。手数の上限までに終わらなかった対局も含む。
    pub draws: u64,
    /// `net_new` の側が候補なしで指した手の数。
    pub blind_moves_new: u64,
    /// `net_prev` の側が候補なしで指した手の数。
    pub blind_moves_prev: u64,
}

impl AzMatchup {
    fn merge(&mut self, other: &AzMatchup) {
        self.wins_new += other.wins_new;
        self.wins_prev += other.wins_prev;
        self.draws += other.draws;
        self.blind_moves_new += other.blind_moves_new;
        self.blind_moves_prev += other.blind_moves_prev;
    }
}

/// `net_new` と `net_prev` を `games` 局戦わせる（ルートのノイズも温度も無し）。
/// デッキの割り当て（`decks.a` と `decks.b`）と手番（`First` と `Second`）の両方を均す。
pub fn eval_az_matchup(
    db: &CardDb,
    decks: DeckPair<'_>,
    net_new: &Arc<AzNet>,
    net_prev: &Arc<AzNet>,
    run: SelfPlayRun,
    search: AzSearch,
) -> AzMatchup {
    if run.games == 0 {
        return AzMatchup::default();
    }

    let n_threads = if run.threads == 0 {
        std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(1)
    } else {
        run.threads
    }
    .min(run.games.max(1));

    let mut cfg_new = AzConfig::new(Arc::clone(net_new));
    cfg_new.candidates = search.candidates;
    cfg_new.sims = search.sims;

    let mut cfg_prev = AzConfig::new(Arc::clone(net_prev));
    cfg_prev.candidates = search.candidates;
    cfg_prev.sims = search.sims;

    let cfg_new_ref = &cfg_new;
    let cfg_prev_ref = &cfg_prev;
    let next_game = AtomicUsize::new(0);
    let next_game_ref = &next_game;

    let mut totals = AzMatchup::default();
    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(n_threads);
        for _ in 0..n_threads {
            handles.push(s.spawn(move || {
                let mut local = AzMatchup::default();

                loop {
                    let game_idx = next_game_ref.fetch_add(1, Ordering::Relaxed);
                    if game_idx >= run.games {
                        break;
                    }
                    let game_seed = run.seed.wrapping_add((game_idx / 4) as u64);
                    // (new_seat, a_first) の4通りを順に回す。
                    // 0: new=First(decks.a), prev=Second(decks.b)
                    // 1: prev=First(decks.b), new=Second(decks.a)
                    // 2: new=First(decks.b), prev=Second(decks.a)
                    // 3: prev=First(decks.a), new=Second(decks.b)
                    let new_is_first = game_idx.is_multiple_of(2);
                    let new_has_deck_a = (game_idx / 2).is_multiple_of(2);
                    let a_first = new_is_first == new_has_deck_a;

                    let decks = if a_first {
                        [decks.a.to_vec(), decks.b.to_vec()]
                    } else {
                        [decks.b.to_vec(), decks.a.to_vec()]
                    };

                    let mut agent_new = AzAgent::new(
                        game_seed.wrapping_mul(2).wrapping_add(game_idx as u64),
                        cfg_new_ref.clone(),
                    );
                    let mut agent_prev = AzAgent::new(
                        game_seed
                            .wrapping_mul(2)
                            .wrapping_add(1)
                            .wrapping_add(game_idx as u64),
                        cfg_prev_ref.clone(),
                    );

                    let mut agents: [&mut dyn Agent; 2] = if new_is_first {
                        [&mut agent_new, &mut agent_prev]
                    } else {
                        [&mut agent_prev, &mut agent_new]
                    };

                    match play_game(db, decks, game_seed, &mut agents, MAX_STEPS_PER_GAME) {
                        Some((Outcome::Win(winner), _, _)) => {
                            let new_won = (winner == Seat::First) == new_is_first;
                            if new_won {
                                local.wins_new += 1;
                            } else {
                                local.wins_prev += 1;
                            }
                        }
                        Some((Outcome::Draw, _, _)) | None => {
                            local.draws += 1;
                        }
                    }
                    local.blind_moves_new += u64::from(agent_new.blind_moves());
                    local.blind_moves_prev += u64::from(agent_prev.blind_moves());
                }
                local
            }));
        }
        for h in handles {
            totals.merge(&h.join().expect("eval_az_matchup worker panicked"));
        }
    });

    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::tests::{db, decision, deck, no_candidates};

    /// 方策分布が無い決定点では観測・マスク・分布・値のどれも残さない。
    #[test]
    fn a_decision_without_a_distribution_leaves_no_row() {
        let db = db();
        let (game, me) = decision(&db);
        let encoder = Encoder::new(&db);
        let spec = encoder.spec();
        let legal = game.legal_actions(&db);
        let mut pi = [0.0f32; ACTION_SPACE];
        pi[legal[0].index()] = 1.0;

        let mut rows = AzRows::with_capacity(3, spec.float_len, spec.card_slots);
        rows.push(&db, &encoder, &game, me, Some(&pi));
        rows.push(&db, &encoder, &game, me, None);
        rows.push(&db, &encoder, &game, me, Some(&pi));
        let single = rows.finish(Outcome::Win(me));

        assert_eq!(single.blind_dropped, 1);
        assert_eq!(single.samples, 2);
        assert_eq!(single.floats.len(), 2 * spec.float_len);
        assert_eq!(single.cards.len(), 2 * spec.card_slots);
        assert_eq!(single.masks.len(), 2 * ACTION_SPACE);
        assert_eq!(single.pis.len(), 2 * ACTION_SPACE);
        assert_eq!(single.values, [1.0, 1.0]);
        assert_eq!(
            single.masks[..ACTION_SPACE].iter().filter(|&&m| m).count(),
            legal.len()
        );
        assert_eq!(single.pis[..ACTION_SPACE], pi);
    }

    /// 候補なしで指した決定点は値の標本から除いて `blind_dropped` に数える。合法手が1つしかない決定点は残す。
    #[test]
    fn blind_decisions_are_left_out_of_the_value_samples() {
        const GAMES: u64 = 2;
        const SEED: u64 = 3;
        let db = db();
        let deck = deck();
        let encoder = Encoder::new(&db);
        let config = MctsConfig {
            candidates: 2,
            iterations: 8,
            deck_belief: no_candidates(),
            ..MctsConfig::default()
        };
        let options = SelfPlayOptions {
            games: GAMES as usize,
            seed: SEED,
            epsilon: 0.0,
            samples_per_game: 500,
            threads: 1,
            both_views: false,
            phases: SelfPlayPhases::All,
            policy: SelfPlayPolicy::Mcts(config.clone()),
        };
        let data = selfplay_values_with_options(&db, &encoder, &deck, &deck, &options);

        // 同じ種で対局を再現し、合法手が1つしかない決定点と複数ある決定点を別々に数える。
        let (mut forced, mut blind) = (0usize, 0usize);
        for game_idx in 0..GAMES {
            let game_seed = SEED + game_idx;
            let mut game =
                Game::new(&db, [deck.clone(), deck.clone()], game_seed).expect("valid decks");
            let mut agent = MctsAgent::new(game_seed ^ MCTS_SEED_MIX, config.clone());
            while !game.is_over() {
                if matches!(game.phase, Phase::Main(_) | Phase::Choosing(_)) {
                    if game.legal_actions(&db).len() == 1 {
                        forced += 1;
                    } else {
                        blind += 1;
                    }
                }
                let action = agent.act(&db, &game);
                game.step(&db, action).expect("legal action");
            }
        }

        assert!(forced > 0, "the games have forced moves");
        assert!(blind > 0, "the games have decisions with choices");
        assert_eq!(data.samples, forced);
        assert_eq!(data.blind_dropped, blind);
        assert_eq!(data.values.len(), data.samples);
        assert_eq!(data.floats.len(), data.samples * data.float_len);
        assert_eq!(data.cards.len(), data.samples * data.card_slots);
    }
}
