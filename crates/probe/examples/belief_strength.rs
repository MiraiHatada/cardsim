//! 貪欲法のルートを候補にしたときの強さの比較：
//! `cargo run -p cardsim-probe --release --example belief_strength -- [--games N] [--matches m,x] [--iters N] [--candidates N] [--seed S]`
//!
//! 対局は2つ。いずれも勝率は先に書いた側（主体）のもの。引き分けは0.5勝。
//! - m：MCTSと候補4つの貪欲法の対局。
//! - x：MCTSどうし（どちらも候補をルートにする）の対局。
//!
//! デッキは `fixtures/decks/env04/r2/` の8つ（`forest_rhinoceus` を除く）の異なる2つの組（28組）。
//! 主体が持つ側と席は対局の番号で均等に割り振る。
//! 全局を独立な seed で打ち、対局どうしで seed を重ねない。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use clap::Parser;

use cardsim_core::{Action, CardDb, CardId, Game, Outcome, Phase, Seat};
use cardsim_deckcheck::card_definition_ids;
use cardsim_eumenides::{Agent, DeckBelief, GreedyAgent, GreedyConfig, MctsAgent, MctsConfig};
use cardsim_files::{DataDirs, list_decks};
use cardsim_probe::parse_environment;

const MAX_STEPS: usize = 5000;

/// 対局の片方の指し手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 候補をルートにする貪欲法。
    Greedy,
    /// 候補をルートにするMCTS。
    Mcts,
}

struct Spec {
    name: &'static str,
    subject: Kind,
    opponent: Kind,
    games: u64,
    /// 対局の seed の始まり。対局どうしで重ならないように離す。
    seed_base: u64,
}

fn specs(games: Option<u64>) -> Vec<Spec> {
    vec![
        Spec {
            name: "m",
            subject: Kind::Mcts,
            opponent: Kind::Greedy,
            games: games.unwrap_or(1000),
            seed_base: 7_000_000,
        },
        Spec {
            name: "x",
            subject: Kind::Mcts,
            opponent: Kind::Mcts,
            games: games.unwrap_or(1000),
            seed_base: 8_000_000,
        },
    ]
}

/// 1局の割り振り。席と持つデッキの4通りを対局の番号で回す。
#[derive(Clone, Copy)]
struct Cell {
    pair: usize,
    subject_a: bool,
    subject_seat: Seat,
}

/// 8つのデッキから異なる2つを選ぶ28組の、`index` 番目。
fn pair_of(mut index: usize) -> (usize, usize) {
    for a in 0..8usize {
        for b in (a + 1)..8 {
            if index == 0 {
                return (a, b);
            }
            index -= 1;
        }
    }
    unreachable!("28 pairs")
}

fn cell_of(index: u64) -> Cell {
    Cell {
        pair: ((index / 4) % 28) as usize,
        subject_a: index.is_multiple_of(2),
        subject_seat: if (index / 2).is_multiple_of(2) {
            Seat::First
        } else {
            Seat::Second
        },
    }
}

/// `act` の時間を測る。合法手が1通りしかないときとマリガンは測らない。
struct Timed {
    inner: Box<dyn Agent>,
    millis: Vec<f32>,
}

impl Timed {
    fn new(inner: Box<dyn Agent>) -> Self {
        Self {
            inner,
            millis: Vec::new(),
        }
    }

    fn act(&mut self, db: &CardDb, game: &Game) -> Action {
        let searched =
            !matches!(game.phase, Phase::Mulligan(_)) && game.legal_actions(db).len() > 1;
        let start = Instant::now();
        let action = self.inner.act(db, game);
        if searched {
            self.millis.push(start.elapsed().as_secs_f32() * 1000.0);
        }
        action
    }
}

struct Setup {
    db: CardDb,
    iterations: usize,
    candidates: usize,
}

impl Setup {
    fn agent(&self, kind: Kind, seed: u64, candidates: usize) -> Box<dyn Agent> {
        match kind {
            Kind::Greedy => Box::new(GreedyAgent::with_config(
                seed,
                GreedyConfig {
                    candidates,
                    ..GreedyConfig::default()
                },
            )),
            Kind::Mcts => Box::new(MctsAgent::new(
                seed,
                MctsConfig {
                    iterations: self.iterations,
                    candidates: self.candidates,
                    deck_belief: DeckBelief::OpenList,
                    ..MctsConfig::default()
                },
            )),
        }
    }
}

/// 1局の結果。
struct GameResult {
    pair: usize,
    subject_a: bool,
    subject_seat: Seat,
    /// 主体の得点（勝ち1・引き分け0.5・負け0）。
    score: f64,
    finished: bool,
    subject_millis: Vec<f32>,
    opponent_millis: Vec<f32>,
    /// 候補を作れず、合法手から一様に選んだ手の数。
    subject_blind: u64,
    opponent_blind: u64,
}

