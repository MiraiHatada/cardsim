//! ルールの fuzz：ランダムなデッキと `Agent` でゲームをプレイし、各手の後にエンジンの不変条件を確かめる。
//! 短い実行は `tests/fuzz.rs` で毎回のテストに入れ、カードやルールに触れない変更でも破れに気づけるようにする。
//! 長い実行は `examples/fuzz.rs`。
//!
//! 確かめること：
//! - 合法手：ゲームが終わるまで空でなく、重複がなく、行動空間の中にあり、`Action::from_index(a.index()) == a` を満たす。
//! - 一覧に無い行動IDは `step` が拒否し、状態を変えない。
//! - カードの数：プレイヤーごとに、デッキ・手札・場・墓場・消滅にあるカード（プレイ中のカードを含む）が、デッキの枚数と `Player::cards_created` の和に等しい。
//! - 状態の形：場と手札の上限、PPと体力の上限、死んだユニットが場に残らないこと。
//!   カウントダウン0のカードが残らないこと（0になったカードは同じ行動で破壊される）。
//!   印アミュレットは種類ごとに片側1枚までで印が1以上、`pending` は選択中だけ立つ。
//! - 処理待ち：対局が終わっていなければ、行動と行動の間で `Game::is_resolving` が偽。
//! - 個体のID：両プレイヤーの手札・デッキ・場・クレストを通して重複しない（`Game::check_instance_ids`）。
//! - リーダーエリア：クレストと【信仰】を合わせて `LeaderArea::SLOTS` まで（`check_leader_area`） [rule:crest.leader-area-limit]。
//! - ターンの数：通しの `Game::turn` が両者の `turns_taken` の和で、先攻と後攻が交互（`check_turn_counts`）。
//! - 手札かデッキの、フォロワーでないカードにステータス変更が無いこと。スペル・アミュレットは攻撃力も体力も持たない（`check_reserve_stats`）。
//! - 隠れた領域の記録：封をした対局では、真の値で `Trace` をたどり直した手札・デッキが実際と一致する。
//! - 探索のルート：手番のプレイヤーの決定点で観測者の知識を必ず作れる。毎手、両席で真のデッキリストから候補を作る。
//!   公開の盤面と観測者の手札・デッキが知識と一致し、カードの枚数と個体IDの不変条件を満たすことを確かめる。
//!   行動を選ぶプレイヤーの合法手は真の盤面の合法手と順まで一致する。
//!   上限に達して候補を作れなかった局面は数えるだけで失敗にしない。
//!   MCTSどうしの全局がパニックせずに不変条件を保って終局する。
//! - 本当の経歴：候補を作る手順で本当の経歴をたどり、各選択で本当の値を選べるか確かめる（[`Follow`] で局面を選ぶ）。
//! - 経過：能力の始まりと終わりが対になり、出来事の中身だけで手の前の値から手の後の値が作り直せる（`check_moments`・`check_sections`・`check_rebuild`）。
//! - ゲームが `max_steps` 以内に終わる。
//! - 打ち直し：同じ乱数の種で対局を再現し、盤面のハッシュが一致することと、両者の列と証拠が審判を通ることを確かめる。
//!   片方だけが知る能力の処理中に公開の抽選が無いことを確かめ、席ごとに出来事の総数と能力の開始・終了の並びを照合する。
//! - 同じ seed をもう一度プレイすると、同じ行動と同じ最終状態になる。
//!   2回目も手数の上限は守るが、各手の検査は繰り返さない。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use cardsim_belief::{
    ApproxKind, ChoiceKind, GenerateError, Generator, Hypothesis, KnownList, PlayerKnowledge,
};
use cardsim_core::state::{LeaderArea, MAX_BOARD, MAX_HAND, MAX_PP, Unit};
use cardsim_core::{
    ACTION_SPACE, AbilityHome, Action, Activation, CardDb, CardId, CardKind, Class, Game,
    InstanceId, KeywordChange, Keywords, LeaderMarkChange, LeaderMarks, Moment, Pending, Phase,
    Rng, Seat, SeatSet, SigilKind, StatsChange, Timed,
};
use cardsim_encode::Encoder;
use cardsim_eumenides::{Agent, GreedyAgent, MctsAgent, MctsConfig, RandomAgent};

use crate::dealing::check_dealt;

pub const DECK_SIZE: usize = 40;
pub const MAX_COPIES: usize = 3;

/// スクリプトのあるカードを持つクラス。
pub const CLASSES: [Class; 7] = [
    Class::Sword,
    Class::Dragon,
    Class::Forest,
    Class::Portal,
    Class::Haven,
    Class::Abyss,
    Class::Rune,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Random,
    Greedy,
    /// 小さい反復のMCTS。
    Mcts,
}

#[derive(Clone, Debug)]
pub struct FuzzOptions {
    pub max_steps: usize,
    /// 各手の後に合法手の一覧に無い行動IDすべてで `step` を試す。
    pub check_illegal: bool,
    /// 各ゲームを2回プレイして行動と最終状態を比べる。2回目は手を選んで盤面を進めるだけ。
    pub check_replay: bool,
    /// 本当の経歴をたどらせる局面。
    pub follow: Follow,
}

/// 本当の経歴をたどらせる局面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    Never,
    /// 乱数シードと手数の和が8の倍数になる手だけ。
    Thinned,
    /// 毎手。
    Every,
}

/// 本当の経歴をたどった結果の集計。
#[derive(Clone, Debug, Default)]
pub struct FollowStats {
    /// たどらせた局面。観測者の席ごとに数える。
    pub positions: usize,
    /// 推測が本当の値と違った所。
    pub approximated: BTreeMap<ApproxKind, usize>,
    /// 本当の選択の見込みが下限まで上げられた所。
    pub floored: BTreeMap<ChoiceKind, usize>,
    /// 本当の経歴をたどる途中で、推測を外してもどの選択肢でも条件を満たせなかった回数。
    pub unplaceable: BTreeMap<ChoiceKind, usize>,
}

impl FollowStats {
    pub fn add(&mut self, other: &Self) {
        self.positions += other.positions;
        for (&kind, &n) in &other.approximated {
            *self.approximated.entry(kind).or_default() += n;
        }
        for (&kind, &n) in &other.floored {
            *self.floored.entry(kind).or_default() += n;
        }
        for (&kind, &n) in &other.unplaceable {
            *self.unplaceable.entry(kind).or_default() += n;
        }
    }
}

/// 知識からの候補生成の集計。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CandidateStats {
    /// 作ろうとした数。観測者の席ごとに数える。
    pub attempted: usize,
    /// そのうち、上限に届いて作れなかった数。
    pub limits: usize,
}

impl CandidateStats {
    pub fn add(&mut self, other: &Self) {
        self.attempted += other.attempted;
        self.limits += other.limits;
    }
}

impl Default for FuzzOptions {
    fn default() -> Self {
        Self {
            max_steps: 5000,
            check_illegal: true,
            check_replay: true,
            follow: Follow::Thinned,
        }
    }
}

/// `class` とニュートラルの、スクリプトがありデッキに入れられるカード。並びは昇順。
///
/// 親から作る形（【結晶】のアミュレット・【アクセラレート】のスペル）は親の `alt_forms` に載る。
/// デッキには親だけを入れ、形は `Game::played_form` が親からプレイする。
pub fn card_pool(db: &CardDb, class: Class) -> Vec<CardId> {
    let alt_forms: HashSet<CardId> = db
        .iter()
        .flat_map(|def| def.alt_forms.iter().copied())
        .collect();
    let mut pool: Vec<CardId> = cardsim_cards::scripted()
        .into_iter()
        .filter(|&id| db.contains(id))
        .filter(|&id| !id.is_token_set() && db.get(id).kind != CardKind::Crest)
        .filter(|&id| !alt_forms.contains(&id))
        .filter(|&id| matches!(db.get(id).class, c if c == class || c == Class::Neutral))
        .collect();
    pool.sort();
    pool.dedup();
    pool
}

/// `random_deck` が `--set` で指定した弾のカードを引く重み（ほかのカードの `n` 倍）。
pub const SET_WEIGHT: usize = 8;

/// `pool` のうち `favored` に入るカードの重みを `weight` 倍にする。並びは元の順で、入力は変えない。
///
/// `random_deck` は元を一様に引くので、重みは同じIDを並べて表す。
pub fn weight_pool(pool: &[CardId], favored: &BTreeSet<CardId>, weight: usize) -> Vec<CardId> {
    let weight = weight.max(1);
    let mut weighted = Vec::with_capacity(pool.len() * weight);
    for &id in pool {
        let copies = if favored.contains(&id) { weight } else { 1 };
        for _ in 0..copies {
            weighted.push(id);
        }
    }
    weighted
}

/// `pool` から作る40枚のデッキ。同じカードIDのカードは3枚まで [rule:deck.size]。
pub fn random_deck(_db: &CardDb, pool: &[CardId], rng: &mut Rng) -> Vec<CardId> {
    let distinct: std::collections::HashSet<CardId> = pool.iter().copied().collect();
    assert!(
        distinct.len() * MAX_COPIES >= DECK_SIZE,
        "card pool too small for a deck ({} cards)",
        distinct.len()
    );
    let mut copies: HashMap<CardId, usize> = HashMap::new();
    let mut deck = Vec::with_capacity(DECK_SIZE);
    while deck.len() < DECK_SIZE {
        let id = pool[rng.below(pool.len())];
        let n = copies.entry(id).or_default();
        if *n < MAX_COPIES {
            *n += 1;
            deck.push(id);
        }
    }
    deck
}

/// fuzz の1ゲーム。クラス・デッキ・`Agent` はすべて `seed` から決まる。
#[derive(Clone, Debug)]
pub struct Setup {
    pub seed: u64,
    pub classes: [Class; 2],
    pub decks: [Vec<CardId>; 2],
    pub policies: [Policy; 2],
}

impl Setup {
    pub fn from_seed(db: &CardDb, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xF022_F022);
        let classes = [0, 1].map(|_| CLASSES[rng.below(CLASSES.len())]);
        let decks = classes.map(|c| random_deck(db, &card_pool(db, c), &mut rng));
        let policies = [0, 1].map(|_| {
            if rng.below(2) == 0 {
                Policy::Random
            } else {
                Policy::Greedy
            }
        });
        Self {
            seed,
            classes,
            decks,
            policies,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub seed: u64,
    pub step: usize,
    pub message: String,
    /// 失敗するまでの最後の行動。古い順。
    pub recent: Vec<Action>,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "seed {} step {}: {} (last actions: {:?})",
            self.seed, self.step, self.message, self.recent
        )
    }
}

