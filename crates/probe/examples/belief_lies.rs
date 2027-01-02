//! 候補に混ざる、ゲームに無い山札の割合を測る。
//! `cargo run -p cardsim-probe --release --example belief_lies -- --decks <dir> [--games N] [--seed S] [--candidates K]`
//!
//! 貪欲法どうしの対局で、ターンの最初の決定点ごとに、手番の側から相手の候補を作る。事前分布には実際の相手デッキのリストを使う。
//! 嘘かどうかは、候補作りの記録や検査を通さず、真の盤面の公開の値から別に数える。
//! - direct summon：条件を満たし、場に空きもあるのに出なかった【直接召喚】のカードが、候補の山札にある。
//!
//! `guessed` の行は、その種類の推測で埋めた所を1つでも含む候補の割合。`guessed FAILED` の行は、検査が食い違いを見つけた数の割合で、出てはいけない。
//! 時間は候補作りだけで、検査を含まない。
#![allow(clippy::print_stdout, reason = "the example prints its measurements")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::Parser;

use cardsim_belief::{GenerateError, Generator, Hypothesis, KnownList, PlayerKnowledge, check};
use cardsim_core::{CardDb, CardId, Event, Game, Phase, ReserveZone, Seat};
use cardsim_eumenides::{Agent, GreedyAgent};
use cardsim_files::list_decks;
use cardsim_probe::pair_of;

/// ターン開始時に、自分のフォロワーの進化が `EVOLVES` 回以上なら山札から出るカード。(card:10404110)。
const SUMMONED: u32 = 10404110;
const EVOLVES: u16 = 6;
const BOARD: usize = 5;

#[derive(Parser)]
#[command(about = "Counts decks in the candidates that the game could not have")]
struct Cli {
    #[arg(
        long,
        value_name = "dir",
        help = "Play the pairs of decks of this directory in turn"
    )]
    decks: PathBuf,
    #[arg(long, default_value_t = 200, help = "Number of games")]
    games: u64,
    #[arg(long, default_value_t = 0, help = "First seed")]
    seed: u64,
    #[arg(long, default_value_t = 8, help = "Candidates per decision")]
    candidates: u64,
    #[arg(long, default_value_t = 6, help = "Number of threads")]
    jobs: u64,
}

#[derive(Default)]
struct Counts {
    /// 候補を頼んだ数と、作れなかった数。
    asked: u64,
    limits: u64,
    /// 候補が1つも作れなかった決定点。
    points: u64,
    blind: u64,
    /// 山札に無いと分かる決定点で作れた候補と、そのうち山札に入れてしまったもの。
    told: u64,
    lies: u64,
    time: Duration,
    /// 推測で埋めた所の種類ごとの、それを1つでも含む候補の数。
    guessed: BTreeMap<String, u64>,
}

impl Counts {
    fn add(&mut self, other: &Self) {
        self.asked += other.asked;
        self.limits += other.limits;
        self.points += other.points;
        self.blind += other.blind;
        self.told += other.told;
        self.lies += other.lies;
        self.time += other.time;
        for (kind, n) in &other.guessed {
            *self.guessed.entry(kind.clone()).or_default() += n;
        }
    }
}

fn holds(game: &Game, seat: Seat) -> bool {
    game.player(seat)
        .deck
        .iter()
        .any(|card| card.card() == CardId::new(SUMMONED))
}

