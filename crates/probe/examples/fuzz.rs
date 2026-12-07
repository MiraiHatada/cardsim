//! 長く回すルールの fuzz。
//! リポジトリのルートで `cargo run -p cardsim-probe --release --example fuzz -- [games] [--seed N] [--jobs N] [--no-illegal] [--no-replay] [--mcts]`。
//! `--mcts` は両者を小さい反復のMCTSにする（既定はランダムと貪欲法）。
//! `--jobs` はワーカーの数（既定は利用できる並列数。局数を超えない）。
//! `--decks <dir>` はランダムなデッキの代わりに、そのディレクトリのデッキの組を順に回す。
//! `--rotation-only` はデッキの元をローテーションのカードだけに絞る。
//! `--set N` は弾Nのカードをデッキに入りやすくする（重みは `fuzz::SET_WEIGHT` 倍）。
//! カードの数値はビルドのカードIDテーブルから読むので、取得したデータは要らない。
//! 対局は seed の `N..N+games` を使う。
//! 落ちた seed は `--seed <seed> 1` で1局だけ回し直せる。
//!
//! 回っている間は、30秒ごとの経過を標準エラーに出す。
//! 落ちた局は見つけた時点で1行を標準エラーに出すので、途中で止められても落ちた seed がログに残る。
//! 最後に `totals:` の1行を標準出力に出す。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use clap::Parser;

use cardsim_core::{CardId, CardSet, Class, Rng};
use cardsim_files::list_decks;
use cardsim_probe::fuzz::{self, Failure, FuzzOptions, Policy, Setup};

/// ワーカーごとの集計。
struct Totals {
    steps: usize,
    turns: u64,
    greedy: usize,
    failures: Vec<Failure>,
    replay_checks: usize,
    events: usize,
    favored_cards: usize,
}

/// 経過を出す間隔。
const PROGRESS_INTERVAL: Duration = Duration::from_secs(30);

/// ワーカーのスレッドが共有する、済んだ局と落ちた局の数。
struct Progress {
    games: u64,
    done: AtomicU64,
    failing: AtomicU64,
}

impl Progress {
    fn new(games: u64) -> Self {
        Self {
            games,
            done: AtomicU64::new(0),
            failing: AtomicU64::new(0),
        }
    }

    fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    fn failing(&self) -> u64 {
        self.failing.load(Ordering::Relaxed)
    }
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
            Err(RecvTimeoutError::Timeout) => eprintln!(
                "{}",
                progress_line(
                    progress.done(),
                    progress.games,
                    progress.failing(),
                    start.elapsed()
                )
            ),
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

/// 集計の1行。`pnpm ward fuzz` が `summary.txt` に写す。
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
        help = "Play with MCTS of few iterations on both sides (default: random and greedy)"
    )]
    mcts: bool,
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
        mcts,
        rotation_only,
        set,
        decks: decks_dir,
    } = Cli::parse();
    let opts = FuzzOptions {
        check_illegal: !no_illegal,
        check_replay: !no_replay,
        ..FuzzOptions::default()
    };
    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let db = table.to_card_db();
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
    let available = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1) as u64;
    let workers = jobs.unwrap_or(available).min(games.max(1));
    // 既定のフックを黙らせる。panic は seed つきの失敗として報告する。
    std::panic::set_hook(Box::new(|_| {}));
    let start = Instant::now();
    let progress = Progress::new(games);
    let (stop_tx, stop_rx) = mpsc::channel();
    let (db, opts) = (&db, &opts);
    let results: Vec<Totals> = std::thread::scope(|s| {
        let progress = &progress;
        s.spawn(move || report_progress(progress, stop_rx, start));
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                s.spawn(move || {
                    let (mut steps, mut turns, mut greedy, mut failures) = (0, 0, 0, Vec::new());
                    let mut replay_checks = 0usize;
                    let mut events = 0usize;
                    let mut favored_cards = 0usize;
                    for g in (w..games).step_by(workers as usize) {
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
                            favored_cards += setup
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
                        greedy += setup
                            .policies
                            .iter()
                            .filter(|&&p| p == Policy::Greedy)
                            .count();
                        match fuzz::run_catching(db, &setup, opts) {
                            Ok(sum) => {
                                steps += sum.steps;
                                turns += u64::from(sum.turns);
                                replay_checks += sum.replay_checks;
                                events += sum.events;
                            }
                            Err(f) => {
                                // 止められても落ちた seed がログに残るよう、見つけた時点で出す。
                                eprintln!("  {f}");
                                progress.failing.fetch_add(1, Ordering::Relaxed);
                                failures.push(f);
                            }
                        }
                        progress.done.fetch_add(1, Ordering::Relaxed);
                    }
                    Totals {
                        steps,
                        turns,
                        greedy,
                        failures,
                        replay_checks,
                        events,
                        favored_cards,
                    }
                })
            })
            .collect();
        let results = handles
            .into_iter()
            .map(|h| h.join().expect("worker"))
            .collect();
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
    println!("{} failing games", failures.len());
    for f in failures.iter().take(20) {
        println!("  {f}");
    }
    println!("{}", totals_line(games, steps, turns, failures.len(), secs));
    if !failures.is_empty() {
        std::process::exit(1);
    }
}