/// 選択を伴う行動の経過をまとめ、確定後に検査する。終局の手は `finish` で検査する。
#[derive(Default)]
pub struct MomentBoundary {
    pending: Option<(Game, Vec<Moment>)>,
}

impl MomentBoundary {
    pub fn new() -> Self {
        Self::default()
    }

    /// 検査を待つ区切りがあるか。
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// 手の前後の盤面とその手の経過を受け取る。選択が続くか終局したなら検査を保留し、それ以外ではここで検査する。
    /// 能力の段は1手の中で閉じるので、対応する始まりと終わりは保留せずに確かめる。
    pub fn push(
        &mut self,
        db: &CardDb,
        step_before: Game,
        after: &Game,
        moments: Vec<Moment>,
    ) -> Result<(), String> {
        check_sections(&moments)?;
        let (before, mut collected) = self
            .pending
            .take()
            .unwrap_or_else(|| (step_before, Vec::new()));
        collected.extend(moments);
        if matches!(after.phase, Phase::Choosing(_)) || after.is_over() {
            self.pending = Some((before, collected));
            Ok(())
        } else {
            check_moments(&before, after, &collected)?;
            check_rebuild(db, &before, after, &collected)
        }
    }

    /// ループの後に残った区切りを検査する。
    pub fn finish(&mut self, db: &CardDb, after: &Game) -> Result<(), String> {
        match self.pending.take() {
            Some((before, moments)) => {
                check_moments(&before, after, &moments)?;
                check_rebuild(db, &before, after, &moments)
            }
            None => Ok(()),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub steps: usize,
    pub turns: u32,
    /// たどり直しの不変条件を確かめた回数（行動の後の盤面ごとに1回）。
    pub replay_checks: usize,
    /// 記録に積まれた出来事の数（最後の盤面）。
    pub events: usize,
    /// 本当の経歴をたどらせた数。
    pub follow: FollowStats,
    pub candidates: CandidateStats,
}

fn agent(policy: Policy, seed: u64) -> Box<dyn Agent> {
    match policy {
        Policy::Random => Box::new(RandomAgent::new(seed)),
        Policy::Greedy => Box::new(GreedyAgent::new(seed)),
        Policy::Mcts => Box::new(MctsAgent::new(
            seed,
            MctsConfig {
                candidates: 2,
                iterations: 8,
                ..MctsConfig::default()
            },
        )),
    }
}

impl Setup {
    /// `from_seed` と同じクラスとデッキで、両者がMCTSの1ゲーム。
    pub fn mcts_from_seed(db: &CardDb, seed: u64) -> Self {
        Self {
            policies: [Policy::Mcts; 2],
            ..Self::from_seed(db, seed)
        }
    }
}

/// 対局の番号 `0..games` を `workers` 本のスレッドに配り、スレッドごとの集計を返す。
///
/// 空いたスレッドが次の番号を1つずつ取る。1局が長引いてもほかのスレッドで残りの対局を進められる。
/// 番号の割り当ては実行ごとに変わりうるので、`play` の集計結果をどの順に足しても同じ値になるようにする。
pub fn deal_games<T: Default + Send>(
    games: u64,
    workers: u64,
    play: impl Fn(&mut T, u64) + Sync,
) -> Vec<T> {
    let next = AtomicU64::new(0);
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut totals = T::default();
                    loop {
                        let game = next.fetch_add(1, Ordering::Relaxed);
                        if game >= games {
                            return totals;
                        }
                        play(&mut totals, game);
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker"))
            .collect()
    })
}

/// 候補と真の盤面の数値化を比べる `Encoder` と出力先の `Vec` を対局間で使い回す。
pub struct ObservationCheck {
    encoder: Encoder,
    truth_floats: Vec<f32>,
    truth_cards: Vec<i32>,
    candidate_floats: Vec<f32>,
    candidate_cards: Vec<i32>,
}

impl ObservationCheck {
    pub fn new(db: &CardDb) -> Self {
        let encoder = Encoder::new(db);
        let spec = encoder.spec();
        Self {
            truth_floats: vec![0.0; spec.float_len],
            truth_cards: vec![0; spec.card_slots],
            candidate_floats: vec![0.0; spec.float_len],
            candidate_cards: vec![0; spec.card_slots],
            encoder,
        }
    }
}

/// [`run`]。エンジン内の panic や `Agent` の失敗も失敗として返す。
pub fn run_catching(
    db: &CardDb,
    setup: &Setup,
    opts: &FuzzOptions,
    check: &mut ObservationCheck,
) -> Result<Summary, Failure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(db, setup, opts, check)))
        .unwrap_or_else(|e| {
            let message = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| {
                    e.downcast_ref::<&str>()
                        .map(std::string::ToString::to_string)
                })
                .unwrap_or_default();
            Err(Failure {
                seed: setup.seed,
                step: 0,
                message: format!("panic: {message}"),
                recent: Vec::new(),
            })
        })
}

/// 1ゲームをプレイし、各手の後に不変条件を確かめる。
pub fn run(
    db: &CardDb,
    setup: &Setup,
    opts: &FuzzOptions,
    check: &mut ObservationCheck,
) -> Result<Summary, Failure> {
    run_with(db, setup, opts, &|policy, seed| agent(policy, seed), check)
}

fn run_with(
    db: &CardDb,
    setup: &Setup,
    opts: &FuzzOptions,
    make_agent: &impl Fn(Policy, u64) -> Box<dyn Agent>,
    check: &mut ObservationCheck,
) -> Result<Summary, Failure> {
    let mut candidates = CandidateStats::default();
    let (game, actions, checked, follow) =
        play_checked(db, setup, opts, &mut candidates, make_agent, check)?;
    if opts.check_replay {
        let (again, actions_again) = play_again(db, setup, opts.max_steps, make_agent)?;
        if actions != actions_again || game != again {
            let step = actions
                .iter()
                .zip(&actions_again)
                .position(|(a, b)| a != b)
                .unwrap_or(actions.len().min(actions_again.len()));
            return Err(Failure {
                seed: setup.seed,
                step,
                message: "replay with the same seeds differs".into(),
                recent: actions[step.saturating_sub(10)..step.min(actions.len())].to_vec(),
            });
        }
    }
    check_dealt(db, &setup.decks, setup.seed, &actions, &game).map_err(|message| Failure {
        seed: setup.seed,
        step: actions.len(),
        message,
        recent: actions[actions.len().saturating_sub(10)..].to_vec(),
    })?;
    Ok(Summary {
        steps: actions.len(),
        turns: game.turn,
        replay_checks: checked,
        events: game.trace().map_or(0, cardsim_core::Trace::len),
        follow,
        candidates,
    })
}

fn new_game(db: &CardDb, setup: &Setup) -> Result<Game, Failure> {
    Game::new(db, setup.decks.clone(), setup.seed).map_err(|e| Failure {
        seed: setup.seed,
        step: 0,
        message: format!("setup: {e:?}"),
        recent: Vec::new(),
    })
}

