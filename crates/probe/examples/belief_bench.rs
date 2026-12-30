//! 候補の測定：`cargo run -p cardsim-probe --release --example belief_bench -- [--games N] [--seed S] [--subject known,ranges] [--mcts] [--decks <dir>] [--env N[.R]]`
//!
//! 既定では異なる seed で貪欲法どうしを対戦させる。偶数番の対局は連携ロイヤルとランプドラゴン、奇数番はランダムなデッキを使う。
//! `--decks` は全局をそのディレクトリのデッキの異なる2つの組で順に回し、相手のデッキごとの内訳も出す。
//! 各対局から、手数の区切り（10・30・60手目）ごとに、その手以後の最初の決定点で1つだけ候補を作る。
//! 標本を独立にするため、1つの対局から同じ区切りで2つ取らない。
//! 観測者はその手番のプレイヤー。
//!
//! 区切りごとに、標本数・検査で落ちた候補の数と率・Wilson の95%区間の上界・未検査の項目を持つ候補の率と種類ごとの数を出す。
//! 候補生成で使った近似の種類別の件数、候補を1つ作る時間と4つ作る時間を出す。
//! 候補を作れなかった標本は、事前分布から引けない場合、経歴が無い場合、上限に達した場合に分けて数える。
//! 進め直さずに作れた候補の割合と、進め直した回数の最大値も出す。
//! 落ちた率は「落ちた候補 ÷ 作れた候補」で、未検査は混ぜない。
//!
//! 相手が手札からプレイしたカードを、手札に加わってからプレイするまでに相手が引いた枚数で分類する。
//! 候補を作れた標本だけを対象に、実際の対局と候補の内訳を並べる。
//! 相手の手札とデッキの多重集合が真と違う候補の率も出す（真の盤面を持つ測定だけが数えられる）。
//! 検査に通っても違うことはあり、誤りではない。
//! 候補がどれだけ隠れた中身を外しているかの目安。
//!
//! `--mcts` では区切りごとにMCTSで1手を選ぶ時間（平均・中央値・95パーセンタイル）と、候補なしで指した手の数を出す。
//!
//! `--every N` は区切りごとの表の代わりに、N手ごとの候補生成の測定結果を出す。`--decks` か `--random` が必要。
//! `cargo run -p cardsim-probe --release --example belief_bench -- --decks fixtures/decks/env10/r1 --env 10.1 --every 12 --seeds 4 --threads 6`
//! `--decks` では指定ディレクトリから異なるデッキを2つランダムに選ぶ。`--random` では同じ乱数シードの fuzz と同じ組のデッキを使う。
//! どちらも貪欲方策どうしで対局する。
//! 前の測定からN手以上進んだ最初のメインフェイズの決定点を、1局につき10か所まで選ぶ。
//! 各局面でK個の乱数シードを使い、相手の真のデッキリストから候補を作る。
//! 上限に達した数、進め直さずに作れた割合、進め直しの総数と回数別の候補数を出す。
//! 候補ごとの所要時間の分布、10回以上進め直した候補が占める時間の割合、局面ごとの準備時間も出す。
//! 最後に全候補のフィンガープリントを1行で出す。スレッド数や所要時間には依存しない。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::path::Path;
use std::time::{Duration, Instant};

use clap::{ArgGroup, Parser};

use cardsim_belief::{
    ATTEMPT_LIMIT, Candidate, CheckReport, CountRanges, DeckPrior, GenerateError, Generator,
    Hypothesis, KnownList, OpponentHidden, PlayerKnowledge, check,
};
use cardsim_core::{CardDb, CardId, Class, Game, Phase, ReserveCard, Rng, Seat};
use cardsim_eumenides::{Agent, GreedyAgent, MctsAgent, MctsConfig};
use cardsim_files::{list_decks, load_deck};
use cardsim_loadout::Environment;
use cardsim_probe::fuzz::{Setup, card_pool, random_deck};
use cardsim_probe::{PlayAges, pair_of, parse_environment, play_ages};

const THRESHOLDS: [usize; 3] = [10, 30, 60];
/// `--every` で1局から取る局面の数の上限。
const POSITIONS_PER_GAME: usize = 10;

/// 進め直しの回数を集計する各区間の下限。
const RESTART_BUCKETS: [usize; 8] = [0, 1, 2, 4, 10, 30, 100, 500];

/// 区切りごとの標本。
struct Sample {
    threshold: usize,
    game: Game,
    observer: Seat,
    /// 相手のデッキの名前。`--decks` のときだけ。
    opponent_deck: Option<String>,
}