fn play(db: &CardDb, decks: [Vec<CardId>; 2], seed: u64, candidates: u64) -> Counts {
    let mut counts = Counts::default();
    let mut game = Game::new(db, decks, seed).expect("valid decks");
    let mut agents = [GreedyAgent::new(seed * 2), GreedyAgent::new(seed * 2 + 1)];
    let mut told = [false; 2];
    let mut turn = 0;
    let mut held = [false; 2];
    let mut read = 0;
    for _ in 0..5000 {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        let trace = game.trace().expect("a sealed game");
        for event in trace.events().skip(read) {
            // 山札に札が入れば、出なかったことはもう何も言わない。
            if let Event::Enter {
                seat,
                zone: ReserveZone::Deck,
                ..
            } = event
            {
                told[seat.index()] = false;
            }
        }
        read = trace.len();
        if matches!(game.phase, Phase::Main(_)) && game.turn != turn {
            turn = game.turn;
            let me = game.player(seat);
            told[seat.index()] = me.tally.battle_evolves >= EVOLVES && me.board.len() < BOARD && !holds(&game, seat)
                // このターンに最後の1枚が出たなら、もう無いことは観測者に分からない。
                && !held[seat.index()];
            let other = seat.other();
            let knowledge = PlayerKnowledge::observe(&game, seat).expect("a decision point");
            let truth = Hypothesis::from_truth(&game, seat).expect("a sealed game");
            let prior = KnownList::new(truth.opponent_deck);
            let start = Instant::now();
            let generator = Generator::new(db, &knowledge);
            counts.time += start.elapsed();
            let mut made = 0;
            for k in 0..candidates {
                let start = Instant::now();
                let made_one = generator.generate(&prior, seed + k);
                counts.time += start.elapsed();
                match made_one {
                    Ok(candidate) => {
                        made += 1;
                        for finding in check(db, &knowledge, &candidate.hypothesis).failures {
                            *counts
                                .guessed
                                .entry(format!("FAILED {:?}", finding.kind))
                                .or_default() += 1;
                        }
                        let kinds: BTreeSet<String> = candidate
                            .approximations
                            .iter()
                            .map(|a| format!("{:?}", a.kind))
                            .collect();
                        for kind in kinds {
                            *counts.guessed.entry(kind).or_default() += 1;
                        }
                        if told[other.index()] {
                            counts.told += 1;
                            counts.lies += u64::from(holds(&candidate.game, other));
                        }
                    }
                    Err(GenerateError::LimitReached) => counts.limits += 1,
                    Err(error) => panic!("seed {seed}: {error}"),
                }
            }
            counts.asked += candidates;
            counts.points += 1;
            counts.blind += u64::from(made == 0);
        }
        held = [Seat::First, Seat::Second].map(|s| holds(&game, s));
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("a legal action");
    }
    counts
}

fn main() {
    let cli = Cli::parse();
    let db = cardsim_cards::card_db_at(None, &cardsim_cards::card_id_table())
        .expect("build the card database");
    let decks: Vec<Vec<CardId>> = list_decks(&cli.decks)
        .expect("the deck directory")
        .into_iter()
        .map(|(_, deck)| deck.deck_list().expand())
        .collect();
    let mut total = Counts::default();
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..cli.jobs)
            .map(|worker| {
                let (db, decks, cli) = (&db, &decks, &cli);
                scope.spawn(move || {
                    let mut counts = Counts::default();
                    for game in (worker..cli.games).step_by(cli.jobs as usize) {
                        let pair = pair_of(game, decks.len()).map(|i| decks[i].clone());
                        counts.add(&play(db, pair, cli.seed + game, cli.candidates));
                    }
                    counts
                })
            })
            .collect();
        for worker in workers {
            total.add(&worker.join().expect("a worker"));
        }
    });
    let share = |part: u64, whole: u64| 100.0 * part as f64 / whole.max(1) as f64;
    println!(
        "candidates: {} asked, {} not made ({:.3}%)",
        total.asked,
        total.limits,
        share(total.limits, total.asked)
    );
    println!(
        "decisions: {}, {} without a candidate ({:.3}%)",
        total.points,
        total.blind,
        share(total.blind, total.points)
    );
    println!(
        "direct summon: {} of {} candidates ({:.2}%)",
        total.lies,
        total.told,
        share(total.lies, total.told)
    );
    for (kind, n) in &total.guessed {
        println!(
            "guessed {kind}: {:.2}% of the candidates",
            share(*n, total.asked - total.limits)
        );
    }
    println!(
        "time: {:.1} us per candidate",
        total.time.as_secs_f64() * 1e6 / total.asked.max(1) as f64
    );
}