/// 1回目と比べるため、エージェントにもう一度手を選ばせ、手の並びと最終状態を返す。
/// 合法手の形・盤面の不変条件・経過の検査や、経過のたどり直しと盤面の組み立ては省く。
fn play_again(
    db: &CardDb,
    setup: &Setup,
    max_steps: usize,
    make_agent: &impl Fn(Policy, u64) -> Box<dyn Agent>,
) -> Result<(Game, Vec<Action>), Failure> {
    let mut game = new_game(db, setup)?;
    let mut agents = [0u64, 1].map(|i| make_agent(setup.policies[i as usize], setup.seed * 2 + i));
    let mut actions: Vec<Action> = Vec::new();
    let fail = |actions: &[Action], message: String| Failure {
        seed: setup.seed,
        step: actions.len(),
        message,
        recent: actions[actions.len().saturating_sub(10)..].to_vec(),
    };
    while !game.is_over() {
        if actions.len() >= max_steps {
            return Err(fail(&actions, "game does not end".into()));
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let a = agents[seat.index()].act(db, &game);
        game.step(db, a)
            .map_err(|e| fail(&actions, format!("{a:?} rejected: {e:?}")))?;
        actions.push(a);
    }
    Ok((game, actions))
}

fn play_checked(
    db: &CardDb,
    setup: &Setup,
    opts: &FuzzOptions,
    candidates: &mut CandidateStats,
    make_agent: &impl Fn(Policy, u64) -> Box<dyn Agent>,
    check: &mut ObservationCheck,
) -> Result<(Game, Vec<Action>, usize, FollowStats), Failure> {
    let mut game = new_game(db, setup)?;
    // 記録の当て先が真の当て先と一致するかを、毎手（release でも）確かめる。
    game.set_trace_verification(true);
    let deck_sizes = setup.decks.each_ref().map(Vec::len);
    let mut agents = [0u64, 1].map(|i| make_agent(setup.policies[i as usize], setup.seed * 2 + i));
    let mut actions: Vec<Action> = Vec::new();
    let fail = |actions: &[Action], message: String| Failure {
        seed: setup.seed,
        step: actions.len(),
        message,
        recent: actions[actions.len().saturating_sub(10)..].to_vec(),
    };
    check_state(db, &game, deck_sizes).map_err(|m| fail(&actions, m))?;
    let mut checked = 0;
    let mut follow = FollowStats::default();
    let followed = |salt: u64| match opts.follow {
        Follow::Never => false,
        Follow::Thinned => salt.is_multiple_of(8),
        Follow::Every => true,
    };
    let salt = setup.seed;
    check_trace(
        db,
        &game,
        deck_sizes,
        salt,
        followed(salt).then_some(&mut follow),
        candidates,
        check,
    )
    .map_err(|m| fail(&actions, m))?;
    checked += 1;
    // 経過は1手ごとではなく、選択が確定する区切りで前後を比べる。
    let mut boundary = MomentBoundary::new();
    // 選択中は各手の公開情報を宣言直前の盤面と比べる。
    let mut choosing_before: Option<Game> = None;
    while !game.is_over() {
        if actions.len() >= opts.max_steps {
            return Err(fail(&actions, "game does not end".into()));
        }
        let legal = game.legal_actions(db);
        check_legal(&legal).map_err(|m| fail(&actions, m))?;
        check_is_legal(&legal, |a| game.is_legal(db, a)).map_err(|m| fail(&actions, m))?;
        if opts.check_illegal {
            check_illegal(db, &game, &legal).map_err(|m| fail(&actions, m))?;
        }
        let seat = game.deciding_seat().expect("the game is not over");
        let a = agents[seat.index()].act(db, &game);
        if !legal.contains(&a) {
            return Err(fail(&actions, format!("agent picked unlisted {a:?}")));
        }
        actions.push(a);
        let step_before = game.clone();
        let moments = game
            .step_recording(db, a)
            .map_err(|e| fail(&actions, format!("{a:?} rejected: {e:?}")))?;
        boundary
            .push(db, step_before.clone(), &game, moments)
            .map_err(|m| fail(&actions, m))?;
        if matches!(game.phase, Phase::Choosing(_)) {
            let before = choosing_before.get_or_insert_with(|| step_before.clone());
            check_choosing_opponent_view(before, &game).map_err(|m| fail(&actions, m))?;
        } else {
            choosing_before = None;
        }
        check_state(db, &game, deck_sizes).map_err(|m| fail(&actions, m))?;
        let salt = setup.seed + actions.len() as u64;
        check_trace(
            db,
            &game,
            deck_sizes,
            salt,
            followed(salt).then_some(&mut follow),
            candidates,
            check,
        )
        .map_err(|m| fail(&actions, m))?;
        checked += 1;
    }
    boundary.finish(db, &game).map_err(|m| fail(&actions, m))?;
    let legal = game.legal_actions(db);
    check_is_legal(&legal, |a| game.is_legal(db, a)).map_err(|m| fail(&actions, m))?;
    Ok((game, actions, checked, follow))
}

/// 相手に見える値が選択中も宣言直前の値と一致するかを確かめる。
/// 比較先には `Ledger` を適用せず、宣言直前の盤面を直接参照する。
fn check_choosing_opponent_view(before: &Game, now: &Game) -> Result<(), String> {
    let Phase::Choosing(chooser) = now.phase else {
        return Ok(());
    };
    let seen = now.as_seen_by_opponent_during_choosing();
    for seat in [Seat::First, Seat::Second] {
        let view = seen.player(seat);
        let original = before.player(seat);
        let mismatched = if view.pp != original.pp {
            Some(format!("pp {} != {}", view.pp, original.pp))
        } else if view.extra_pp != original.extra_pp {
            Some(format!(
                "extra_pp {} != {}",
                view.extra_pp, original.extra_pp
            ))
        } else if view.extra_pp_armed != original.extra_pp_armed {
            Some(format!(
                "extra_pp_armed {} != {}",
                view.extra_pp_armed, original.extra_pp_armed
            ))
        } else if view.ep != original.ep {
            Some(format!("ep {} != {}", view.ep, original.ep))
        } else if view.sep != original.sep {
            Some(format!("sep {} != {}", view.sep, original.sep))
        } else if view.combo != original.combo {
            Some(format!("combo {} != {}", view.combo, original.combo))
        } else if view.hand.len() != original.hand.len() {
            Some(format!(
                "hand length {} != {}",
                view.hand.len(),
                original.hand.len()
            ))
        } else if view.board != original.board {
            Some(format!("board {:?} != {:?}", view.board, original.board))
        } else if view.life != original.life {
            Some(format!("life {} != {}", view.life, original.life))
        } else if view.max_life != original.max_life {
            Some(format!(
                "max_life {} != {}",
                view.max_life, original.max_life
            ))
        } else if view.leader_area != original.leader_area {
            Some(format!(
                "leader area {:?} != {:?}",
                view.leader_area, original.leader_area
            ))
        } else if view.max_pp != original.max_pp {
            Some(format!("max_pp {} != {}", view.max_pp, original.max_pp))
        } else if view.cemetery != original.cemetery {
            Some(format!(
                "cemetery {} != {}",
                view.cemetery, original.cemetery
            ))
        } else if view.tally != original.tally {
            Some(format!("tally {:?} != {:?}", view.tally, original.tally))
        } else if view.evolved_this_turn != original.evolved_this_turn {
            Some(format!(
                "evolved_this_turn {} != {}",
                view.evolved_this_turn, original.evolved_this_turn
            ))
        } else if (
            view.leader_marks,
            view.leader_damage_taken_bonus,
            view.deck_bottom,
        ) != (
            original.leader_marks,
            original.leader_damage_taken_bonus,
            original.deck_bottom,
        ) {
            Some(format!(
                "leader effects ({:?}, {}, {:?}) != ({:?}, {}, {:?})",
                view.leader_marks,
                view.leader_damage_taken_bonus,
                view.deck_bottom,
                original.leader_marks,
                original.leader_damage_taken_bonus,
                original.deck_bottom
            ))
        } else {
            None
        };
        if let Some(detail) = mismatched {
            return Err(format!(
                "{seat:?}: the opponent view while {chooser:?} is choosing differs from before the declaration: {detail}"
            ));
        }
    }
    Ok(())
}

/// 隠れた領域の記録の不変条件。
/// 真の値で Trace をたどり直した各プレイヤーの手札（並び・ID・CardId・ReserveState）とデッキ（IDの集まりと各カードの CardId・ReserveState）が、実際の盤面と一致する。
fn check_trace(
    db: &CardDb,
    game: &Game,
    deck_sizes: [usize; 2],
    salt: u64,
    follow: Option<&mut FollowStats>,
    candidates: &mut CandidateStats,
    check: &mut ObservationCheck,
) -> Result<(), String> {
    let Some(trace) = game.trace() else {
        return Ok(());
    };

    let mut reserves =
        cardsim_belief::replay_truth(db, trace).map_err(|e| format!("replay: {e}"))?;
    if let (Phase::Choosing(seat), Some(pending)) = (game.phase, &game.pending) {
        pending
            .enactment()
            .apply_to_hand(&mut reserves[seat.index()].hand);
    }
    for seat in [Seat::First, Seat::Second] {
        let actual = game.player(seat);
        let replayed = &reserves[seat.index()];
        if replayed.hand != actual.hand {
            return Err(format!(
                "{seat:?}: the replayed hand differs{}",
                describe_difference(&actual.hand, &replayed.hand)
            ));
        }
        let mut actual_deck = actual.deck.cards().to_vec();
        actual_deck.sort_by_key(|h| h.id.0);
        let mut replayed_deck = replayed.deck.clone();
        replayed_deck.sort_by_key(|h| h.id.0);
        if replayed_deck != actual_deck {
            return Err(format!(
                "{seat:?}: the replayed deck differs{}",
                describe_difference(&actual_deck, &replayed_deck)
            ));
        }
    }
    check_assembly(db, game, deck_sizes, salt, follow, candidates, check)
}

/// 組み立ての往復：観測者に見える盤面と、観測者と相手の真の隠れた値から組み立てた `Game` が、真の `Game` と等しい（乱数の状態を除く）。
/// 山札は順の無い集まりで、`Game` の等値比較はその並びによらない [rule:deck.hidden-order]。
/// 公開の盤面に入れ忘れた欄がここで落ちる。
fn check_assembly(
    db: &CardDb,
    game: &Game,
    deck_sizes: [usize; 2],
    salt: u64,
    mut follow: Option<&mut FollowStats>,
    candidates: &mut CandidateStats,
    check: &mut ObservationCheck,
) -> Result<(), String> {
    use cardsim_belief::{KnowledgeError, OpponentHidden};
    for seat in [Seat::First, Seat::Second] {
        for unit in &game.player(seat).board {
            if usize::from(unit.hand_granted) > unit.granted.len() {
                return Err(format!(
                    "unit {:?} has {} hand texts among {} texts",
                    unit.id,
                    unit.hand_granted,
                    unit.granted.len()
                ));
            }
        }
    }
    let actor = game.deciding_seat();
    for seat in [Seat::First, Seat::Second] {
        let knowledge = match PlayerKnowledge::observe(game, seat) {
            Ok(knowledge) => knowledge,
            // 手番のプレイヤーの決定点では、いつも作れる。
            Err(e) if actor == Some(seat) => {
                return Err(format!("{seat:?}: observe at its own decision point: {e}"));
            }
            // 能力を解決している途中は観測の境界ではない。
            Err(KnowledgeError::Busy) => continue,
            Err(e) => return Err(format!("{seat:?}: observe: {e}")),
        };
        // 真の仮説は、検査で1つも落ちない。落ちたら検査器の誤り。
        let truth = Hypothesis::from_truth(game, seat).expect("a sealed game");
        let report = cardsim_belief::check(db, &knowledge, &truth);
        if let Some(failure) = report.failures.first() {
            return Err(format!(
                "{seat:?}: the true hypothesis fails the check {:?} at event {}",
                failure.kind, failure.at
            ));
        }
        // 知識だけから作った候補は、公開の盤面と観測者本人の手札・デッキが知識と一致し、相手の手札とデッキの枚数も合う。
        let generator = Generator::new(db, &knowledge);
        if let Some(stats) = follow.as_deref_mut() {
            follow_truth(&generator, &truth, stats).map_err(|m| format!("{seat:?}: {m}"))?;
        }
        let prior = KnownList::new(truth.opponent_deck.clone());
        candidates.attempted += 1;
        match generator.generate(&prior, u64::from(game.turn)) {
            Ok(candidate) => {
                check_candidate(
                    db,
                    game,
                    &knowledge,
                    candidate.game,
                    deck_sizes,
                    salt,
                    check,
                )
                .map_err(|m| format!("{seat:?}: {m}"))?;
            }
            Err(GenerateError::LimitReached) => candidates.limits += 1,
            // 真のリストを事前分布にしたとき、事前分布は見えたカードを含められる。
            Err(e) => return Err(format!("{seat:?}: generate: {e}")),
        }
        // 相手が選択中なら、宣言直前の公開情報を重ねた盤面を組み立ての比較先にする。
        // プレイしたカードの元の位置は観測者には分からないので、そのカードは手札に戻さない [fact:hand.position]。
        let mut truth = if matches!(game.phase, Phase::Choosing(s) if s != seat) {
            game.as_seen_by_opponent_during_choosing()
        } else {
            game.clone()
        };
        let hidden = OpponentHidden::from_truth(&truth, seat);
        let mut assembled = knowledge
            .board()
            .assemble(seat, knowledge.own(), &hidden, 0);
        let own = &mut truth.players[seat.index()];
        own.banished.sort_unstable();
        truth.detach_with_seed(0);
        assembled.detach_with_seed(0);
        if assembled != truth {
            return Err(format!(
                "{seat:?}: the assembled board differs from the true board"
            ));
        }
        if assembled.state_hash() != truth.state_hash() {
            return Err(format!("{seat:?}: the assembled state hash differs"));
        }
    }
    Ok(())
}

/// 知識から作った候補の盤面を、観測者の知識と真の盤面に照らす。
fn check_candidate(
    db: &CardDb,
    game: &Game,
    knowledge: &PlayerKnowledge,
    candidate: Game,
    deck_sizes: [usize; 2],
    salt: u64,
    check: &mut ObservationCheck,
) -> Result<(), String> {
    let seat = knowledge.seat();
    let (board, own) = cardsim_belief::PublicBoard::from_game(&candidate, seat);
    if &board != knowledge.board() || &own != knowledge.own() {
        return Err("the candidate differs from the knowledge in the public board".into());
    }
    // 候補の数値化は、真の盤面の数値化と全欄で等しい。
    let ObservationCheck {
        encoder,
        truth_floats,
        truth_cards,
        candidate_floats,
        candidate_cards,
    } = check;
    encoder.encode_into(db, game, seat, truth_floats, truth_cards);
    encoder.encode_into(db, &candidate, seat, candidate_floats, candidate_cards);
    if truth_cards != candidate_cards {
        let index = truth_cards
            .iter()
            .zip(candidate_cards.iter())
            .position(|(truth, candidate)| truth != candidate)
            .expect("the card slots differ");
        return Err(format!(
            "the candidate's card slot {index} is {} but the true board's is {}",
            candidate_cards[index], truth_cards[index]
        ));
    }
    if truth_floats != candidate_floats {
        let index = truth_floats
            .iter()
            .zip(candidate_floats.iter())
            .position(|(truth, candidate)| truth != candidate)
            .expect("the observations differ");
        return Err(format!(
            "the candidate's observation feature {index} is {} but the true board's is {}",
            candidate_floats[index], truth_floats[index]
        ));
    }
    // 手番のプレイヤーの決定点では、候補の合法手が真の盤面の合法手と順まで一致する。
    if game.deciding_seat() == Some(seat) {
        let (truth_legal, candidate_legal) = (game.legal_actions(db), candidate.legal_actions(db));
        if truth_legal != candidate_legal {
            return Err(format!(
                "the candidate's legal actions differ from the true board's: \
                 true {truth_legal:?}, candidate {candidate_legal:?}"
            ));
        }
    }
    // 候補の枚数の勘定は、ルールの fuzz と同じ。
    check_state(db, &candidate, deck_sizes)
        .map_err(|m| format!("the candidate breaks an invariant: {m}"))?;
    // 候補を動かす検査：局と手数を8手に1回に間引き、候補から合法手をランダムに選んで終局か60手まで進める。
    // 毎手、ルールの fuzz の不変条件を確かめる。
    if salt.is_multiple_of(8) {
        play_candidate(db, candidate, deck_sizes, salt)
            .map_err(|m| format!("playing a candidate: {m}"))?;
    }
    Ok(())
}

/// 候補を作る手順で本当の経歴をたどれるか確かめる。
fn follow_truth(
    generator: &Generator<'_>,
    truth: &Hypothesis,
    stats: &mut FollowStats,
) -> Result<(), String> {
    let followed = generator.follow(truth);
    stats.positions += 1;
    if let Some(shut_out) = followed.shut_out {
        return Err(format!("the true history is shut out at {shut_out}"));
    }
    for approximation in followed.approximated {
        *stats.approximated.entry(approximation.kind).or_default() += 1;
    }
    for (choice, _) in followed.unplaceable {
        *stats.unplaceable.entry(choice).or_default() += 1;
    }
    for (choice, _) in followed.floored {
        *stats.floored.entry(choice).or_default() += 1;
    }
    Ok(())
}

/// 候補の `Game` を、合法手のランダムな手で終局か60手まで進める。
fn play_candidate(
    db: &CardDb,
    mut game: Game,
    deck_sizes: [usize; 2],
    salt: u64,
) -> Result<(), String> {
    let mut rng = Rng::new(salt ^ 0xCAFE_F00D);
    for step in 0..60 {
        if game.is_over() {
            break;
        }
        let legal = game.legal_actions(db);
        if legal.is_empty() {
            return Err(format!("step {step}: no legal action"));
        }
        check_is_legal(&legal, |a| game.is_legal(db, a))
            .map_err(|m| format!("step {step}: {m}"))?;
        let action = legal[rng.below(legal.len())];
        game.step(db, action)
            .map_err(|e| format!("step {step}: {action:?} rejected: {e:?}"))?;
        check_state(db, &game, deck_sizes).map_err(|m| format!("step {step}: {m}"))?;
    }
    check_is_legal(&game.legal_actions(db), |a| game.is_legal(db, a))
        .map_err(|m| format!("the last board: {m}"))
}

/// 手札かデッキの違い。並び・ID・`CardId` が同じで状態だけが違うときは、その状態も出す。
fn describe_difference(
    actual: &[cardsim_core::ReserveCard],
    replayed: &[cardsim_core::ReserveCard],
) -> String {
    let ids = |cards: &[cardsim_core::ReserveCard]| {
        cards.iter().map(|h| (h.id, h.card())).collect::<Vec<_>>()
    };
    let mut out = format!(
        "\n  actual:   {:?}\n  replayed: {:?}",
        ids(actual),
        ids(replayed)
    );
    for (a, b) in actual.iter().zip(replayed) {
        if a != b && a.id == b.id && a.card() == b.card() {
            out.push_str(&format!(
                "\n  {:?} state: actual {:?}, replayed {:?}",
                a.id,
                a.state(),
                b.state()
            ));
        }
    }
    out
}

/// 経過の漏れの検査。
/// 期待値は出来事からではなく、手の前後の真の盤面から作る。
///
/// - 各 `Moment` の盤面は、直前の盤面（最初は `before`）から、その出来事の分だけ変わっている。
/// - `after` にあって `before` に無いユニットのIDは、`Entered` か `Transformed` の新しい個体にある。
/// - `before` にあって `after` に無いIDは、`Destroyed`・`Banished`・`ReturnedToHand`・`SentToCemetery`・`Transformed` の元の個体にある。
/// - `Destroyed`・`Banished`・`ReturnedToHand`・`SentToCemetery` の `seat` は、直前の盤面でその個体がいた側。
/// - リーダーの体力の差は、`LeaderDamaged`・`LeaderHealed`・`LeaderLifeSet` から計算した値と等しい。
/// - 手札の枚数の差は、手札を増減させる出来事の合計と等しい。
/// - 墓場の数の差は、墓場へカードを送る出来事と「墓場を+n」・【ネクロマンス】の合計と等しい。
///   墓場へ送る出来事は、破壊・捨てる・スペルのプレイと、手札に戻す・引く・手札に加える・コピーでのあふれ。
/// - 消滅した枚数は、場・手札・デッキから消滅したカード、【融合】の素材、場に現れてすぐ消滅したカードの合計と等しい。
/// - 出来事ごとにデッキの枚数の変化がその出来事と矛盾しない。最後の出来事の後は枚数が変わらない。
/// - 持ち主だけが知る経過は、能力の始まりと終わりだけ。
/// - 進化していなかったユニットが `after` で進化していれば、`Evolved` がある。
/// - 手の前後で同じIDのユニットの攻撃力・体力・キーワードか、カウントダウンが違えば、そのIDの出来事がある。
///   クレストの集まりが違えば、獲得か喪失の出来事がある。
/// - 段の先頭以外では、直前の経過も同じ種類の段に属する。
///   同じ段で同じ個体が2回ダメージを受けることはない。能力の始まりと終わりはどの段にも入らない。
///   場を離れる経過は、必ず `Leave` の段に入る。
pub fn check_moments(before: &Game, after: &Game, moments: &[Moment]) -> Result<(), String> {
    use cardsim_core::{Evolution, ViewEvent};

    check_stages(moments)?;

    // 出来事ごとの盤面。直前の盤面と積んだ盤面を1つずつ比べる。
    let mut previous = before;
    for (index, moment) in moments.iter().enumerate() {
        check_moment_board(previous, &moment.game, moment.event)
            .map_err(|message| format!("moment {index}: {message}"))?;
        check_deck_count(previous, &moment.game, Some(moment.event))
            .map_err(|message| format!("moment {index}: {message}"))?;
        // 手札で働く能力の解決中に、両者に見えるはずの変化を隠していないか確かめる。
        if moment.known_to != SeatSet::ALL
            && !matches!(
                moment.event,
                ViewEvent::AbilityFired { .. }
                    | ViewEvent::DirectAbilityStarted { .. }
                    | ViewEvent::AbilityEnded { .. }
            )
        {
            return Err(format!(
                "moment {index}: {:?} is known to one seat alone",
                moment.event
            ));
        }
        previous = &moment.game;
    }
    check_deck_count(previous, after, None)
        .map_err(|message| format!("after the last moment: {message}"))?;

    // 複数のユニットに違反があっても毎回同じユニットを報告するため、IDの昇順にたどる。
    let board_ids = |game: &Game| -> BTreeSet<InstanceId> {
        game.players
            .iter()
            .flat_map(|p| p.board.iter().map(|u| u.id))
            .collect()
    };
    let before_ids = board_ids(before);
    let after_ids = board_ids(after);
    let mut arrived = HashSet::new();
    let mut left = HashSet::new();
    let mut evolved = HashSet::new();
    for moment in moments {
        match moment.event {
            ViewEvent::Entered { unit, .. } => {
                arrived.insert(unit);
            }
            ViewEvent::Transformed { from, to, .. } => {
                left.insert(from);
                arrived.insert(to);
            }
            ViewEvent::Destroyed { unit, .. }
            | ViewEvent::Banished { unit, .. }
            | ViewEvent::ReturnedToHand { unit, .. }
            | ViewEvent::SentToCemetery { unit, .. } => {
                left.insert(unit);
            }
            ViewEvent::Evolved { unit, .. } => {
                evolved.insert(unit);
            }
            _ => {}
        }
    }
    for &id in after_ids.difference(&before_ids) {
        if !arrived.contains(&id) {
            return Err(format!("unit {id:?} arrived without an Entered moment"));
        }
    }
    for &id in before_ids.difference(&after_ids) {
        if !left.contains(&id) {
            return Err(format!("unit {id:?} left the board without a moment"));
        }
    }

    // リーダーの体力：出来事を順に当てた値と、手の後の盤面を比べる。
    let mut life = [
        before.player(Seat::First).life,
        before.player(Seat::Second).life,
    ];
    // 手札の枚数：増減させる出来事の合計と、手の後の盤面を比べる。
    let hand = |game: &Game, seat: Seat| game.player(seat).hand.len() as i64;
    let mut hand_delta = [0i64, 0];
    // 墓場の数：カードを送る出来事と「墓場を+n」・【ネクロマンス】の合計と、手の後の盤面を比べる。
    let mut cemetery = [
        i64::from(before.player(Seat::First).cemetery),
        i64::from(before.player(Seat::Second).cemetery),
    ];
    // 出来事から数えた消滅枚数と、手の前後での `banished` の増加分を比べる。
    let mut banished = [0usize, 0];
    for (at, moment) in moments.iter().enumerate() {
        // 能力の出来事が指す個体は、この手のどこかで場にあった公開の個体。
        if let ViewEvent::AbilityFired {
            source: Some(source),
            ..
        }
        | ViewEvent::DirectAbilityStarted {
            source: Some(source),
            ..
        } = moment.event
            && !on_board_or_crest(before, source)
            && !moments[..=at]
                .iter()
                .any(|seen| on_board_or_crest(&seen.game, source))
        {
            return Err(format!("the ability of {source:?} names a hidden card"));
        }
        match moment.event {
            ViewEvent::LeaderDamaged { seat, amount } => life[seat.index()] -= amount,
            ViewEvent::LeaderHealed { seat, amount } => life[seat.index()] += amount,
            ViewEvent::LeaderLifeSet { seat, life: set } => life[seat.index()] = set,
            ViewEvent::Drawn { seat, .. } | ViewEvent::AddedToHand { seat, .. } => {
                hand_delta[seat.index()] += 1;
            }
            ViewEvent::ReturnedToHand { seat, .. } => {
                hand_delta[seat.index()] += 1;
            }
            ViewEvent::Played { seat, .. } => {
                hand_delta[seat.index()] -= 1;
            }
            ViewEvent::Discarded { seat, .. } => {
                hand_delta[seat.index()] -= 1;
                cemetery[seat.index()] += 1;
            }
            ViewEvent::Burned { seat, .. } => {
                cemetery[seat.index()] += 1;
            }
            ViewEvent::HandReduced { seat, count } => {
                hand_delta[seat.index()] -= count as i64;
            }
            ViewEvent::Fused {
                seat, materials, ..
            } => {
                hand_delta[seat.index()] -= materials as i64;
                banished[seat.index()] += materials;
            }
            // 手札からの消滅は、カードを公開せずに枚数だけを記録する [rule:leave.banish-hand-hidden]。
            ViewEvent::BanishedFromHand { seat, count } => {
                hand_delta[seat.index()] -= count as i64;
                banished[seat.index()] += count;
            }
            ViewEvent::Banished { seat, .. } | ViewEvent::Vanished { seat, .. } => {
                banished[seat.index()] += 1;
            }
            ViewEvent::DeckCountChanged { seat, amount } if amount < 0 => {
                banished[seat.index()] += amount.unsigned_abs() as usize;
            }
            ViewEvent::Destroyed { seat, .. } | ViewEvent::SentToCemetery { seat, .. } => {
                cemetery[seat.index()] += 1;
            }
            ViewEvent::PutInCemetery { seat, .. } => {
                cemetery[seat.index()] += 1;
            }
            ViewEvent::CemeteryChanged { seat, amount } => {
                cemetery[seat.index()] += i64::from(amount);
            }
            _ => {}
        }
    }
    for seat in [Seat::First, Seat::Second] {
        if after.player(seat).life != life[seat.index()] {
            return Err(format!(
                "{seat:?}: life {} after the step, the moments say {}",
                after.player(seat).life,
                life[seat.index()]
            ));
        }
        let expected = hand(before, seat) + hand_delta[seat.index()];
        if hand(after, seat) != expected {
            return Err(format!(
                "{seat:?}: {} cards in hand after the step, the moments say {expected}",
                hand(after, seat)
            ));
        }
        let grown = after.player(seat).banished.len() - before.player(seat).banished.len();
        if grown != banished[seat.index()] {
            return Err(format!(
                "{seat:?}: {grown} cards were banished in the step, the moments say {}",
                banished[seat.index()]
            ));
        }
        if i64::from(after.player(seat).cemetery) != cemetery[seat.index()] {
            return Err(format!(
                "{seat:?}: {} cards in the cemetery after the step, the moments say {}",
                after.player(seat).cemetery,
                cemetery[seat.index()]
            ));
        }
    }

    // 進化：手の前後でユニットのIDが同じまま進化したなら、進化の出来事がある。
    for seat in [Seat::First, Seat::Second] {
        for unit in &after.player(seat).board {
            if unit.evolution == Evolution::None || !before_ids.contains(&unit.id) {
                continue;
            }
            let was_none = before
                .find_unit(unit.id)
                .is_some_and(|(s, i)| before.player(s).board[i].evolution == Evolution::None);
            if was_none && !evolved.contains(&unit.id) {
                return Err(format!(
                    "unit {:?} evolved without an Evolved moment",
                    unit.id
                ));
            }
        }
    }

    // 手の前後で値の変わったユニットには、その値の出来事がある。
    for seat in [Seat::First, Seat::Second] {
        for unit in &after.player(seat).board {
            let Some((was_seat, at)) = before.find_unit(unit.id) else {
                continue;
            };
            let was = &before.player(was_seat).board[at];
            let changed = (was.atk, was.life, was.keywords) != (unit.atk, unit.life, unit.keywords);
            let has_event = moments.iter().any(|moment| match moment.event {
                ViewEvent::StatsChanged { unit: id, .. }
                | ViewEvent::KeywordsChanged { unit: id, .. }
                | ViewEvent::UnitDamaged { unit: id, .. }
                | ViewEvent::Evolved { unit: id, .. } => id == unit.id,
                _ => false,
            });
            if changed && !has_event {
                return Err(format!(
                    "unit {:?} changed its stats or keywords without a moment",
                    unit.id
                ));
            }
            if was.countdown != unit.countdown
                && !moments
                    .iter()
                    .any(|moment| matches!(moment.event, ViewEvent::CountdownChanged { unit: id, .. } if id == unit.id))
            {
                return Err(format!(
                    "unit {:?} changed its countdown without a moment",
                    unit.id
                ));
            }
            if was.sigils != unit.sigils
                && !moments
                    .iter()
                    .any(|moment| matches!(moment.event, ViewEvent::SigilsChanged { unit: id } if id == unit.id))
            {
                return Err(format!(
                    "unit {:?} changed its sigils without a moment",
                    unit.id
                ));
            }
        }
    }

    check_leader_marks(before, after, moments)?;

    // クレストの集まりが変わったなら、獲得か喪失の出来事がある。
    let crests = |game: &Game, seat: Seat| {
        let mut cards: Vec<CardId> = game
            .player(seat)
            .leader_area
            .crests
            .iter()
            .map(|c| c.card)
            .collect();
        cards.sort_unstable();
        cards
    };
    for seat in [Seat::First, Seat::Second] {
        if crests(before, seat) == crests(after, seat) {
            continue;
        }
        let has_event = moments.iter().any(|moment| {
            matches!(
                moment.event,
                ViewEvent::CrestGained { seat: s, .. } | ViewEvent::CrestLost { seat: s, .. }
                    if s == seat
            )
        });
        if !has_event {
            return Err(format!("{seat:?}: the crests changed without a moment"));
        }
    }

    // 信仰値が変わったなら、その信仰の最後の出来事が行動後の値を持つ。
    for seat in [Seat::First, Seat::Second] {
        for faith in &after.player(seat).leader_area.faiths {
            let was = before
                .player(seat)
                .leader_area
                .faiths
                .iter()
                .find(|f| f.source == faith.source)
                .map(|f| f.value);
            let last = moments.iter().rev().find_map(|moment| match moment.event {
                ViewEvent::FaithChanged {
                    seat: s,
                    faith: card,
                    value,
                } if s == seat && card == faith.source => Some(value),
                _ => None,
            });
            if was != Some(faith.value) && last != Some(faith.value) {
                return Err(format!(
                    "{seat:?}: the faith of {:?} is {}, the moments say {last:?}",
                    faith.source, faith.value
                ));
            }
        }
    }
    Ok(())
}

/// 手を指す前のリーダーの印と被ダメージの増加分に出来事を順に適用し、手を指した後の値と照合する。
fn check_leader_marks(before: &Game, after: &Game, moments: &[Moment]) -> Result<(), String> {
    use cardsim_core::ViewEvent;
    let held = |game: &Game, seat: Seat| {
        let p = game.player(seat);
        (
            p.leader_marks.current(LeaderMarks::NONE),
            u32::from(p.leader_damage_taken_bonus),
        )
    };
    let mut rebuilt = [held(before, Seat::First), held(before, Seat::Second)];
    for moment in moments {
        let ViewEvent::LeaderMarksChanged { seat, change } = moment.event else {
            continue;
        };
        let (marks, bonus) = &mut rebuilt[seat.index()];
        match change {
            LeaderMarkChange::Gained { marks: gained, .. } => *marks = marks.union(gained),
            LeaderMarkChange::DamageTakenPlus { amount } => *bonus += u32::from(amount),
            LeaderMarkChange::BarrierSpent => *marks = marks.without(LeaderMarks::BARRIER),
            LeaderMarkChange::Expired { marks: lost, .. } => *marks = marks.without(lost),
        }
    }
    for seat in [Seat::First, Seat::Second] {
        let actual = held(after, seat);
        if rebuilt[seat.index()] != actual {
            return Err(format!(
                "{seat:?}: the leader marks and damage bonus are {actual:?} after the step, \
                 the moments say {:?}",
                rebuilt[seat.index()]
            ));
        }
    }
    Ok(())
}

/// `first: true` の経過から始まり、`first: false` の経過が続く間を同じ段として検査する。
fn check_stages(moments: &[Moment]) -> Result<(), String> {
    use cardsim_core::{StageKind, ViewEvent};
    // 直前の経過が入っていた段の種類と、今の段でダメージを受けた個体。
    let mut previous = None;
    let mut damaged: Vec<InstanceId> = Vec::new();
    for (index, moment) in moments.iter().enumerate() {
        let leaves = matches!(
            moment.event,
            ViewEvent::Destroyed { .. }
                | ViewEvent::Banished { .. }
                | ViewEvent::ReturnedToHand { .. }
                | ViewEvent::SentToCemetery { .. }
        );
        if leaves
            && moment
                .stage
                .is_none_or(|stage| stage.kind != StageKind::Leave)
        {
            return Err(format!(
                "moment {index}: {:?} leaves the board outside a leave stage",
                moment.event
            ));
        }
        let Some(stage) = moment.stage else {
            previous = None;
            continue;
        };
        if stage.first {
            damaged.clear();
        } else if previous != Some(stage.kind) {
            return Err(format!(
                "moment {index}: {stage:?} continues no stage of its kind"
            ));
        }
        previous = Some(stage.kind);
        match moment.event {
            ViewEvent::UnitDamaged { unit, .. } => {
                if damaged.contains(&unit) {
                    return Err(format!(
                        "moment {index}: unit {unit:?} is damaged twice in one stage"
                    ));
                }
                damaged.push(unit);
            }
            ViewEvent::AbilityFired { .. }
            | ViewEvent::DirectAbilityStarted { .. }
            | ViewEvent::AbilityEnded { .. } => {
                return Err(format!(
                    "moment {index}: an ability starts or ends inside {stage:?}"
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// 能力の始まりと終わりが1手の中で対になり、席・カード・`known_to` が一致することを確かめる。
/// テキストの付与元は、その出来事を囲む最も内側の段のカードと一致する。
pub fn check_sections(moments: &[Moment]) -> Result<(), String> {
    use cardsim_core::ViewEvent;
    let mut open = Vec::new();
    for (index, moment) in moments.iter().enumerate() {
        match moment.event {
            ViewEvent::AbilityFired { seat, card, .. }
            | ViewEvent::DirectAbilityStarted { seat, card, .. } => {
                open.push((seat, card, moment.known_to));
            }
            ViewEvent::AbilityEnded { seat, card } => {
                let end = (seat, card, moment.known_to);
                let start = open.pop();
                if start != Some(end) {
                    return Err(format!(
                        "moment {index}: the ability ends as {end:?} but started as {start:?}"
                    ));
                }
            }
            ViewEvent::TextGranted { card, .. } => {
                let section = open.last().map(|&(_, card, _)| card);
                if section != Some(card) {
                    return Err(format!(
                        "moment {index}: {card:?} grants a text inside the ability of {section:?}"
                    ));
                }
            }
            _ => {}
        }
    }
    if let Some(left) = open.last() {
        return Err(format!("an ability never ends: {left:?}"));
    }
    Ok(())
}

/// 出来事から作り直す場のユニットの値。
#[derive(Debug, PartialEq, Eq)]
struct Rebuilt {
    atk_parts: Timed<i32>,
    keyword_parts: Timed<Keywords>,
    max_life: i32,
    life: i32,
    granted: Vec<(CardId, u8)>,
}

impl Rebuilt {
    fn of(unit: &Unit) -> Self {
        Self {
            atk_parts: unit.atk_parts,
            keyword_parts: unit.keyword_parts,
            max_life: unit.max_life,
            life: unit.life,
            granted: unit.granted.clone(),
        }
    }

    fn current_atk(&self) -> i32 {
        self.atk_parts.current(0)
    }

    fn current_keywords(&self) -> Keywords {
        self.keyword_parts.current(Keywords::NONE)
    }

    fn change_stats(&mut self, change: StatsChange) -> Result<(), String> {
        match change {
            StatsChange::Added { atk, life, until } => {
                match until {
                    Some(seat) => self.atk_parts.grant(seat, atk, 0),
                    None => self.atk_parts.add(atk),
                }
                self.life += life;
                self.max_life += life;
            }
            StatsChange::Set { atk, life } => {
                if let Some(atk) = atk {
                    self.atk_parts.set(0, atk);
                }
                if let Some(life) = life {
                    self.max_life = life;
                    self.life = life;
                }
            }
            StatsChange::Healed { amount } => self.life += amount,
            StatsChange::Expired { seat, atk } => {
                let was = self.current_atk();
                self.atk_parts.end_turn(seat);
                let gone = was - self.current_atk();
                if gone != atk {
                    return Err(format!("{gone} attack expired, not {atk}"));
                }
            }
        }
        Ok(())
    }

    fn change_keywords(&mut self, change: KeywordChange) -> Result<(), String> {
        match change {
            KeywordChange::Gained { keywords, until } => match until {
                Some(seat) => self.keyword_parts.grant(seat, keywords, Keywords::NONE),
                None => self.keyword_parts.add(keywords),
            },
            KeywordChange::Lost { keywords } => self.keyword_parts.strip(keywords),
            KeywordChange::BarrierSpent => self.keyword_parts.strip(Keywords::BARRIER),
            KeywordChange::AllAbilitiesLost => {
                self.keyword_parts.strip(self.current_keywords());
                self.granted.clear();
            }
            KeywordChange::Expired { seat, keywords } => {
                let was = self.current_keywords();
                self.keyword_parts.end_turn(seat);
                let gone = was.without(self.current_keywords());
                if gone != keywords {
                    return Err(format!("{gone:?} expired, not {keywords:?}"));
                }
            }
        }
        Ok(())
    }
}

/// 手の前の値に各出来事の変化を順に適用し、手の後も場にいるユニットの値と照合する。
/// 手の途中で場に出たユニットは、`Entered` か `Transformed` の直後の盤面を起点にする。
pub fn check_rebuild(
    db: &CardDb,
    before: &Game,
    after: &Game,
    moments: &[Moment],
) -> Result<(), String> {
    use cardsim_core::ViewEvent;
    let mut units: HashMap<InstanceId, Rebuilt> = before
        .players
        .iter()
        .flat_map(|p| p.board.iter())
        .map(|u| (u.id, Rebuilt::of(u)))
        .collect();
    for (index, moment) in moments.iter().enumerate() {
        let at = |m: String| format!("moment {index} {:?}: {m}", moment.event);
        match moment.event {
            ViewEvent::Entered { unit, .. } | ViewEvent::Transformed { to: unit, .. } => {
                if let Some((seat, i)) = moment.game.find_unit(unit) {
                    units.insert(unit, Rebuilt::of(&moment.game.player(seat).board[i]));
                }
            }
            ViewEvent::Evolved { unit, super_evolve } => {
                if let Some(u) = units.get_mut(&unit) {
                    let bonus = if super_evolve { 3 } else { 2 };
                    u.atk_parts.add(bonus);
                    u.life += bonus;
                    u.max_life += bonus;
                }
            }
            ViewEvent::StatsChanged { unit, change } => {
                if let Some(u) = units.get_mut(&unit) {
                    u.change_stats(change).map_err(at)?;
                }
            }
            ViewEvent::KeywordsChanged { unit, change } => {
                if let Some(u) = units.get_mut(&unit) {
                    u.change_keywords(change).map_err(at)?;
                }
            }
            ViewEvent::UnitDamaged { unit, amount } => {
                if let Some(u) = units.get_mut(&unit) {
                    u.life -= amount;
                }
            }
            ViewEvent::TextGranted {
                unit,
                card,
                ability,
            } => {
                if let Some(u) = units.get_mut(&unit) {
                    u.granted.push((card, ability));
                }
            }
            ViewEvent::LastWordsLost { unit } => {
                if let Some(u) = units.get_mut(&unit) {
                    u.granted.retain(|&(card, ai)| {
                        let text = &db.get(card).abilities[usize::from(ai)];
                        !(text.home == AbilityHome::Granted && text.trigger.is_last_words())
                    });
                }
            }
            _ => {}
        }
    }
    for unit in after.players.iter().flat_map(|p| p.board.iter()) {
        let Some(rebuilt) = units.get(&unit.id) else {
            continue;
        };
        let actual = Rebuilt::of(unit);
        if *rebuilt != actual {
            return Err(format!(
                "unit {:?} ({:?}) rebuilt from the moments differs:\n  actual {actual:?}\n  rebuilt {rebuilt:?}",
                unit.id, unit.card
            ));
        }
    }
    Ok(())
}

/// 出来事の前後でリーダーの印と被ダメージの増加分が記録どおりに変わったかを確かめる。
/// 期限切れなら、外れた印がその席の箱にあったことも確かめる。
fn check_leader_mark_board(
    previous: &Game,
    current: &Game,
    seat: Seat,
    change: LeaderMarkChange,
) -> Result<(), String> {
    let (was, now) = (previous.player(seat), current.player(seat));
    let held = was.leader_marks.current(LeaderMarks::NONE);
    let holds = now.leader_marks.current(LeaderMarks::NONE);
    let bonus = now.leader_damage_taken_bonus;
    let was_bonus = was.leader_damage_taken_bonus;
    let as_said = match change {
        LeaderMarkChange::Gained { marks, until } => {
            let boxed = match until {
                Some(expiry) => now.leader_marks.until(expiry),
                None => now.leader_marks.permanent(),
            };
            holds == held.union(marks) && bonus == was_bonus && boxed.contains(marks)
        }
        LeaderMarkChange::DamageTakenPlus { amount } => {
            holds == held && was_bonus.checked_add(amount) == Some(bonus)
        }
        LeaderMarkChange::BarrierSpent => {
            held.contains(LeaderMarks::BARRIER)
                && holds == held.without(LeaderMarks::BARRIER)
                && bonus == was_bonus
        }
        LeaderMarkChange::Expired {
            seat: expiry,
            marks,
        } => {
            was.leader_marks.until(expiry).contains(marks)
                && holds == held.without(marks)
                && bonus == was_bonus
        }
    };
    if !as_said {
        return Err(format!(
            "{seat:?}: {change:?} does not match the leader marks {:?} +{was_bonus} -> {:?} +{bonus}",
            was.leader_marks, now.leader_marks
        ));
    }
    Ok(())
}

/// デッキの枚数の変化が `event` と矛盾しないこと。`event` が無ければ枚数は変わらない。
fn check_deck_count(
    previous: &Game,
    current: &Game,
    event: Option<cardsim_core::ViewEvent>,
) -> Result<(), String> {
    use cardsim_core::ViewEvent;
    for seat in [Seat::First, Seat::Second] {
        let delta =
            current.player(seat).deck.len() as i64 - previous.player(seat).deck.len() as i64;
        let fits = match event {
            Some(ViewEvent::Drawn { seat: s, .. }) if s == seat => delta == -1,
            Some(ViewEvent::Burned {
                seat: s,
                from_deck: true,
                ..
            }) if s == seat => delta == -1,
            // `Entered` だけではデッキから出たかどうかを区別できない。
            Some(ViewEvent::Entered { seat: s, .. }) if s == seat => delta == -1 || delta == 0,
            // `HandReduced` だけでは手札からデッキに戻したか場に出したかを区別できない。
            Some(ViewEvent::HandReduced { seat: s, count }) if s == seat => {
                delta == count as i64 || delta == 0
            }
            Some(ViewEvent::DeckCountChanged { seat: s, amount }) if s == seat => {
                delta == i64::from(amount)
            }
            _ => delta == 0,
        };
        if !fits {
            return Err(format!(
                "{seat:?}: the deck changed by {delta} at {event:?}"
            ));
        }
    }
    Ok(())
}

/// 1つの出来事の直後の盤面が、直前の盤面からその出来事の分だけ変わっていること。
fn check_moment_board(
    previous: &Game,
    current: &Game,
    event: cardsim_core::ViewEvent,
) -> Result<(), String> {
    use cardsim_core::ViewEvent;
    let hand = |game: &Game, seat: Seat| game.player(seat).hand.len() as i64;
    // 場を離れる出来事の `seat` は、離れる直前にいた側。
    let was_on_seat =
        |seat: Seat, unit: InstanceId| previous.find_unit(unit).map(|(was, _)| was) == Some(seat);
    match event {
        ViewEvent::LeaderDamaged { seat, amount } => {
            let delta = previous.player(seat).life - current.player(seat).life;
            if delta != amount {
                return Err(format!("{seat:?}: life fell by {delta}, not {amount}"));
            }
        }
        ViewEvent::LeaderHealed { seat, amount } => {
            let delta = current.player(seat).life - previous.player(seat).life;
            if delta != amount {
                return Err(format!("{seat:?}: life rose by {delta}, not {amount}"));
            }
        }
        ViewEvent::LeaderLifeSet { seat, life } => {
            let now = current.player(seat).life;
            if now != life {
                return Err(format!("{seat:?}: life is {now}, not {life}"));
            }
        }
        ViewEvent::LeaderMarksChanged { seat, change } => {
            check_leader_mark_board(previous, current, seat, change)?;
        }
        ViewEvent::Entered { unit, .. } => {
            if previous.find_unit(unit).is_some() || current.find_unit(unit).is_none() {
                return Err(format!("unit {unit:?} is not new on the board"));
            }
        }
        ViewEvent::Transformed { from, to, .. } => {
            if previous.find_unit(from).is_none() || current.find_unit(from).is_some() {
                return Err(format!("unit {from:?} did not leave the board"));
            }
            if previous.find_unit(to).is_some() || current.find_unit(to).is_none() {
                return Err(format!("unit {to:?} is not new on the board"));
            }
        }
        ViewEvent::Destroyed { seat, unit, .. } => {
            if !was_on_seat(seat, unit) {
                return Err(format!("unit {unit:?} was not on {seat:?}'s board"));
            }
            if current.find_unit(unit).is_some() {
                return Err(format!("destroyed unit {unit:?} is still on the board"));
            }
            if current.player(seat).cemetery != previous.player(seat).cemetery + 1 {
                return Err(format!("{seat:?}: the cemetery did not grow by one"));
            }
        }
        ViewEvent::Banished { seat, unit, .. } | ViewEvent::SentToCemetery { seat, unit, .. } => {
            if !was_on_seat(seat, unit) {
                return Err(format!("unit {unit:?} was not on {seat:?}'s board"));
            }
            if current.find_unit(unit).is_some() {
                return Err(format!("unit {unit:?} did not leave the board"));
            }
            if let ViewEvent::SentToCemetery { .. } = event
                && current.player(seat).cemetery != previous.player(seat).cemetery + 1
            {
                return Err(format!("{seat:?}: the cemetery did not grow by one"));
            }
        }
        ViewEvent::ReturnedToHand { seat, unit, .. } => {
            if !was_on_seat(seat, unit) {
                return Err(format!("unit {unit:?} was not on {seat:?}'s board"));
            }
            if current.find_unit(unit).is_some() {
                return Err(format!("unit {unit:?} is still on the board"));
            }
            if hand(current, seat) != hand(previous, seat) + 1 {
                return Err(format!("{seat:?}: the hand did not grow by one"));
            }
        }
        ViewEvent::DeckOut { seat, .. } => {
            if !current.is_over() {
                return Err(format!("{seat:?}: the game goes on after the deck out"));
            }
        }
        ViewEvent::TurnStarted { seat } => {
            let units = &current.player(seat).board;
            if units.iter().any(|u| u.attacks != 0) {
                return Err(format!("{seat:?}: the turn started with spent attacks"));
            }
        }
        ViewEvent::SigilsChanged { unit } => {
            let sigils = |game: &Game| {
                game.find_unit(unit)
                    .map(|(seat, at)| game.player(seat).board[at].sigils)
            };
            if sigils(current).is_none() || sigils(previous) == sigils(current) {
                return Err(format!("unit {unit:?}: the sigils did not change"));
            }
        }
        ViewEvent::FaithChanged { seat, faith, value } => {
            let now = current
                .player(seat)
                .leader_area
                .faiths
                .iter()
                .find(|f| f.source == faith)
                .map(|f| f.value);
            if now != Some(value) {
                return Err(format!(
                    "{seat:?}: the faith of {faith:?} is {now:?}, not {value}"
                ));
            }
        }
        ViewEvent::CountdownChanged { unit, countdown } => {
            let now = current
                .find_unit(unit)
                .map(|(seat, at)| current.player(seat).board[at].countdown)
                .or_else(|| {
                    [Seat::First, Seat::Second].into_iter().find_map(|seat| {
                        current
                            .player(seat)
                            .leader_area
                            .crests
                            .iter()
                            .find(|c| c.id == unit)
                            .map(|c| c.countdown)
                    })
                });
            if now != Some(Some(countdown)) {
                return Err(format!(
                    "{unit:?}: the countdown is {now:?}, not {countdown}"
                ));
            }
        }
        ViewEvent::TextGranted {
            unit,
            card,
            ability,
        } => {
            let last = current
                .find_unit(unit)
                .and_then(|(seat, at)| current.player(seat).board[at].granted.last().copied());
            if last != Some((card, ability)) {
                return Err(format!(
                    "{unit:?}: the last granted text is {last:?}, not {card:?} {ability}"
                ));
            }
        }
        ViewEvent::Drawn { seat, .. } | ViewEvent::AddedToHand { seat, .. } => {
            if hand(current, seat) != hand(previous, seat) + 1 {
                return Err(format!("{seat:?}: the hand did not grow by one"));
            }
        }
        ViewEvent::Discarded { seat, .. }
        | ViewEvent::Burned { seat, .. }
        | ViewEvent::PutInCemetery { seat, .. } => {
            if current.player(seat).cemetery != previous.player(seat).cemetery + 1 {
                return Err(format!("{seat:?}: the cemetery did not grow by one"));
            }
        }
        ViewEvent::CemeteryChanged { seat, amount } => {
            let now = i64::from(current.player(seat).cemetery);
            let was = i64::from(previous.player(seat).cemetery);
            if now != was + i64::from(amount) {
                return Err(format!(
                    "{seat:?}: the cemetery changed by {}, not {amount}",
                    now - was
                ));
            }
        }
        ViewEvent::Played { seat, .. } => {
            if hand(current, seat) != hand(previous, seat) - 1 {
                return Err(format!("{seat:?}: the hand did not shrink by one"));
            }
        }
        ViewEvent::HandReduced { seat, count }
            if hand(current, seat) != hand(previous, seat) - count as i64 =>
        {
            return Err(format!("{seat:?}: the hand did not shrink by {count}"));
        }
        ViewEvent::BanishedFromHand { seat, count }
            if hand(current, seat) != hand(previous, seat) - count as i64 =>
        {
            return Err(format!("{seat:?}: the hand did not shrink by {count}"));
        }
        ViewEvent::Fused {
            seat, materials, ..
        } if hand(current, seat) != hand(previous, seat) - materials as i64 => {
            return Err(format!("{seat:?}: the hand did not shrink by {materials}"));
        }
        _ => {}
    }
    Ok(())
}

/// `id` が場のユニットか、リーダーエリアのクレスト。
fn on_board_or_crest(game: &Game, id: InstanceId) -> bool {
    game.find_unit(id).is_some()
        || [Seat::First, Seat::Second].into_iter().any(|seat| {
            game.player(seat)
                .leader_area
                .crests
                .iter()
                .any(|crest| crest.id == id)
        })
}

fn check_legal(legal: &[Action]) -> Result<(), String> {
    if legal.is_empty() {
        return Err("no legal action".into());
    }
    let mut seen = [false; ACTION_SPACE];
    for &a in legal {
        let i = a.index();
        if i >= ACTION_SPACE {
            return Err(format!("{a:?} has index {i} outside the action space"));
        }
        if seen[i] {
            return Err(format!("{a:?} listed twice (index {i})"));
        }
        seen[i] = true;
        if Action::from_index(i) != Some(a) {
            return Err(format!("{a:?} does not round-trip through index {i}"));
        }
    }
    Ok(())
}

/// 行動空間の全番号について、`is_legal` の判定が合法手の一覧 `legal` と一致することを確かめる。
pub fn check_is_legal(legal: &[Action], is_legal: impl Fn(Action) -> bool) -> Result<(), String> {
    let mut listed = [false; ACTION_SPACE];
    for a in legal {
        listed[a.index()] = true;
    }
    for (i, listed) in listed.into_iter().enumerate() {
        let action = Action::from_index(i).expect("index inside the action space");
        if is_legal(action) != listed {
            return Err(format!(
                "is_legal says {} for {action:?}, the list says {listed}",
                !listed
            ));
        }
    }
    Ok(())
}

fn check_illegal(db: &CardDb, game: &Game, legal: &[Action]) -> Result<(), String> {
    let mut listed = [false; ACTION_SPACE];
    for a in legal {
        listed[a.index()] = true;
    }
    for i in (0..ACTION_SPACE).filter(|&i| !listed[i]) {
        let a = Action::from_index(i).expect("index inside the action space");
        let mut g = game.clone();
        if g.step(db, a).is_ok() {
            return Err(format!("unlisted {a:?} accepted"));
        }
        if g != *game {
            return Err(format!("rejected {a:?} changed the state"));
        }
    }
    Ok(())
}

fn check_state(db: &CardDb, game: &Game, deck_sizes: [usize; 2]) -> Result<(), String> {
    for seat in [Seat::First, Seat::Second] {
        let p = game.player(seat);
        let playing = match (&game.pending, game.phase) {
            (
                Some(Pending {
                    activation: Activation::Play { .. },
                    ..
                }),
                Phase::Choosing(s),
            ) if s == seat => 1,
            _ => 0,
        };
        let have = p.cards_in_zones() + playing;
        let expected = deck_sizes[seat.index()] + p.cards_created as usize;
        if have != expected {
            return Err(format!(
                "{seat:?}: {have} cards in zones, expected {expected} \
                 (deck {} hand {} board {} cemetery {} banished {} playing {playing}, created {})",
                p.deck.len(),
                p.hand.len(),
                p.board.len(),
                p.cards_sent_to_cemetery,
                p.banished.len(),
                p.cards_created
            ));
        }
        if p.board.len() > MAX_BOARD {
            return Err(format!("{seat:?}: board has {} cards", p.board.len()));
        }
        if p.hand.len() > MAX_HAND {
            return Err(format!("{seat:?}: hand has {} cards", p.hand.len()));
        }
        if p.max_pp > MAX_PP || p.pp > p.max_pp {
            return Err(format!("{seat:?}: pp {}/{}", p.pp, p.max_pp));
        }
        if p.life > p.max_life {
            return Err(format!("{seat:?}: life {}/{}", p.life, p.max_life));
        }
        if !game.is_over()
            && let Some(u) = p.board.iter().find(|u| u.is_dead())
        {
            return Err(format!("{seat:?}: dead {:?} left on the board", u.card));
        }
        // カウントダウンが0になったカードは、その値を下げた行動の中で破壊される。
        // 次の行動まで残らない [rule:amulet.countdown]。
        if let Some(u) = p.board.iter().find(|u| u.countdown == Some(0)) {
            return Err(format!(
                "{seat:?}: {:?} left on the board with countdown 0",
                u.card
            ));
        }
        if let Some(c) = p.leader_area.crests.iter().find(|c| c.countdown == Some(0)) {
            return Err(format!(
                "{seat:?}: crest {:?} left with countdown 0",
                c.card
            ));
        }
        // 場の印アミュレットは種類ごとに片側1枚まで。
        // 2枚目が場に出ると、同じ種類の印アミュレットを消滅させて印を合算する [rule:sigil.enter]。
        // 合算の解決前に対局が終わると、同種の印アミュレットが複数残ってよい [rule:zones.leader-zero]。
        // 場にいる印アミュレットの印は1以上で、0になったら破壊される [rule:earth-sigil.untargetable] [rule:evidence.untargetable]。
        for kind in [SigilKind::EarthSigil, SigilKind::Clue] {
            let sigil_amulets: Vec<_> = p
                .board
                .iter()
                .filter(|u| db.get(u.card).sigil_kind() == Some(kind))
                .collect();
            if !game.is_over() && sigil_amulets.len() > 1 {
                return Err(format!(
                    "{seat:?}: {} {kind:?} amulets on the board",
                    sigil_amulets.len()
                ));
            }
            if let Some(u) = sigil_amulets.first().filter(|u| u.sigils == 0) {
                return Err(format!(
                    "{seat:?}: {kind:?} amulet {:?} left with 0 sigils",
                    u.card
                ));
            }
        }
        // カード定義ごとに数えた、バトル中に場に出たカードの記録。
        // 合計は場に出たフォロワーの数と等しい（(card:10931110) など） [rule:count.same-name-entered]。
        let recorded: u16 = p.tally.entered_by_card.iter().map(|&(_, n)| n).sum();
        if recorded != p.tally.followers_entered {
            return Err(format!(
                "{seat:?}: entered_by_card sums to {recorded}, followers_entered {}",
                p.tally.followers_entered
            ));
        }
    }
    let choosing = matches!(game.phase, Phase::Choosing(_));
    if choosing != game.pending.is_some() {
        return Err(format!(
            "phase {:?} with pending {}",
            game.phase,
            game.pending.is_some()
        ));
    }
    check_not_resolving(game.is_over(), game.is_resolving())?;
    game.check_instance_ids().map_err(|e| e.to_string())?;
    if let Some(id) = game.check_timed_parts() {
        return Err(format!(
            "unit {id:?}: the attack or keywords copy differs from its timed parts"
        ));
    }
    check_leader_area(game)?;
    check_turn_counts(game)?;
    check_reserve_stats(db, game)?;
    Ok(())
}

/// 対局が終わっていなければ行動と行動の間で処理待ちは空。
/// `check_state` から呼ぶ。
/// テストが壊した状態を渡せるように、対局の状態から2つの値を取り出して渡す形にしてある。
pub fn check_not_resolving(is_over: bool, is_resolving: bool) -> Result<(), String> {
    if !is_over && is_resolving {
        return Err("the queue still holds work at a decision point".into());
    }
    Ok(())
}

/// リーダーエリアの枠：クレストと【信仰】を合わせて `LeaderArea::SLOTS` まで [rule:crest.leader-area-limit]。
pub fn check_leader_area(game: &Game) -> Result<(), String> {
    for seat in [Seat::First, Seat::Second] {
        let p = game.player(seat);
        if p.leader_area.len() > LeaderArea::SLOTS {
            return Err(format!(
                "{seat:?}: the leader area holds {} cards ({} crests, {} faiths)",
                p.leader_area.len(),
                p.leader_area.crests.len(),
                p.leader_area.faiths.len()
            ));
        }
    }
    Ok(())
}

/// 通しのターン番号 `Game::turn` と、各プレイヤーの `Player::turns_taken` の関係。
///
/// `Game::start_turn` はどちらの席のターンでも `turn` を1増やし、その席の `turns_taken` も1増やす。
/// 最初のターンは先攻で `turn = 1`、先攻が `n` ターン目なら `turn = 2n - 1`、後攻が `n` ターン目なら `turn = 2n`。
/// マリガンの間は `turn = 0` で、どちらもまだ0。
pub fn check_turn_counts(game: &Game) -> Result<(), String> {
    let (first, second) = (
        game.player(Seat::First).turns_taken,
        game.player(Seat::Second).turns_taken,
    );
    // 先攻のターン数は、後攻のターン数と同じか1つ多い。通しの番号はその和。
    if first != second && first != second + 1 {
        return Err(format!(
            "turns_taken {first} (first) and {second} (second) do not alternate"
        ));
    }
    if game.turn != first + second {
        return Err(format!(
            "turn {} but the players have taken {first} + {second} turns",
            game.turn
        ));
    }
    Ok(())
}

/// 手札かデッキにあるスペル・アミュレットは攻撃力も体力も持たないので、それを対象にしたステータス変更はエンジンが無視する。
/// `atk_mod`・`life_mod`・`deck_atk_mod`・`deck_life_mod` は0のまま。
/// フォロワーは変更を受ける。
/// `check_state` から分けてあるのは、テストが壊した状態を直接渡せるようにするため。
pub fn check_reserve_stats(db: &CardDb, game: &Game) -> Result<(), String> {
    for seat in [Seat::First, Seat::Second] {
        let p = game.player(seat);
        for (zone, cards) in [("hand", p.hand.as_slice()), ("deck", p.deck.cards())] {
            for card in cards {
                let (atk, life) = (card.state().atk_mod, card.state().life_mod);
                let (deck_atk, deck_life) = (card.state().deck_atk_mod, card.state().deck_life_mod);
                // 通常のケース：カードが変更を持たないので、種類は関係なく、データベースも読まない（fuzz の全ゲームで各手の後に走る）。
                if atk == 0 && life == 0 && deck_atk == 0 && deck_life == 0 {
                    continue;
                }
                if db.get(card.card()).kind == CardKind::Follower {
                    continue;
                }
                return Err(format!(
                    "{seat:?}: {:?} in the {zone} has attack/life changes \
                     {atk:+}/{life:+} (deck {deck_atk:+}/{deck_life:+})",
                    card.card()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// 2回目のプレイで使う。複数の合法手から選べる最初の機会に別の手を選ぶ。
    struct ChangedMoveAgent {
        inner: Box<dyn Agent>,
        changed: bool,
    }

    impl Agent for ChangedMoveAgent {
        fn name(&self) -> &'static str {
            "changed-move"
        }

        fn act(&mut self, db: &CardDb, game: &Game) -> Action {
            let action = self.inner.act(db, game);
            if !self.changed {
                let legal = game.legal_actions(db);
                if let Some(index) = legal.iter().position(|&a| a == action)
                    && legal.len() > 1
                {
                    self.changed = true;
                    return legal[(index + 1) % legal.len()];
                }
            }
            action
        }
    }

    /// 同じ種でも2回目だけ手が変われば、再現性の検査が失敗する。
    #[test]
    fn a_second_play_that_changes_a_move_is_reported() {
        let table = cardsim_cards::card_id_table();
        let db = table.to_card_db();
        let setup = Setup::from_seed(&db, 7);
        let created = AtomicUsize::new(0);
        let make_agent = |policy: Policy, seed: u64| -> Box<dyn Agent> {
            if created.fetch_add(1, Ordering::Relaxed) < 2 {
                agent(policy, seed)
            } else {
                Box::new(ChangedMoveAgent {
                    inner: agent(policy, seed),
                    changed: false,
                })
            }
        };
        let failure = run_with(
            &db,
            &setup,
            &FuzzOptions::default(),
            &make_agent,
            &mut ObservationCheck::new(&db),
        )
        .expect_err("the replay differs");
        assert!(
            failure
                .message
                .contains("replay with the same seeds differs"),
            "{failure}"
        );
    }
}