/// 対局のデッキの決め方。
enum DeckSource {
    /// 偶数番は決まった2つ、奇数番はランダムなデッキ。
    FixturesAndRandom([Vec<CardId>; 2]),
    /// デッキの異なる2つの組を順に回す。
    Pairs(Vec<(String, Vec<CardId>)>),
}

#[derive(Parser)]
#[command(
    about = "Measures the candidates the belief makes",
    long_about = "Measures the candidates the belief makes.\n\nGames are independent greedy-against-greedy games with different seeds (even numbers use two decks of the tenth environment, odd numbers random decks).",
    group(ArgGroup::new("walk_decks").args(["decks_dir", "random"]))
)]
struct Cli {
    #[arg(
        long,
        value_name = "N",
        default_value_t = 600,
        help = "Number of games"
    )]
    games: u64,
    #[arg(long, value_name = "S", default_value_t = 0, help = "First seed")]
    seed: u64,
    #[arg(
        long = "subject",
        value_name = "known,ranges",
        value_delimiter = ',', value_parser = trimmed,
        action = clap::ArgAction::Set,
        overrides_with = "subjects",
        default_value = "known", help = "Subjects to measure, separated by commas: known, ranges")]
    subjects: Vec<String>,

    #[arg(long, help = "Also measure with MCTS")]
    mcts: bool,
    #[arg(
        long = "decks",
        value_name = "dir",
        help = "Play every game with two different decks of this directory in turn and break the results down by the opponent's deck"
    )]
    decks_dir: Option<String>,
    #[arg(long = "env", value_name = "N[.R]", requires = "decks_dir", value_parser = parse_environment, help = "Play in environment N.R (card set N at revision R); needs --decks, because the default decks are of the tenth environment")]
    environment: Option<Environment>,
    #[arg(
        long,
        value_name = "N",
        requires = "walk_decks",
        conflicts_with_all = ["subjects", "mcts"],
        help = "Measure only the generator, at a decision point every N actions, up to 10 per game"
    )]
    every: Option<NonZeroUsize>,
    #[arg(
        long,
        requires = "every",
        help = "Play every game with the random decks of the fuzz of the same seed"
    )]
    random: bool,
    #[arg(
        long,
        value_name = "K",
        default_value_t = 4,
        requires = "every",
        help = "Seeds per position"
    )]
    seeds: u64,
    #[arg(
        long,
        value_name = "N",
        help = "Number of threads (default: all processors)"
    )]
    threads: Option<NonZeroUsize>,
}

fn main() {
    let Cli {
        games,
        seed,
        subjects,
        mcts,
        decks_dir,
        environment,
        every,
        random,
        seeds,
        threads,
    } = Cli::parse();
    let threads = threads
        .or_else(|| std::thread::available_parallelism().ok())
        .map_or(1, NonZeroUsize::get);
    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &cardsim_files::DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .expect("load cards.json");
    let mut db = cardsim_cards::card_db_at(environment, &table).expect("build the card database");
    catalog.overlay(&mut db);
    let listed: Option<Vec<(String, Vec<CardId>)>> = decks_dir.map(|dir| {
        list_decks(Path::new(&dir))
            .expect("the deck directory")
            .into_iter()
            .map(|(path, deck)| {
                let name = path
                    .file_stem()
                    .expect("a file name")
                    .to_string_lossy()
                    .into_owned();
                (name, deck.deck_list().expand())
            })
            .collect()
    });
    if let Some(list) = &listed {
        assert!(
            list.len() >= 2,
            "the deck directory needs two decks or more"
        );
    }
    if let Some(every) = every {
        let decks = match &listed {
            Some(list) => WalkDecks::Listed(list),
            None => {
                assert!(random, "--every needs --decks or --random");
                WalkDecks::Random
            }
        };
        measure_walks(&db, decks, games, seed, every.get(), seeds, threads);
        return;
    }
    let source = match listed {
        Some(list) => DeckSource::Pairs(list),
        None => DeckSource::FixturesAndRandom([
            load_deck(Path::new(cardsim_probe::SWORD_DECK))
                .expect("deck")
                .deck_list()
                .expand(),
            load_deck(Path::new(cardsim_probe::DRAGON_DECK))
                .expect("deck")
                .deck_list()
                .expand(),
        ]),
    };
    let samples = collect(&db, &source, games, seed, threads);
    println!(
        "games {games} (seeds {seed}..{}), samples {}",
        seed + games,
        samples.len()
    );
    for subject in &subjects {
        run_subject(&db, &samples, subject, seed);
    }
    if mcts {
        measure_mcts(&db, &samples);
    }
}

