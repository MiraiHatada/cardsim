//! 長く回すルールの fuzz。
//! リポジトリのルートで `cargo run -p cardsim-probe --release --example fuzz -- [games] [--seed N] [--jobs N] [--no-illegal] [--no-replay] [--follow-every] [--mcts] [--hidden]`。
//! `--follow-every` を指定すると毎手、本当の経歴をたどる（既定は8手に1回）。
//! 1回目は指定の有無にかかわらず毎手、両席で検査用の候補を作り、上限に達した回数を出す。
//! 2回目はエージェントにもう一度手を選ばせ、手の並びと最終状態が1回目と一致するか確かめる。
//! `--mcts` は両者を小さい反復のMCTSにする（既定はランダムと貪欲法）。
//! `--hidden` は中身を抜いた盤面と詰めた盤面を毎手突き合わせる。
//! `--jobs` はワーカーの数（既定は利用できる並列数。局数を超えない）。
//! `--decks <dir>` はランダムなデッキの代わりに、そのディレクトリのデッキの組を順に回す。
//! `--rotation-only` はデッキの元をローテーションのカードだけに絞る。
//! `--set N` は弾Nのカードをデッキに入りやすくする（重みは `fuzz::SET_WEIGHT` 倍）。
//! カードの数値はビルドのカードIDテーブルから読むので、取得したデータは要らない。
//! 対局は seed の `N..N+games` を使う。
//! 落ちた seed は `--seed <seed> 1` で1局だけ回し直せる。
//!
//! 回っている間は、30秒ごとの経過を標準エラーに出し、30秒を超えて続いている局の seed と秒数を添える。
//! 落ちた局は見つけた時点で1行を標準エラーに出すので、途中で止められても落ちた seed がログに残る。
//! 最後に8秒を超えた局数と合計時間、遅い局の seed と秒数、`totals:` の行を標準出力に出す。
//! `pnpm ward fuzz` はこれらの行と `candidates:` の行（`--hidden` では出さない）を `summary.txt` に写す。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use clap::Parser;

use cardsim_core::{CardId, CardSet, Class, Rng};
use cardsim_files::list_decks;
use cardsim_probe::fuzz::{
    self, CandidateStats, Failure, Follow, FollowStats, FuzzOptions, ObservationCheck, Policy,
    Setup,
};
use cardsim_probe::hidden::{self, HiddenCounts};

/// ワーカーごとの集計。合計値は加算の順序に依存しない。`failures` は全ワーカーの分をまとめて seed の昇順に並べる。
#[derive(Default)]
struct Totals {
    steps: usize,
    turns: u64,
    greedy: usize,
    failures: Vec<Failure>,
    replay_checks: usize,
    events: usize,
    favored_cards: usize,
    follow: FollowStats,
    candidates: CandidateStats,
    check: Option<ObservationCheck>,
}

/// `--hidden` の集計。
#[derive(Default)]
struct HiddenTotals {
    steps: usize,
    turns: u64,
    failures: Vec<Failure>,
    counts: BTreeMap<&'static str, HiddenCounts>,
}

/// 経過を出す間隔。
const PROGRESS_INTERVAL: Duration = Duration::from_secs(30);

/// この時間を超えた局は、最後に数と合計の秒数を出す。
const SLOW_GAME: Duration = Duration::from_secs(8);

/// 最後に所要時間の長い順に表示する局数の上限。
const SLOWEST: usize = 5;

/// ワーカーのスレッドが共有する、局の進み具合。
struct Progress {
    games: u64,
    done: AtomicU64,
    failing: AtomicU64,
    clock: Mutex<Clock>,
}

/// 局ごとの時間。
#[derive(Default)]
struct Clock {
    /// 進行中の局の seed と開始時刻。
    running: BTreeMap<u64, Instant>,
    /// 終了した局の所要時間と seed。
    finished: Vec<(Duration, u64)>,
}

impl Progress {
    fn new(games: u64) -> Self {
        Self {
            games,
            done: AtomicU64::new(0),
            failing: AtomicU64::new(0),
            clock: Mutex::default(),
        }
    }

    fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    fn failing(&self) -> u64 {
        self.failing.load(Ordering::Relaxed)
    }

    fn clock(&self) -> std::sync::MutexGuard<'_, Clock> {
        self.clock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `seed` の局を始める。
    fn begin(&self, seed: u64) {
        self.clock().running.insert(seed, Instant::now());
    }