fn play(setup: &Setup, spec: &Spec, index: u64, decks: &[Vec<CardId>]) -> GameResult {
    let cell = cell_of(index);
    let (a, b) = pair_of(cell.pair);
    let (subject_deck, opponent_deck) = if cell.subject_a {
        (decks[a].clone(), decks[b].clone())
    } else {
        (decks[b].clone(), decks[a].clone())
    };
    let seed = spec.seed_base + index;
    let mut seats = [Vec::new(), Vec::new()];
    seats[cell.subject_seat.index()] = subject_deck.clone();
    seats[cell.subject_seat.other().index()] = opponent_deck.clone();
    let mut game = Game::new(&setup.db, seats, seed).expect("valid decks");
    let subject = setup.agent(spec.subject, seed * 2, setup.candidates);
    let opponent = setup.agent(spec.opponent, seed * 2 + 1, setup.candidates);
    let (subject_index, opponent_index) =
        (cell.subject_seat.index(), cell.subject_seat.other().index());
    let mut agents: [Option<Timed>; 2] = [None, None];
    agents[subject_index] = Some(Timed::new(subject));
    agents[opponent_index] = Some(Timed::new(opponent));
    let mut agents = agents.map(|a| a.expect("both seats have an agent"));
    for _ in 0..MAX_STEPS {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        let action = agents[seat.index()].act(&setup.db, &game);
        game.step(&setup.db, action).expect("a legal action");
    }
    let [first, second] = agents;
    let (subject_agent, opponent_agent) = if subject_index == 0 {
        (first, second)
    } else {
        (second, first)
    };
    let (score, finished) = match game.phase {
        Phase::Over(Outcome::Win(winner)) => (
            if winner == cell.subject_seat {
                1.0
            } else {
                0.0
            },
            true,
        ),
        Phase::Over(Outcome::Draw) => (0.5, true),
        _ => (0.5, false),
    };
    GameResult {
        pair: cell.pair,
        subject_a: cell.subject_a,
        subject_seat: cell.subject_seat,
        score,
        finished,
        subject_blind: u64::from(subject_agent.inner.blind_moves()),
        opponent_blind: u64::from(opponent_agent.inner.blind_moves()),
        subject_millis: subject_agent.millis,
        opponent_millis: opponent_agent.millis,
    }
}

/// Wilson の95%区間。
fn wilson(score: f64, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let z = 1.96f64;
    let n = n as f64;
    let p = score / n;
    let denom = 1.0 + z * z / n;
    let center = (p + z * z / (2.0 * n)) / denom;
    let half = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / denom;
    (center - half, center + half)
}

fn percentile(sorted: &[f32], q: f64) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let i = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[i]
}

fn time_line(mut millis: Vec<f32>) -> String {
    millis.sort_by(f32::total_cmp);
    format!(
        "median {:.2} ms, p95 {:.2} ms ({} moves)",
        percentile(&millis, 0.5),
        percentile(&millis, 0.95),
        millis.len()
    )
}