/// 独立な対局を並列に回し、区切りごとの標本を集める。
fn collect(db: &CardDb, source: &DeckSource, games: u64, seed: u64, workers: usize) -> Vec<Sample> {
    let mut out: Vec<(u64, Vec<Sample>)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers as u64)
            .map(|w| {
                s.spawn(move || {
                    let mut out = Vec::new();
                    for g in (w..games).step_by(workers) {
                        out.push((g, play(db, source, seed + g, g)));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker"))
            .collect()
    });
    out.sort_by_key(|(g, _)| *g);
    out.into_iter().flat_map(|(_, s)| s).collect()
}

fn play(db: &CardDb, source: &DeckSource, seed: u64, index: u64) -> Vec<Sample> {
    let (decks, names) = match source {
        DeckSource::FixturesAndRandom(fixtures) if index.is_multiple_of(2) => {
            (fixtures.clone(), None)
        }
        DeckSource::FixturesAndRandom(_) => {
            let mut rng = Rng::new(seed ^ 0xBE11_EF00);
            let classes = [Class::Sword, Class::Dragon];
            (
                classes.map(|c| random_deck(db, &card_pool(db, c), &mut rng)),
                None,
            )
        }
        DeckSource::Pairs(list) => {
            let [a, b] = pair_of(index, list.len());
            (
                [list[a].1.clone(), list[b].1.clone()],
                Some([list[a].0.clone(), list[b].0.clone()]),
            )
        }
    };
    let mut game = Game::new(db, decks, seed).expect("valid decks");
    let mut agents = [GreedyAgent::new(seed * 2), GreedyAgent::new(seed * 2 + 1)];
    let mut actions = 0usize;
    let mut next = 0usize;
    let mut samples = Vec::new();
    while !game.is_over() && actions < 5000 {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        if next < THRESHOLDS.len()
            && actions >= THRESHOLDS[next]
            && matches!(game.phase, Phase::Main(_))
        {
            samples.push(Sample {
                threshold: THRESHOLDS[next],
                game: game.clone(),
                observer: seat,
                opponent_deck: names
                    .as_ref()
                    .map(|names| names[seat.other().index()].clone()),
            });
            next += 1;
            // 区切りを飛び越えたときは、後の区切りも同じ決定点から取らない。
            while next < THRESHOLDS.len() && actions >= THRESHOLDS[next] {
                next += 1;
            }
        }
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("a legal action");
        actions += 1;
    }
    samples
}

/// `--every` の測定。
#[derive(Default)]
struct WalkStats {
    games_panicked: usize,
    positions: usize,
    candidates: usize,
    exhausted: usize,
    no_history: usize,
    limit: usize,
    first_pass: usize,
    restarts: usize,
    buckets: [usize; RESTART_BUCKETS.len()],
    times: Vec<Duration>,
    heavy_time: Duration,
    prepare: Vec<Duration>,
    /// `(対局番号, 局面番号, 乱数シードの番号)` ごとの候補生成結果のハッシュ値。パニックで中断した対局の局面番号は `usize::MAX`。
    prints: Vec<((u64, usize, u64), u64)>,
}

impl WalkStats {
    fn add(&mut self, result: Result<usize, GenerateError>, time: Duration) {
        self.candidates += 1;
        let restarts = match result {
            Ok(restarts) => {
                self.first_pass += usize::from(restarts == 0);
                restarts
            }
            Err(GenerateError::LimitReached) => {
                self.limit += 1;
                ATTEMPT_LIMIT
            }
            Err(GenerateError::PriorExhausted) => {
                self.exhausted += 1;
                return;
            }
            Err(GenerateError::NoHistory) => {
                self.no_history += 1;
                return;
            }
        };
        self.restarts += restarts;
        let bucket = RESTART_BUCKETS
            .iter()
            .rposition(|&low| restarts >= low)
            .expect("the lowest bucket is 0");
        self.buckets[bucket] += 1;
        self.times.push(time);
        if restarts >= 10 {
            self.heavy_time += time;
        }
    }

    fn merge(&mut self, other: Self) {
        self.games_panicked += other.games_panicked;
        self.positions += other.positions;
        self.candidates += other.candidates;
        self.exhausted += other.exhausted;
        self.no_history += other.no_history;
        self.limit += other.limit;
        self.first_pass += other.first_pass;
        self.restarts += other.restarts;
        for (sum, n) in self.buckets.iter_mut().zip(other.buckets) {
            *sum += n;
        }
        self.times.extend(other.times);
        self.heavy_time += other.heavy_time;
        self.prepare.extend(other.prepare);
        self.prints.extend(other.prints);
    }

    /// 全候補のフィンガープリント。対局・局面・乱数シードの番号順に集計する。
    fn fingerprint(&mut self) -> u64 {
        self.prints.sort_unstable();
        let mut all = Fnv::new();
        for &((g, position, k), print) in &self.prints {
            write!(all, "{g} {position} {k} {print:016x};").expect("hashing does not fail");
        }
        all.0
    }

    fn print(&mut self) {
        let rate = |k: usize| 100.0 * k as f64 / self.candidates.max(1) as f64;
        println!(
            "positions {} candidates {} | limit {} ({:.2}%) no history {} exhausted {} | games stopped by a panic {}",
            self.positions,
            self.candidates,
            self.limit,
            rate(self.limit),
            self.no_history,
            self.exhausted,
            self.games_panicked
        );
        println!(
            "without restart {} ({:.1}%) | restarts in total {}",
            self.first_pass,
            rate(self.first_pass),
            self.restarts
        );
        let buckets: Vec<String> = RESTART_BUCKETS
            .iter()
            .enumerate()
            .zip(self.buckets)
            .map(|((i, low), n)| match RESTART_BUCKETS.get(i + 1) {
                Some(next) if next - low == 1 => format!("{low}: {n}"),
                Some(next) => format!("{low}-{}: {n}", next - 1),
                None => format!("{low}+: {n}"),
            })
            .collect();
        println!("candidates by restarts: {}", buckets.join(", "));
        let total: Duration = self.times.iter().sum();
        println!(
            "time per candidate: mean {} median {} p95 {} max {} | share of time at 10+ restarts {:.1}%",
            fmt_ms(mean(&self.times)),
            fmt_ms(percentile(&mut self.times, 0.5)),
            fmt_ms(percentile(&mut self.times, 0.95)),
            fmt_ms(percentile(&mut self.times, 1.0)),
            100.0 * self.heavy_time.as_secs_f64() / total.as_secs_f64().max(f64::MIN_POSITIVE)
        );
        println!(
            "preparation per position: mean {} median {} p95 {} max {}",
            fmt_ms(mean(&self.prepare)),
            fmt_ms(percentile(&mut self.prepare, 0.5)),
            fmt_ms(percentile(&mut self.prepare, 0.95)),
            fmt_ms(percentile(&mut self.prepare, 1.0))
        );
        println!(
            "fingerprint {:016x} over {} entries",
            self.fingerprint(),
            self.prints.len()
        );
    }
}

/// FNV-1a。整形結果を `String` に保存せずにハッシュ値を計算する。
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl std::fmt::Write for Fnv {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        for byte in s.bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Ok(())
    }
}

/// 候補ごとのハッシュ値。成功時は進め直しの回数・盤面・仮説・近似を、失敗時はエラーを含める。
fn print_of(result: &Result<Candidate, GenerateError>, observer: Seat) -> u64 {
    let mut print = Fnv::new();
    match result {
        Ok(candidate) => {
            let hidden = OpponentHidden::from_truth(&candidate.game, observer);
            write!(
                print,
                "ok {} {:016x} {:?} {:?} {:?} {:?} {:?}",
                candidate.restarts,
                candidate.game.state_hash_with_internals(),
                candidate.hypothesis.opponent_deck,
                hidden.zones.hand,
                hidden.zones.deck,
                hidden.zones.banished,
                candidate.approximations,
            )
            .expect("hashing does not fail");
            for event in candidate.hypothesis.completed.events() {
                write!(print, "{event:?};").expect("hashing does not fail");
            }
        }
        Err(error) => write!(print, "err {error:?}").expect("hashing does not fail"),
    }
    print.0
}

/// `--every` で使うデッキの選び方。
#[derive(Clone, Copy)]
enum WalkDecks<'a> {
    /// 一覧から異なる2つをランダムに選ぶ。
    Listed(&'a [(String, Vec<CardId>)]),
    /// 同じ乱数シードの fuzz と同じ組のデッキを作る。
    Random,
}

impl WalkDecks<'_> {
    fn pick(self, db: &CardDb, g: u64) -> [Vec<CardId>; 2] {
        match self {
            WalkDecks::Listed(decks) => {
                let mut rng = Rng::new(g ^ 0xE206_E206);
                let a = rng.below(decks.len());
                let mut b = rng.below(decks.len() - 1);
                if b >= a {
                    b += 1;
                }
                [decks[a].1.clone(), decks[b].1.clone()]
            }
            WalkDecks::Random => Setup::from_seed(db, g).decks,
        }
    }
}