    /// `seed` の局を終える。
    fn end(&self, seed: u64) {
        let mut clock = self.clock();
        if let Some(start) = clock.running.remove(&seed) {
            clock.finished.push((start.elapsed(), seed));
        }
        drop(clock);
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    /// `limit` を超えて続いている局の行。長い順。無ければ `None`。
    fn running_line(&self, limit: Duration) -> Option<String> {
        let games: Vec<(Duration, u64)> = self
            .clock()
            .running
            .iter()
            .map(|(&seed, start)| (start.elapsed(), seed))
            .filter(|&(elapsed, _)| elapsed > limit)
            .collect();
        (!games.is_empty()).then(|| format!("running: {}", slowest(games, usize::MAX)))
    }

    /// [`SLOW_GAME`] を超えた局数と合計時間を1行目に、所要時間の長い順に最大 `SLOWEST` 局を2行目に出す。
    /// `pnpm ward fuzz` はどちらも `summary.txt` に写す。
    fn timing_lines(&self) -> [String; 2] {
        let finished = self.clock().finished.clone();
        let slow = finished.iter().filter(|&&(elapsed, _)| elapsed > SLOW_GAME);
        let count = slow.clone().count();
        let total: Duration = slow.map(|&(elapsed, _)| elapsed).sum();
        [
            format!(
                "games over {} s: {count}, {:.1} s in total",
                SLOW_GAME.as_secs(),
                total.as_secs_f64()
            ),
            format!("slowest games: {}", slowest(finished, SLOWEST)),
        ]
    }
}

/// 時間の長い順に `limit` 局の seed と秒数を並べる。
fn slowest(mut games: Vec<(Duration, u64)>, limit: usize) -> String {
    games.sort_unstable_by(|a, b| b.cmp(a));
    games
        .iter()
        .take(limit)
        .map(|&(elapsed, seed)| format!("seed {seed} {:.1} s", elapsed.as_secs_f64()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// 一定の間隔で経過を標準エラーに出す。`stop` を受け取るか、送り手が消えたら終わる。
fn report_progress(
    progress: &Progress,
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the reporting thread owns the receiver; a shared reference is not `Send`"
    )]
    stop: mpsc::Receiver<()>,
    start: Instant,
) {
    loop {
        match stop.recv_timeout(PROGRESS_INTERVAL) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                eprintln!(
                    "{}",
                    progress_line(
                        progress.done(),
                        progress.games,
                        progress.failing(),
                        start.elapsed()
                    )
                );
                if let Some(line) = progress.running_line(PROGRESS_INTERVAL) {
                    eprintln!("{line}");
                }
            }
        }
    }
}

/// 経過の1行。残りの見込みは、局あたりの平均の経過時間（経過時間 ÷ 済んだ局数）に残りの局数を掛けて出す。
fn progress_line(done: u64, games: u64, failing: u64, elapsed: Duration) -> String {
    let remaining = games.saturating_sub(done);
    let left = if done == 0 {
        "remaining unknown".to_string()
    } else {
        let seconds = (elapsed.as_secs_f64() * remaining as f64 / done as f64).ceil();
        format!("about {seconds:.0} s left")
    };
    format!(
        "progress: {done}/{games} games, {failing} failing, {:.0} s elapsed, {left}",
        elapsed.as_secs_f64()
    )
}

/// 各回の集計。`pnpm ward fuzz` が `summary.txt` に写す。
fn totals_line(games: u64, steps: usize, turns: u64, failing: usize, seconds: f64) -> String {
    format!(
        "totals: games={games} actions={steps} turns={turns} failing={failing} seconds={seconds:.1}"
    )
}

#[derive(Parser)]
#[command(
    about = "Runs the rule fuzz for a long time. Games use the seeds N..N+games; a failed seed can be replayed alone with `--seed <seed> 1`"
)]
struct Cli {
    #[arg(value_name = "games", default_value_t = 2000, value_parser = clap::value_parser!(u64).range(1..), help = "Number of games (at least 1)")]
    games: u64,
    #[arg(long, value_name = "N", default_value_t = 0, help = "First seed")]
    seed: u64,
    #[arg(
        long,
        value_name = "N",
        value_parser = clap::value_parser!(u64).range(1..),
        help = "Number of worker threads (default: the available parallelism)"
    )]
    jobs: Option<u64>,
    #[arg(long, help = "Skip the check of illegal actions")]
    no_illegal: bool,
    #[arg(long, help = "Skip the replay check")]
    no_replay: bool,
    #[arg(
        long,
        help = "Follow the true history at every position (default: one in eight)"
    )]
    follow_every: bool,
    #[arg(
        long,
        help = "Play with MCTS of few iterations on both sides (default: random and greedy)"
    )]
    mcts: bool,
    #[arg(
        long,
        conflicts_with_all = ["no_illegal", "no_replay", "follow_every", "mcts", "rotation_only", "set", "decks"],
        help = "Compare hidden boards with the boards with the hidden cards filled in"
    )]
    hidden: bool,
    #[arg(
        long,
        conflicts_with = "decks",
        help = "Restrict the source of the decks to the cards in the rotation"
    )]
    rotation_only: bool,
    #[arg(
        long,
        value_name = "N",
        conflicts_with = "decks",
        help = "Make the cards of set N likelier to enter the decks (weight `fuzz::SET_WEIGHT` times)"
    )]
    set: Option<u8>,
    #[arg(
        long,
        value_name = "dir",
        help = "Play the pairs of decks of this directory in turn instead of random decks"
    )]
    decks: Option<String>,
}

