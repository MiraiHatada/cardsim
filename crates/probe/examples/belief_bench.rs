//! 候補の測定：`cargo run -p cardsim-probe --release --example belief_bench -- [--games N] [--seed S] [--subject known,ranges] [--mcts] [--decks <dir>] [--env N[.R]]`
//!
//! 既定では異なる seed で貪欲法どうしを対戦させる。偶数番の対局は連携ロイヤルとランプドラゴン、奇数番はランダムなデッキを使う。
//! `--decks` は全局をそのディレクトリのデッキの異なる2つの組で順に回し、相手のデッキごとの内訳も出す。
//! 各対局から、手数の区切り（10・30・60手目）ごとに、その手以後の最初の決定点で1つだけ候補を作る。
//! 標本を独立にするため、1つの対局から同じ区切りで2つ取らない。
//! 観測者はその手番のプレイヤー。
//!
//! 区切りごとに、標本数・検査で落ちた候補の数と率・Wilson の95%区間の上界・未検査の項目を持つ候補の率と種類ごとの数・生成の近似の種類ごとの数・候補1つと4つを作る時間・事前分布が尽きた数を出す。
//! 落ちた率は「落ちた候補 ÷ 作れた候補」で、未検査は混ぜない。
//! 相手の手札とデッキの多重集合が真と違う候補の率も出す（真の盤面を持つ測定だけが数えられる）。
//! 検査に通っても違うことはあり、誤りではない。
//! 候補がどれだけ隠れた中身を外しているかの目安。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use clap::Parser;

use cardsim_belief::{
    CheckReport, CountRanges, DeckPrior, GenerateError, Generator, Hypothesis, KnownList,
    PlayerKnowledge, check,
};
use cardsim_core::{CardDb, CardId, Class, Game, Phase, ReserveCard, Rng, Seat};
use cardsim_eumenides::{Agent, GreedyAgent, MctsAgent, MctsConfig};
use cardsim_files::{list_decks, load_deck};
use cardsim_loadout::Environment;
use cardsim_probe::fuzz::{card_pool, random_deck};
use cardsim_probe::parse_environment;

const THRESHOLDS: [usize; 3] = [10, 30, 60];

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
    long_about = "Measures the candidates the belief makes.\n\nGames are independent greedy-against-greedy games with different seeds (even numbers use two decks of the newest environment, odd numbers random decks)."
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
    #[arg(long = "env", value_name = "N[.R]", requires = "decks_dir", value_parser = parse_environment, help = "Play in environment N.R (card set N at revision R); needs --decks, because the default decks are of the newest environment")]
    environment: Option<Environment>,
}

fn main() {
    let Cli {
        games,
        seed,
        subjects,
        mcts,
        decks_dir,
        environment,
    } = Cli::parse();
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
    let source = match decks_dir {
        Some(dir) => DeckSource::Pairs(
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
                .collect(),
        ),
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
    let samples = collect(&db, &source, games, seed);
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
fn collect(db: &CardDb, source: &DeckSource, games: u64, seed: u64) -> Vec<Sample> {
    let workers = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1);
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

/// `index` 番の対局の異なる2つのデッキ。組をすべて回し、周ごとに先後を入れ替える。
fn pair_of(index: u64, decks: usize) -> [usize; 2] {
    let pairs: Vec<[usize; 2]> = (0..decks)
        .flat_map(|a| (a + 1..decks).map(move |b| [a, b]))
        .collect();
    let round = index / pairs.len() as u64;
    let [a, b] = pairs[(index % pairs.len() as u64) as usize];
    if round.is_multiple_of(2) {
        [a, b]
    } else {
        [b, a]
    }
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
            let repaired = candidate.approximations.iter().any(|a| {
                matches!(
                    a.kind,
                    cardsim_belief::ApproxKind::SizeRepaired
                        | cardsim_belief::ApproxKind::ReplayFailed
                )
            });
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
            let failed = !report.passed() || repaired;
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
            stats.add(&report, &kinds, repaired);
        }
        Err(GenerateError::PriorExhausted) => stats.exhausted += 1,
        Err(e) => panic!("generate failed: {e}"),
    }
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

/// MCTSの1手（`--iters 200 --candidates 4`）の時間。60手目の標本で測る。
fn measure_mcts(db: &CardDb, samples: &[Sample]) {
    let mut times = Vec::new();
    for sample in samples.iter().filter(|s| s.threshold == 60) {
        let config = MctsConfig {
            iterations: 200,
            candidates: 4,
            ..MctsConfig::default()
        };
        let mut agent = MctsAgent::new(1, config);
        let start = Instant::now();
        std::hint::black_box(agent.act(db, &sample.game));
        times.push(start.elapsed());
    }
    println!(
        "\nMCTS one move (--iters 200 --candidates 4) at move 60: n {} median {} p95 {}",
        times.len(),
        fmt_ms(percentile(&mut times, 0.5)),
        fmt_ms(percentile(&mut times, 0.95))
    );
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
    failed_without_play_values: usize,
    repaired: usize,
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
    /// `repaired` は、生成が枚数を補修した・仮説を当てられなかった候補。
    /// 仮説と `Game` が食い違うので、検査が通っても落ちた候補に数える。
    fn add(&mut self, report: &CheckReport, approximations: &[String], repaired: bool) {
        self.made += 1;
        if repaired {
            self.repaired += 1;
        }
        if !report.passed() || repaired {
            self.failed += 1;
            let mut kinds: Vec<String> = report
                .failures
                .iter()
                .map(|f| format!("{:?}", f.kind))
                .collect();
            if repaired {
                kinds.push("Repaired".to_string());
            }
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
            "move {threshold}: n {} made {} exhausted {} | failed {} ({:.2}%, Wilson95 upper {:.2}%) | with unchecked {} ({:.1}%)",
            self.n,
            self.made,
            self.exhausted,
            self.failed,
            rate(self.failed, self.made),
            100.0 * wilson_upper(self.failed, self.made),
            self.with_unchecked,
            rate(self.with_unchecked, self.made)
        );
        println!(
            "  repaired or replay-failed candidates {} | failed without Payment/EntryValues {} ({:.2}%, Wilson95 upper {:.2}%) | opponent unit private fields differ from the truth {} ({:.1}%)",
            self.repaired,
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
        println!("  failures by kind: {:?}", self.failures);
        println!("  failure sets: {:?}", self.failure_sets);
        println!("  unchecked by kind: {:?}", self.unchecked);
        println!("  approximations by kind: {:?}", self.approximations);
        println!(
            "  time one candidate: median {} p95 {} | four: median {} p95 {}",
            fmt_ms(percentile(&mut self.times_one, 0.5)),
            fmt_ms(percentile(&mut self.times_one, 0.95)),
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