/// `games` 局を `threads` スレッドに分けて対局し、局面ごとに候補生成を測る。
fn measure_walks(
    db: &CardDb,
    decks: WalkDecks<'_>,
    games: u64,
    first: u64,
    every: usize,
    seeds: u64,
    threads: usize,
) {
    let stats = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads as u64)
            .map(|w| {
                s.spawn(move || {
                    let mut stats = WalkStats::default();
                    for g in (first + w..first + games).step_by(threads) {
                        // エージェントが対局の途中で止まっても、残りの対局は測る。
                        let one =
                            std::panic::catch_unwind(|| walk_game(db, decks, g, every, seeds));
                        match one {
                            Ok(one) => stats.merge(one),
                            Err(_) => {
                                stats.games_panicked += 1;
                                stats.prints.push(((g, usize::MAX, 0), 0));
                            }
                        }
                    }
                    stats
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("worker")).fold(
            WalkStats::default(),
            |mut sum, one| {
                sum.merge(one);
                sum
            },
        )
    });
    let mut stats = stats;
    println!(
        "games {games} (seeds {first}..{}), every {every} actions, {seeds} seeds per position",
        first + games
    );
    stats.print();
}

/// 乱数シード `g` で対局し、選んだ局面で候補生成を測る。
fn walk_game(db: &CardDb, decks: WalkDecks<'_>, g: u64, every: usize, seeds: u64) -> WalkStats {
    let mut game = Game::new(db, decks.pick(db, g), g).expect("valid decks");
    let mut agents = [GreedyAgent::new(g * 2 + 1), GreedyAgent::new(g * 2 + 2)];
    let mut stats = WalkStats::default();
    let (mut actions, mut last) = (0usize, 0usize);
    while !game.is_over() && actions < 5000 {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        if matches!(game.phase, Phase::Main(_))
            && actions >= last + every
            && stats.positions < POSITIONS_PER_GAME
        {
            last = actions;
            stats.positions += 1;
            let knowledge = PlayerKnowledge::observe(&game, seat).expect("a decision point");
            let prior = prior_for(db, &game, seat, "known", g);
            let start = Instant::now();
            let generator = Generator::new(db, &knowledge);
            stats.prepare.push(start.elapsed());
            for i in 0..seeds {
                let seed = (g * 1000 + actions as u64).wrapping_add(i * 0x1000_0001);
                let start = Instant::now();
                let result = generator.generate(prior.as_ref(), seed);
                let time = start.elapsed();
                let print = print_of(&result, seat);
                stats.prints.push(((g, stats.positions, i), print));
                stats.add(result.map(|c| c.restarts), time);
            }
        }
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("a legal action");
        actions += 1;
    }
    stats
}