fn run_spec(setup: &Setup, spec: &Spec, decks: &[Vec<CardId>], threads: usize) -> f64 {
    let start = Instant::now();
    let mut results: Vec<(u64, GameResult)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads as u64)
            .map(|w| {
                s.spawn(move || {
                    (w..spec.games)
                        .step_by(threads)
                        .map(|g| (g, play(setup, spec, g, decks)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("worker"))
            .collect()
    });
    results.sort_by_key(|(g, _)| *g);
    let n = results.len();
    let score: f64 = results.iter().map(|(_, r)| r.score).sum();
    let unfinished = results.iter().filter(|(_, r)| !r.finished).count();
    let (lo, hi) = wilson(score, n);
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "\n== {} : {:?} vs {:?} | games {n} | win rate {:.2}% (Wilson95 {:.2}..{:.2}%) | unfinished {unfinished} | {elapsed:.0} s",
        spec.name,
        spec.subject,
        spec.opponent,
        100.0 * score / n as f64,
        100.0 * lo,
        100.0 * hi,
    );
    let mut subject_millis = Vec::new();
    let mut opponent_millis = Vec::new();
    for (_, r) in &results {
        subject_millis.extend_from_slice(&r.subject_millis);
        opponent_millis.extend_from_slice(&r.opponent_millis);
    }
    println!("  subject: {}", time_line(subject_millis));
    println!("  opponent: {}", time_line(opponent_millis));
    // 候補なしで指した手も勝率に影響するため、両者それぞれの手数を示す。
    println!(
        "  blind moves (no candidate): subject {} opponent {}",
        results.iter().map(|(_, r)| r.subject_blind).sum::<u64>(),
        results.iter().map(|(_, r)| r.opponent_blind).sum::<u64>()
    );

    let mut by_seat: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    let mut by_own: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
    let mut by_opponent: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
    for (_, r) in &results {
        let (a, b) = pair_of(r.pair);
        let (own, opp) = if r.subject_a { (a, b) } else { (b, a) };
        let e = by_seat
            .entry(if r.subject_seat == Seat::First {
                "subject first"
            } else {
                "subject second"
            })
            .or_default();
        e.0 += r.score;
        e.1 += 1;
        let e = by_own.entry(own).or_default();
        e.0 += r.score;
        e.1 += 1;
        let e = by_opponent.entry(opp).or_default();
        e.0 += r.score;
        e.1 += 1;
    }
    for (name, (s, c)) in &by_seat {
        println!("  {name}: {:.1}% ({c} games)", 100.0 * s / *c as f64);
    }
    for (deck, (s, c)) in &by_own {
        println!(
            "  own deck {deck}: {:.1}% ({c} games)",
            100.0 * s / *c as f64
        );
    }
    for (deck, (s, c)) in &by_opponent {
        println!(
            "  opponent deck {deck}: {:.1}% ({c} games)",
            100.0 * s / *c as f64
        );
    }
    100.0 * score / n as f64
}

#[derive(Parser)]
#[command(
    about = "Compares the strength of greedy agents whose roots are the candidates",
    long_about = "Compares the strength of greedy agents whose roots are the candidates.\n\nBoth matches report the win rate of the subject named first; a draw counts as half a win."
)]
struct Cli {
    #[arg(long, value_name = "N", help = "Number of games per match")]
    games: Option<u64>,
    #[arg(
        long = "iters",
        value_name = "N",
        default_value_t = 200,
        help = "MCTS iterations per decision"
    )]
    iterations: usize,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 4,
        help = "Candidates per decision"
    )]
    candidates: usize,
    #[arg(
        long = "seed",
        value_name = "S",
        default_value_t = 0,
        help = "Seed that every game seed counts from"
    )]
    seed_base: u64,
    #[arg(
        long,
        value_name = "N",
        help = "Number of worker threads (default: the available parallelism)"
    )]
    threads: Option<usize>,
    #[arg(long = "matches", value_name = "m,x", value_delimiter = ',', value_parser = trimmed, action = clap::ArgAction::Set, overrides_with = "only", help = "Matches to play, separated by commas: m (MCTS against a greedy agent with 4 candidates), x (MCTS against MCTS)")]
    only: Option<Vec<String>>,
}

fn main() {
    let Cli {
        games,
        iterations,
        candidates,
        seed_base,
        threads,
        only,
    } = Cli::parse();
    let threads = threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(1)
    });
    let environment = parse_environment("4").expect("environment 4");
    let cards_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .expect("load cards.json");
    let db = cardsim_probe::card_db(&catalog, &table, Some(environment))
        .expect("the card data of environment 4");
    let dir = cards_root.join("fixtures/decks/env04/r2");
    let mut decks: Vec<(String, Vec<CardId>)> = list_decks(&dir)
        .unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
        .into_iter()
        .filter(|(path, _)| path.file_stem().and_then(|s| s.to_str()) != Some("forest_rhinoceus"))
        .map(|(path, deck)| {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("deck")
                .to_string();
            let ids = card_definition_ids(&deck.deck_list(), &table)
                .unwrap_or_else(|err| panic!("{}: deck \"{name}\": {err}", path.display()));
            (name, ids)
        })
        .collect();
    decks.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(decks.len(), 8, "the eight tournament decks");
    println!(
        "decks {}, pairs 28, iterations {iterations}, candidates {candidates}, threads {threads}",
        decks
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(",")
    );
    let deck_ids: Vec<Vec<CardId>> = decks.into_iter().map(|(_, ids)| ids).collect();
    let setup = Setup {
        db: db.clone(),
        iterations,
        candidates,
    };
    let mut all = specs(games);
    if let Some(only) = &only {
        all.retain(|s| only.iter().any(|name| name == s.name));
    }
    let start = Instant::now();
    let mut lines = Vec::new();
    for spec in &all {
        let shifted = Spec {
            name: spec.name,
            subject: spec.subject,
            opponent: spec.opponent,
            games: spec.games,
            seed_base: spec.seed_base + seed_base,
        };
        let rate = run_spec(&setup, &shifted, &deck_ids, threads);
        lines.push((spec.name, rate));
    }
    println!("\ntotal {:.0} s", start.elapsed().as_secs_f64());
    for (name, rate) in lines {
        println!("  {name}: {rate:.2}%");
    }
}

/// カンマ区切りの1項目。前後の空白は捨てる。
fn trimmed(raw: &str) -> Result<String, String> {
    Ok(raw.trim().to_string())
}