fn main() {
    let Cli {
        games,
        seed,
        jobs,
        no_illegal,
        no_replay,
        follow_every,
        mcts,
        hidden,
        rotation_only,
        set,
        decks: decks_dir,
    } = Cli::parse();
    let opts = FuzzOptions {
        check_illegal: !no_illegal,
        check_replay: !no_replay,
        follow: if follow_every {
            Follow::Every
        } else {
            Follow::Thinned
        },
        ..FuzzOptions::default()
    };
    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let db = table.to_card_db();
    let available = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1) as u64;
    let workers = jobs.unwrap_or(available).min(games.max(1));
    if hidden {
        // 既定のフックを黙らせる。panic は seed つきの失敗として報告する。
        std::panic::set_hook(Box::new(|_| {}));
        let start = Instant::now();
        let progress = Progress::new(games);
        let (stop_tx, stop_rx) = mpsc::channel();
        let db = &db;
        let results: Vec<HiddenTotals> = std::thread::scope(|s| {
            let progress = &progress;
            s.spawn(move || report_progress(progress, stop_rx, start));
            let results = fuzz::deal_games(games, workers, |totals: &mut HiddenTotals, g| {
                progress.begin(seed + g);
                match hidden::compare_game_catching(db, seed + g, 1) {
                    Ok(sum) => {
                        totals.steps += sum.steps;
                        totals.turns += u64::from(sum.turns);
                        for (kind, counts) in sum.counts {
                            let total = totals.counts.entry(kind).or_default();
                            total.passed += counts.passed;
                            total.stopped += counts.stopped;
                        }
                    }
                    Err(f) => {
                        eprintln!("  {f}");
                        progress.failing.fetch_add(1, Ordering::Relaxed);
                        totals.failures.push(f);
                    }
                }
                progress.end(seed + g);
            });
            let _ = stop_tx.send(());
            results
        });
        let _ = std::panic::take_hook();
        let steps: usize = results.iter().map(|r| r.steps).sum();
        let turns: u64 = results.iter().map(|r| r.turns).sum();
        let mut counts: BTreeMap<&'static str, HiddenCounts> = BTreeMap::new();
        for result in &results {
            for (&kind, c) in &result.counts {
                let total = counts.entry(kind).or_default();
                total.passed += c.passed;
                total.stopped += c.stopped;
            }
        }
        let mut failures: Vec<Failure> = results.into_iter().flat_map(|r| r.failures).collect();
        failures.sort_by_key(|f| f.seed);
        let secs = start.elapsed().as_secs_f64();
        println!(
            "{games} hidden games (seeds {seed}..{}), {steps} actions, {turns} turns, {secs:.1} s",
            seed + games
        );
        for (kind, c) in &counts {
            let total = c.passed + c.stopped;
            println!(
                "{kind}: {} of {total} stopped ({:.1}%)",
                c.stopped,
                f64::from(c.stopped) * 100.0 / f64::from(total)
            );
        }
        println!("{} failing games", failures.len());
        for f in failures.iter().take(20) {
            println!("  {f}");
        }
        for line in progress.timing_lines() {
            println!("{line}");
        }
        println!("{}", totals_line(games, steps, turns, failures.len(), secs));
        if !failures.is_empty() {
            std::process::exit(1);
        }
        return;
    }
    let decks: Vec<Vec<CardId>> = decks_dir
        .iter()
        .flat_map(|dir| {
            list_decks(Path::new(dir))
                .expect("the deck directory")
                .into_iter()
                .map(|(_, deck)| deck.deck_list().expand())
                .collect::<Vec<_>>()
        })
        .collect();
    let decks = &decks;
    let favored = set.map(|n| table.card_set(n));
    let rotation = rotation_only
        .then(|| cardsim_cards::legal_cards_in(CardSet::new(table.latest_card_set()), &table));
    let pools: Vec<Vec<CardId>> = fuzz::CLASSES
        .iter()
        .map(|&class| {
            let mut pool = fuzz::card_pool(&db, class);
            if let Some(rotation) = &rotation {
                pool.retain(|&id| rotation.contains(&id));
            }
            if let Some(card_set) = &favored {
                pool = fuzz::weight_pool(&pool, card_set, fuzz::SET_WEIGHT);
            }
            pool
        })
        .collect();
    let pools = &pools;
    let favored = &favored;
    // デッキの読み込みで panic したときに理由を表示するため、読み込み後にフックを無効にする。
    std::panic::set_hook(Box::new(|_| {}));
    let start = Instant::now();
    let progress = Progress::new(games);
    let (stop_tx, stop_rx) = mpsc::channel();
    let (db, opts) = (&db, &opts);
    let results: Vec<Totals> = std::thread::scope(|s| {
        let progress = &progress;
        s.spawn(move || report_progress(progress, stop_rx, start));
        let results = fuzz::deal_games(games, workers, |totals: &mut Totals, g| {
            progress.begin(seed + g);
            let mut setup = if mcts {
                Setup::mcts_from_seed(db, seed + g)
            } else {
                Setup::from_seed(db, seed + g)
            };
            // 候補を絞るか重みを付けたときは、その候補でデッキを組み直す。
            if rotation_only || favored.is_some() {
                let mut rng = Rng::new((seed + g) ^ 0xD3C0_0D3C);
                setup.decks = setup.classes.map(|class| {
                    let index = fuzz::CLASSES
                        .iter()
                        .position(|&c| c == class)
                        .expect("a class of the pool");
                    fuzz::random_deck(db, &pools[index], &mut rng)
                });
            }
            if let Some(card_set) = favored {
                totals.favored_cards += setup
                    .decks
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|id| card_set.contains(id))
                    .count();
            }
            // デッキの組を対局の番号で順に回す。
            if !decks.is_empty() {
                let n = decks.len() as u64;
                let (a, b) = ((g % n) as usize, ((g / n) % n) as usize);
                setup.decks = [decks[a].clone(), decks[b].clone()];
                setup.classes = [a, b].map(|i| {
                    decks[i]
                        .iter()
                        .map(|&c| db.get(c).class)
                        .find(|&c| c != Class::Neutral)
                        .unwrap_or(Class::Neutral)
                });
            }
            totals.greedy += setup
                .policies
                .iter()
                .filter(|&&p| p == Policy::Greedy)
                .count();
            let check = totals
                .check
                .get_or_insert_with(|| ObservationCheck::new(db));
            match fuzz::run_catching(db, &setup, opts, check) {
                Ok(sum) => {
                    totals.steps += sum.steps;
                    totals.turns += u64::from(sum.turns);
                    totals.replay_checks += sum.replay_checks;
                    totals.events += sum.events;
                    totals.follow.add(&sum.follow);
                    totals.candidates.add(&sum.candidates);
                }
                Err(f) => {
                    // 止められても落ちた seed がログに残るよう、見つけた時点で出す。
                    eprintln!("  {f}");
                    progress.failing.fetch_add(1, Ordering::Relaxed);
                    totals.failures.push(f);
                }
            }
            progress.end(seed + g);
        });
        let _ = stop_tx.send(());
        results
    });
    let _ = std::panic::take_hook();

    let steps: usize = results.iter().map(|r| r.steps).sum();
    let turns: u64 = results.iter().map(|r| r.turns).sum();
    let greedy: usize = results.iter().map(|r| r.greedy).sum();
    let replay_checks: usize = results.iter().map(|r| r.replay_checks).sum();
    let events: usize = results.iter().map(|r| r.events).sum();
    let favored_cards: usize = results.iter().map(|r| r.favored_cards).sum();
    let mut follow = FollowStats::default();
    let mut candidates = CandidateStats::default();
    for result in &results {
        follow.add(&result.follow);
        candidates.add(&result.candidates);
    }
    let mut failures: Vec<Failure> = results.into_iter().flat_map(|r| r.failures).collect();
    failures.sort_by_key(|f| f.seed);
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{games} games (seeds {seed}..{}), {steps} actions, {turns} turns, {greedy}/{} greedy seats, \
         illegal check {}, replay check {}, {secs:.1} s",
        seed + games,
        games * 2,
        opts.check_illegal,
        opts.check_replay
    );
    println!(
        "replay checks: {replay_checks}, events in the last board: {events} ({} per game)",
        events / games as usize
    );
    if favored.is_some() {
        println!(
            "set cards in the decks: {:.1} per game",
            favored_cards as f64 / games as f64
        );
    }
    println!(
        "followed histories: {} positions, approximated {:?}, floored {:?}, unplaceable {:?}",
        follow.positions, follow.approximated, follow.floored, follow.unplaceable
    );
    println!(
        "candidates: {} of {} hit the limit",
        candidates.limits, candidates.attempted
    );
    println!("{} failing games", failures.len());
    for f in failures.iter().take(20) {
        println!("  {f}");
    }
    for line in progress.timing_lines() {
        println!("{line}");
    }
    println!("{}", totals_line(games, steps, turns, failures.len(), secs));
    if !failures.is_empty() {
        std::process::exit(1);
    }
}