/// 区切りごとに、`subject` が作る候補を検査して表にする。
fn run_subject(db: &CardDb, samples: &[Sample], subject: &str, seed: u64) {
    println!("\n== subject: {subject}");
    for &threshold in &THRESHOLDS {
        let mut stats = Stats::default();
        for sample in samples.iter().filter(|s| s.threshold == threshold) {
            stats.n += 1;
            let knowledge = PlayerKnowledge::observe(&sample.game, sample.observer)
                .expect("a decision point of the observer");
            match subject {
                "known" | "ranges" => generated(db, sample, &knowledge, subject, seed, &mut stats),
                other => panic!("unknown subject {other}"),
            }
        }
        stats.print(threshold);
    }
}

/// 相手の事前分布。
/// `known` は真のリスト、`ranges` は真のリストの各カードを±1枚の幅にし、デッキに無いカードを数枚、0〜1枚で足す。
fn prior_for(
    db: &CardDb,
    game: &Game,
    observer: Seat,
    subject: &str,
    seed: u64,
) -> Box<dyn DeckPrior> {
    let truth = Hypothesis::from_truth(game, observer).expect("a sealed game");
    let list = truth.opponent_deck;
    if subject == "known" {
        return Box::new(KnownList::new(list));
    }
    let mut counts: BTreeMap<CardId, usize> = BTreeMap::new();
    for &card in &list {
        *counts.entry(card).or_default() += 1;
    }
    let mut ranges: Vec<(CardId, usize, usize)> = counts
        .iter()
        .map(|(&card, &n)| (card, n.saturating_sub(1), n + 1))
        .collect();
    // 中立のカードはデッキのクラスを言わないので、中立でない最初のカードで決める。
    let class = list
        .iter()
        .map(|&card| db.get(card).class)
        .find(|&class| class != Class::Neutral)
        .unwrap_or(Class::Sword);
    let pool: Vec<CardId> = card_pool(db, class)
        .into_iter()
        .filter(|c| !counts.contains_key(c))
        .collect();
    let mut rng = Rng::new(seed ^ 0xC0DE_C0DE);
    for _ in 0..4 {
        if pool.is_empty() {
            break;
        }
        let card = pool[rng.below(pool.len())];
        if !ranges.iter().any(|r| r.0 == card) {
            ranges.push((card, 0, 1));
        }
    }
    Box::new(CountRanges::new(ranges, list.len()).expect("a prior"))
}

/// 候補を作って検査する。候補1つと4つを作る時間を測る。
fn generated(
    db: &CardDb,
    sample: &Sample,
    knowledge: &PlayerKnowledge,
    subject: &str,
    seed: u64,
    stats: &mut Stats,
) {
    let prior = prior_for(db, &sample.game, sample.observer, subject, seed);
    let start = Instant::now();
    let generator = Generator::new(db, knowledge);
    let first = generator.generate(prior.as_ref(), seed);
    let one = start.elapsed();
    let start = Instant::now();
    for k in 1..4 {
        let _ = std::hint::black_box(generator.generate(prior.as_ref(), seed + k));
    }
    let four = one + start.elapsed();
    stats.times_one.push(one);
    stats.times_four.push(four);
    match first {
        Ok(candidate) => {
            let report = check(db, knowledge, &candidate.hypothesis);
            if std::env::var_os("BELIEF_VERBOSE").is_some() && !report.passed() {
                // 落ちた候補の最初の検査と、その前後の知識の出来事・仮説の出来事・近似を出す。
                let first = report.failures[0];
                eprintln!(
                    "FAIL {:?} at {} of {}",
                    first.kind,
                    first.at,
                    knowledge.events().len()
                );
                let from = first.at.saturating_sub(3);
                for k in from..(first.at + 1).min(knowledge.events().len()) {
                    eprintln!("  K[{k}] {:?}", knowledge.events()[k]);
                    if let Some(e) = candidate.hypothesis.completed.events().nth(k) {
                        eprintln!("  C[{k}] {e:?}");
                    }
                }
                let near: Vec<_> = candidate
                    .approximations
                    .iter()
                    .filter(|a| a.at + 8 >= first.at && a.at <= first.at)
                    .collect();
                eprintln!("  approx near: {near:?}");
            }
            let kinds: Vec<String> = candidate
                .approximations
                .iter()
                .map(|a| format!("{:?}", a.kind))
                .collect();
            stats.first_pass += usize::from(candidate.restarts == 0);
            stats.max_restarts = stats.max_restarts.max(candidate.restarts);
            let opponent = sample.observer.other();
            let truth =
                Hypothesis::from_truth(&sample.game, sample.observer).expect("a sealed game");
            stats.truth_ages.add(play_ages(&truth.completed, opponent));
            stats
                .candidate_ages
                .add(play_ages(&candidate.hypothesis.completed, opponent));
            // 相手のユニットの隠れた欄が真の値と違う候補（真の盤面を持つ測定だけが数えられる）。
            let truth_units =
                cardsim_belief::OpponentHidden::from_truth(&sample.game, sample.observer).units;
            let made_units =
                cardsim_belief::OpponentHidden::from_truth(&candidate.game, sample.observer).units;
            if truth_units != made_units {
                stats.unit_private_differs += 1;
            }
            let truth_zones =
                cardsim_belief::OpponentHidden::from_truth(&sample.game, sample.observer).zones;
            let made_zones =
                cardsim_belief::OpponentHidden::from_truth(&candidate.game, sample.observer).zones;
            let hand_wrong = wrong_cards(&truth_zones.hand, &made_zones.hand);
            let reserve_wrong = {
                let truth: Vec<ReserveCard> =
                    [truth_zones.hand.clone(), truth_zones.deck.clone()].concat();
                let made: Vec<ReserveCard> =
                    [made_zones.hand.clone(), made_zones.deck.clone()].concat();
                wrong_cards(&truth, &made)
            };
            stats.hand_differs += usize::from(hand_wrong > 0);
            stats.reserve_differs += usize::from(reserve_wrong > 0);
            stats.reserve_wrong_cards += reserve_wrong;
            let failed = !report.passed();
            if let Some(name) = &sample.opponent_deck {
                let row = stats.by_deck.entry(name.clone()).or_default();
                row.made += 1;
                row.failed += usize::from(failed);
                row.reserve_differs += usize::from(reserve_wrong > 0);
                row.reserve_wrong_cards += reserve_wrong;
                for failure in &report.failures {
                    *row.failures
                        .entry(format!("{:?}", failure.kind))
                        .or_default() += 1;
                }
            }
            stats.add(&report, &kinds);
        }
        Err(GenerateError::PriorExhausted) => stats.exhausted += 1,
        Err(GenerateError::NoHistory) => stats.no_history += 1,
        Err(GenerateError::LimitReached) => stats.limit += 1,
    }
}

fn mean(times: &[Duration]) -> Duration {
    times.iter().sum::<Duration>() / u32::try_from(times.len().max(1)).unwrap_or(u32::MAX)
}

/// `truth` にあって `made` に無いカードの枚数（多重集合の差）。
fn wrong_cards(truth: &[ReserveCard], made: &[ReserveCard]) -> usize {
    let mut counts: BTreeMap<CardId, usize> = BTreeMap::new();
    for card in made {
        *counts.entry(card.card()).or_default() += 1;
    }
    let mut wrong = 0;
    for card in truth {
        match counts.get_mut(&card.card()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => wrong += 1,
        }
    }
    wrong
}

/// 区切りごとにMCTSで1手を選ぶ時間（`--iters 200 --candidates 4`）と候補なしで指した手の数を測る。
fn measure_mcts(db: &CardDb, samples: &[Sample]) {
    println!("\nMCTS one move (--iters 200 --candidates 4)");
    for &threshold in &THRESHOLDS {
        let mut times = Vec::new();
        let mut blind_moves = 0;
        for sample in samples.iter().filter(|s| s.threshold == threshold) {
            let config = MctsConfig {
                iterations: 200,
                candidates: 4,
                ..MctsConfig::default()
            };
            let mut agent = MctsAgent::new(1, config);
            let start = Instant::now();
            std::hint::black_box(agent.act(db, &sample.game));
            times.push(start.elapsed());
            blind_moves += agent.blind_moves();
        }
        let mean = times.iter().sum::<Duration>() / u32::try_from(times.len().max(1)).expect("few");
        println!(
            "  at move {threshold}: n {} mean {} median {} p95 {} | blind moves {blind_moves}",
            times.len(),
            fmt_ms(mean),
            fmt_ms(percentile(&mut times, 0.5)),
            fmt_ms(percentile(&mut times, 0.95))
        );
    }
}

/// 相手のデッキごとの内訳。
#[derive(Default)]
struct DeckRow {
    made: usize,
    failed: usize,
    reserve_differs: usize,
    reserve_wrong_cards: usize,
    failures: BTreeMap<String, usize>,
}

#[derive(Default)]
struct Stats {
    hand_differs: usize,
    reserve_differs: usize,
    reserve_wrong_cards: usize,
    by_deck: BTreeMap<String, DeckRow>,
    n: usize,
    exhausted: usize,
    made: usize,
    failed: usize,
    no_history: usize,
    limit: usize,
    first_pass: usize,
    max_restarts: usize,
    truth_ages: PlayAges,
    candidate_ages: PlayAges,
    failed_without_play_values: usize,
    unit_private_differs: usize,
    with_unchecked: usize,
    unchecked: BTreeMap<String, usize>,
    approximations: BTreeMap<String, usize>,
    failures: BTreeMap<String, usize>,
    failure_sets: BTreeMap<String, usize>,
    times_one: Vec<Duration>,
    times_four: Vec<Duration>,
}

impl Stats {
    fn add(&mut self, report: &CheckReport, approximations: &[String]) {
        self.made += 1;
        if !report.passed() {
            self.failed += 1;
            let mut kinds: Vec<String> = report
                .failures
                .iter()
                .map(|f| format!("{:?}", f.kind))
                .collect();
            kinds.sort();
            kinds.dedup();
            // 払ったPPと場に出た値の検査を除いた落ちた率の分子。
            if kinds.iter().any(|k| k != "Payment" && k != "EntryValues") {
                self.failed_without_play_values += 1;
            }
            *self.failure_sets.entry(kinds.join("+")).or_default() += 1;
            for kind in kinds {
                *self.failures.entry(kind).or_default() += 1;
            }
        }
        if !report.unchecked.is_empty() {
            self.with_unchecked += 1;
        }
        for u in &report.unchecked {
            *self.unchecked.entry(format!("{:?}", u.kind)).or_default() += 1;
        }
        for a in approximations {
            *self.approximations.entry(a.clone()).or_default() += 1;
        }
    }

    fn print(&mut self, threshold: usize) {
        let rate = |k: usize, n: usize| {
            if n == 0 {
                0.0
            } else {
                100.0 * k as f64 / n as f64
            }
        };
        println!(
            "move {threshold}: n {} made {} | not made: exhausted {} no history {} limit {} ({:.2}% of samples) | failed {} ({:.2}%, Wilson95 upper {:.2}%) | with unchecked {} ({:.1}%)",
            self.n,
            self.made,
            self.exhausted,
            self.no_history,
            self.limit,
            rate(self.exhausted + self.no_history + self.limit, self.n),
            self.failed,
            rate(self.failed, self.made),
            100.0 * wilson_upper(self.failed, self.made),
            self.with_unchecked,
            rate(self.with_unchecked, self.made)
        );
        println!(
            "  without restart {} ({:.1}%) | max restarts {}",
            self.first_pass,
            rate(self.first_pass, self.made),
            self.max_restarts
        );
        println!(
            "  failed without Payment/EntryValues {} ({:.2}%, Wilson95 upper {:.2}%) | opponent unit private fields differ from the truth {} ({:.1}%)",
            self.failed_without_play_values,
            rate(self.failed_without_play_values, self.made),
            100.0 * wilson_upper(self.failed_without_play_values, self.made),
            self.unit_private_differs,
            rate(self.unit_private_differs, self.made)
        );
        println!(
            "  opponent cards differ from the truth: hand {} ({:.1}%) | hand+deck {} ({:.1}%), {:.2} wrong cards per candidate",
            self.hand_differs,
            rate(self.hand_differs, self.made),
            self.reserve_differs,
            rate(self.reserve_differs, self.made),
            self.reserve_wrong_cards as f64 / self.made.max(1) as f64
        );
        println!(
            "  cards the opponent played from hand, by cards drawn between arriving in hand and being played:"
        );
        for (label, ages) in [
            ("truth", self.truth_ages),
            ("candidate", self.candidate_ages),
        ] {
            println!("    {label:<9} {}", fmt_ages(ages));
        }
        println!("  failures by kind: {:?}", self.failures);
        println!("  failure sets: {:?}", self.failure_sets);
        println!("  unchecked by kind: {:?}", self.unchecked);
        println!("  approximations by kind: {:?}", self.approximations);
        println!(
            "  time one candidate: median {} p95 {} mean {} | four: median {} p95 {}",
            fmt_ms(percentile(&mut self.times_one, 0.5)),
            fmt_ms(percentile(&mut self.times_one, 0.95)),
            fmt_ms(mean(&self.times_one)),
            fmt_ms(percentile(&mut self.times_four, 0.5)),
            fmt_ms(percentile(&mut self.times_four, 0.95)),
        );
        for (name, row) in &self.by_deck {
            println!(
                "  against {name}: made {} failed {} ({:.2}%, Wilson95 upper {:.2}%) | hand+deck differ {} ({:.1}%), {:.2} wrong cards per candidate | {:?}",
                row.made,
                row.failed,
                rate(row.failed, row.made),
                100.0 * wilson_upper(row.failed, row.made),
                row.reserve_differs,
                rate(row.reserve_differs, row.made),
                row.reserve_wrong_cards as f64 / row.made.max(1) as f64,
                row.failures
            );
        }
    }
}

/// 引いた時期の内訳を1行にまとめる。割合の分母は手札からプレイしたカードの総数。
fn fmt_ages(ages: PlayAges) -> String {
    let total = ages.total();
    let share = |k: usize| format!("{k} ({:.1}%)", 100.0 * k as f64 / total.max(1) as f64);
    let mut line = format!(
        "total {total} | 0 (just drawn) {} | 1 {} | 2-3 {} | 4+ {} | initial hand {} | not drawn {}",
        share(ages.latest),
        share(ages.one),
        share(ages.two_or_three),
        share(ages.four_or_more),
        share(ages.initial),
        share(ages.not_drawn),
    );
    // 手札に加わった記録が無いカードは、該当するものがある場合だけ表示する。
    if ages.untracked > 0 {
        line.push_str(&format!(" | untracked {}", share(ages.untracked)));
    }
    line
}

fn percentile(times: &mut [Duration], p: f64) -> Duration {
    if times.is_empty() {
        return Duration::ZERO;
    }
    times.sort();
    times[((times.len() - 1) as f64 * p).round() as usize]
}

fn fmt_ms(d: Duration) -> String {
    format!("{:.3} ms", d.as_secs_f64() * 1000.0)
}

/// Wilson の95%区間の上界。
fn wilson_upper(k: usize, n: usize) -> f64 {
    if n == 0 {
        return 1.0;
    }
    let z = 1.96f64;
    let n = n as f64;
    let p = k as f64 / n;
    (p + z * z / (2.0 * n) + z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt())
        / (1.0 + z * z / n)
}

/// カンマ区切りの1項目。前後の空白は捨てる。
fn trimmed(raw: &str) -> Result<String, String> {
    Ok(raw.trim().to_string())
}
