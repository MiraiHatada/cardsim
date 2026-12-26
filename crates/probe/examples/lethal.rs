//! そのターンのリーサルを解く `cardsim-solve` の重さを測る。
//!
//! リポジトリのルートで動かす。
//!
//! ```text
//! cargo run -p cardsim-probe --release --example lethal -- [options]
//! ```
//!
//! オプション（すべて省略できる）：
//! `--boards N`（上限、既定100）、`--per-turn N`（既定20）、
//! `--max-nodes N`（`solve` と `find` それぞれの1局面あたりの `step` の呼び出し回数の上限。既定200000）、
//! `--plans-nodes N`（比べる総当たりの節の上限、既定50000）、
//! `--seed N`（既定20261212）、`--out PATH`（既定 `target/lethal.tsv`）。
//!
//! 局面は `plan_count` と同じく、貪欲法どうしの対局の各ターンの初めからターンごとに均等に取る。
//! 出すもの：答えの種類ごとの数、調べた局面の数と時間の分布、打ち切った数、値を足して流し直した割合、
//! 自分の山札を候補にする乱数のある局面と無い局面の数、引きと乱数を1通りに決めた総当たりとの比、重い局面5つ。
//! 同じ局面で `find` も実行し、`solve` と `find` の答えの組ごとの局面数、手数の差、`step` の呼び出し回数と探索時間を出す。
//! 片方が手順を返し、もう片方が「無い」と答えたらパニックする。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;

use cardsim_core::Seat;
use cardsim_data::{CardCatalog, DataLang};
use cardsim_describe::describe_action;
use cardsim_eumenides::{PlanConfig, PlanKey, enumerate_plans};
use cardsim_locale::Locale;
use cardsim_probe::positions::{Candidate, card_names, collect_boards, sample};
use cardsim_solve::{Answer, Question, STACK_BYTES, find, solve};

#[derive(Clone, Debug, Parser)]
#[command(
    about = "Measures the lethal solver",
    long_about = "Measures the lethal solver.\n\nCollects the board at the start of each turn from greedy games, solves it, and prints the distributions, the cut-off count, the replay weight, the split by deck draws, the comparison with a single-outcome enumeration, and the heaviest positions. It also runs `find` on each board and compares it with `solve`."
)]
struct Options {
    #[arg(
        long,
        value_name = "N",
        default_value_t = 100,
        help = "Upper limit of the boards"
    )]
    boards: usize,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 20,
        help = "Boards taken per turn"
    )]
    per_turn: usize,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 200_000,
        help = "Step calls after which one position is cut off, also the limit of `find`"
    )]
    max_nodes: u64,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 50_000,
        help = "Node limit of the single-outcome enumeration"
    )]
    plans_nodes: usize,
    #[arg(long, value_name = "N", default_value_t = 20_261_212)]
    seed: u64,
    #[arg(
        long,
        value_name = "PATH",
        default_value = "target/lethal.tsv",
        help = "Output table"
    )]
    out: PathBuf,
}

/// 答えの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Found,
    NoWin,
    Unknown,
}

impl Kind {
    fn of(answer: &Answer) -> Self {
        match answer {
            Answer::Found(_) => Self::Found,
            Answer::NoWin { .. } => Self::NoWin,
            Answer::Unknown { .. } => Self::Unknown,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::NoWin => "no win",
            Self::Unknown => "unknown",
        }
    }
}

/// 局面の計測結果。
struct Row {
    turn: u32,
    seat: Seat,
    deck: String,
    class: String,
    hand: usize,
    my_board: usize,
    opp_board: usize,
    pp: u8,
    kind: Kind,
    tested: u32,
    length: u32,
    hidden: bool,
    steps: u64,
    replays: u64,
    deck_requests: u64,
    hidden_branches: u64,
    ms: f64,
    plans_nodes: usize,
    plans_leaves: usize,
    plans_truncated: bool,
    find_kind: Kind,
    /// `find` が返した手順の長さ。見つからなければ0。
    find_length: u32,
    /// `find` が「無い」と答えたときの、除外した分岐の有無。
    find_hidden: bool,
    find_steps: u64,
    find_ms: f64,
}

impl Row {
    fn line(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.turn,
            match self.seat {
                Seat::First => "first",
                Seat::Second => "second",
            },
            self.deck,
            self.class,
            self.hand,
            self.my_board,
            self.opp_board,
            self.pp,
            self.kind.label(),
            self.tested,
            self.length,
            u8::from(self.hidden),
            self.steps,
            self.replays,
            self.deck_requests,
            self.hidden_branches,
            self.ms,
            self.plans_nodes,
            self.plans_leaves,
            u8::from(self.plans_truncated),
            self.find_kind.label(),
            self.find_length,
            u8::from(self.find_hidden),
            self.find_steps,
            self.find_ms,
        );
        out
    }
}

const TSV_HEADER: &str = "turn\tseat\tdeck\tclass\thand\tmy_board\topp_board\tpp\tkind\ttested\t\
                          length\thidden\tsteps\treplays\tdeck_requests\thidden_branches\tms\t\
                          plans_nodes\tplans_leaves\tplans_truncated\t\
                          find_kind\tfind_length\tfind_hidden\tfind_steps\tfind_ms";

fn main() {
    let opts = Options::parse();
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || measure(&opts))
        .expect("a thread for the solver")
        .join()
        .expect("the measurement does not panic");
}

fn measure(opts: &Options) {
    let cards_json = cardsim_files::DataDirs::from_env(None)
        .expect("the data root")
        .cards_json(DataLang::Ja);
    let catalog = cardsim_files::load_catalog(&cards_json).expect("load cards.json");
    let table = cardsim_cards::card_id_table();
    let mut db = cardsim_cards::card_db_at(None, &table).expect("the card ID table builds");
    catalog.overlay(&mut db);

    println!("cards: {}, seed {}", cards_json.display(), opts.seed);
    let candidates = collect_boards(&db, opts.seed);
    println!("boards collected: {}", candidates.len());
    let picked = sample(&candidates, opts.per_turn, opts.boards);
    println!(
        "boards solved: {} (cutoff {} step calls)",
        picked.len(),
        opts.max_nodes
    );

    let plan_config = PlanConfig {
        max_nodes: opts.plans_nodes,
        max_time: None,
        keep_actions: false,
        max_probes: 0,
    };
    let mut rows = Vec::with_capacity(picked.len());
    let mut lengths = Vec::with_capacity(picked.len());
    let mut tsv = String::from(TSV_HEADER);
    tsv.push('\n');
    for (i, candidate) in picked.iter().enumerate() {
        let question = Question::own(candidate.game.clone()).expect("a decision point");
        let start = Instant::now();
        let solution = solve(&db, &question, |steps| steps < opts.max_nodes);
        let millis = start.elapsed().as_secs_f64() * 1e3;
        let start = Instant::now();
        let found = find(&db, &question, |steps| steps < opts.max_nodes);
        let find_ms = start.elapsed().as_secs_f64() * 1e3;
        check_find(&catalog, candidate, &solution.answer, &found.answer);
        let plans = enumerate_plans(
            &db,
            &candidate.game,
            candidate.seat,
            PlanKey::StateHash,
            &plan_config,
        );
        let kind = Kind::of(&solution.answer);
        let (tested, length, hidden) = match &solution.answer {
            Answer::Found(plan) => {
                lengths.push(plan.length());
                (0, plan.length(), false)
            }
            Answer::NoWin { hidden_branches } => (0, 0, *hidden_branches),
            Answer::Unknown { tested } => (*tested, 0, false),
        };
        let row = Row {
            turn: candidate.turn,
            seat: candidate.seat,
            deck: candidate.deck.clone(),
            class: candidate.class.clone(),
            hand: candidate.game.player(candidate.seat).hand.len(),
            my_board: candidate.game.player(candidate.seat).board.len(),
            opp_board: candidate.game.player(candidate.seat.other()).board.len(),
            pp: candidate.game.player(candidate.seat).available_pp(),
            kind,
            tested,
            length,
            hidden,
            steps: solution.steps,
            replays: solution.replays,
            deck_requests: solution.deck_requests,
            hidden_branches: solution.hidden_branches,
            ms: millis,
            plans_nodes: plans.nodes,
            plans_leaves: plans.plans,
            plans_truncated: plans.truncated,
            find_kind: Kind::of(&found.answer),
            find_length: match &found.answer {
                Answer::Found(plan) => plan.length(),
                Answer::NoWin { .. } | Answer::Unknown { .. } => 0,
            },
            find_hidden: matches!(
                found.answer,
                Answer::NoWin {
                    hidden_branches: true
                }
            ),
            find_steps: found.steps,
            find_ms,
        };
        tsv.push_str(&row.line());
        tsv.push('\n');
        rows.push(row);
        if (i + 1) % 20 == 0 || i + 1 == picked.len() {
            println!("  {}/{} solved", i + 1, picked.len());
        }
    }
    if let Some(dir) = opts.out.parent() {
        fs::create_dir_all(dir).expect("make the output directory");
    }
    fs::write(&opts.out, &tsv).expect("write the per-position table");
    println!("per-position table: {}", opts.out.display());

    print_answers(&rows, &lengths);
    print_distributions(&rows);
    print_deck_split(&rows);
    print_plans(&rows);
    print_find(&rows);
    print_top(&db, &catalog, &picked, &rows);
}

/// `solve` と `find` の片方が手順を返し、もう片方が「無い」と答えたら、局面を出力してパニックする。
fn check_find(catalog: &CardCatalog, candidate: &Candidate, solved: &Answer, found: &Answer) {
    if !matches!(
        (Kind::of(solved), Kind::of(found)),
        (Kind::Found, Kind::NoWin) | (Kind::NoWin, Kind::Found)
    ) {
        return;
    }
    panic!(
        "`solve` answers {} but `find` answers {}: turn {} {:?} {} {}\n  me: {}\n  opponent: {}",
        Kind::of(solved).label(),
        Kind::of(found).label(),
        candidate.turn,
        candidate.seat,
        candidate.deck,
        candidate.class,
        card_names(catalog, &candidate.game, candidate.seat),
        card_names(catalog, &candidate.game, candidate.seat.other()),
    );
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx]
}

fn summarize(name: &str, values: &[f64]) {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "{name}: median {:.0} / 90% {:.0} / 99% {:.0} / max {:.0}",
        quantile(&sorted, 0.5),
        quantile(&sorted, 0.9),
        quantile(&sorted, 0.99),
        sorted.last().copied().unwrap_or(0.0)
    );
}

fn print_answers(rows: &[Row], lengths: &[u32]) {
    println!("\n== answers ({} boards) ==", rows.len());
    for kind in [Kind::Found, Kind::NoWin, Kind::Unknown] {
        println!(
            "{}: {}",
            kind.label(),
            rows.iter().filter(|row| row.kind == kind).count()
        );
    }
    if !lengths.is_empty() {
        let mut sorted = lengths.to_vec();
        sorted.sort_unstable();
        println!(
            "length of the found plans: median {} / max {}",
            sorted[sorted.len() / 2],
            sorted.last().copied().unwrap_or(0)
        );
    }
    let hidden = rows.iter().filter(|row| row.hidden).count();
    println!("no win with hidden branches: {hidden}");
}

fn print_distributions(rows: &[Row]) {
    println!("\n== distributions ({} boards) ==", rows.len());
    summarize(
        "step calls",
        &rows.iter().map(|row| row.steps as f64).collect::<Vec<_>>(),
    );
    summarize(
        "step calls of found",
        &rows
            .iter()
            .filter(|row| row.kind == Kind::Found)
            .map(|row| row.steps as f64)
            .collect::<Vec<_>>(),
    );
    summarize(
        "step calls of no win",
        &rows
            .iter()
            .filter(|row| row.kind == Kind::NoWin)
            .map(|row| row.steps as f64)
            .collect::<Vec<_>>(),
    );
    summarize(
        "time ms",
        &rows.iter().map(|row| row.ms).collect::<Vec<_>>(),
    );
    let unknown = rows.iter().filter(|row| row.kind == Kind::Unknown).count();
    println!("cut off: {unknown} (the limit is the step calls per position)");
    let steps: u64 = rows.iter().map(|row| row.steps).sum();
    let replays: u64 = rows.iter().map(|row| row.replays).sum();
    println!(
        "replayed values: {replays} / {steps} step calls ({:.1}%)",
        if steps == 0 {
            0.0
        } else {
            replays as f64 * 100.0 / steps as f64
        }
    );
    let hidden: u64 = rows.iter().map(|row| row.hidden_branches).sum();
    println!("hidden branches: {hidden}");
}

fn print_deck_split(rows: &[Row]) {
    println!("\n== by deck draws ==");
    for (name, want) in [("with a deck random", true), ("without", false)] {
        let group: Vec<&Row> = rows
            .iter()
            .filter(|row| (row.deck_requests > 0) == want)
            .collect();
        let mut steps: Vec<f64> = group.iter().map(|row| row.steps as f64).collect();
        steps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "{name}: {} boards (found {}, no win {}, unknown {}), step calls median {:.0} / 90% {:.0} / max {:.0}",
            group.len(),
            group.iter().filter(|row| row.kind == Kind::Found).count(),
            group.iter().filter(|row| row.kind == Kind::NoWin).count(),
            group.iter().filter(|row| row.kind == Kind::Unknown).count(),
            quantile(&steps, 0.5),
            quantile(&steps, 0.9),
            steps.last().copied().unwrap_or(0.0),
        );
    }
}

fn print_plans(rows: &[Row]) {
    println!("\n== the single-outcome enumeration (`enumerate_plans`) ==");
    let mut ratios: Vec<f64> = Vec::new();
    let mut steps_total = 0u64;
    let mut nodes_total = 0u64;
    let mut leaves_total = 0u64;
    let mut truncated = 0usize;
    for row in rows {
        steps_total += row.steps;
        nodes_total += row.plans_nodes as u64;
        leaves_total += row.plans_leaves as u64;
        truncated += usize::from(row.plans_truncated);
        ratios.push(row.steps as f64 / row.plans_nodes.max(1) as f64);
    }
    summarize("step calls / the enumeration's nodes", &ratios);
    println!(
        "total: {steps_total} step calls / {nodes_total} nodes ({:.1} times), {leaves_total} leaves, \
         the enumeration cut off on {truncated}",
        if nodes_total == 0 {
            0.0
        } else {
            steps_total as f64 / nodes_total as f64
        }
    );
    println!(
        "all outcomes / one outcome: {:.1} times the nodes, {:.1} times the leaves",
        if nodes_total == 0 {
            0.0
        } else {
            steps_total as f64 / nodes_total as f64
        },
        if leaves_total == 0 {
            0.0
        } else {
            steps_total as f64 / leaves_total as f64
        }
    );
}

fn print_find(rows: &[Row]) {
    println!("\n== `find` ==");
    let kinds = [Kind::Found, Kind::NoWin, Kind::Unknown];
    println!("boards by the answers of `solve` (rows) and `find` (columns):");
    println!(
        "{:>10}{}",
        "",
        kinds.map(|kind| format!("{:>10}", kind.label())).concat()
    );
    for solved in kinds {
        let counts = kinds.map(|found| {
            let count = rows
                .iter()
                .filter(|row| row.kind == solved && row.find_kind == found)
                .count();
            format!("{count:>10}")
        });
        println!("{:>10}{}", solved.label(), counts.concat());
    }
    println!(
        "`find` says no win with hidden branches: {}",
        rows.iter().filter(|row| row.find_hidden).count()
    );
    let mut differences: BTreeMap<i64, usize> = BTreeMap::new();
    for row in rows
        .iter()
        .filter(|row| row.kind == Kind::Found && row.find_kind == Kind::Found)
    {
        *differences
            .entry(i64::from(row.find_length) - i64::from(row.length))
            .or_default() += 1;
    }
    let differences: Vec<String> = differences
        .iter()
        .map(|(difference, count)| format!("{difference:+}: {count}"))
        .collect();
    println!(
        "moves of `find` minus moves of `solve`: {}",
        differences.join(", ")
    );
    summarize(
        "step calls of `find`",
        &rows
            .iter()
            .map(|row| row.find_steps as f64)
            .collect::<Vec<_>>(),
    );
    print_find_time("time of `find` ms", rows.iter());
    for (name, kind) in [("found", Kind::Found), ("no win", Kind::NoWin)] {
        let group = || rows.iter().filter(move |row| row.find_kind == kind);
        summarize(
            &format!("step calls of `find` when it says {name}"),
            &group().map(|row| row.find_steps as f64).collect::<Vec<_>>(),
        );
        print_find_time(&format!("time of `find` ms when it says {name}"), group());
    }
}

fn print_find_time<'a>(name: &str, rows: impl Iterator<Item = &'a Row>) {
    let mut times: Vec<f64> = rows.map(|row| row.find_ms).collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{name}: median {:.2} / 90% {:.2} / max {:.2}",
        quantile(&times, 0.5),
        quantile(&times, 0.9),
        times.last().copied().unwrap_or(0.0)
    );
}

fn print_top(db: &cardsim_core::CardDb, catalog: &CardCatalog, picked: &[Candidate], rows: &[Row]) {
    println!("\n== the five heaviest positions (step calls) ==");
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i].steps));
    for &i in order.iter().take(5) {
        let row = &rows[i];
        let candidate = &picked[i];
        let seat = match row.seat {
            Seat::First => "first",
            Seat::Second => "second",
        };
        println!(
            "\n#{i} turn {} {seat} {} {}: {} step calls ({} replayed, {} deck randoms, {} hidden), \
             {:.1} ms, answer {}",
            row.turn,
            row.deck,
            row.class,
            row.steps,
            row.replays,
            row.deck_requests,
            row.hidden_branches,
            row.ms,
            row.kind.label()
        );
        println!(
            "  hand {}, my board {}, opponent board {}, PP {}; the single-outcome enumeration: {} \
             nodes, {} leaves{}",
            row.hand,
            row.my_board,
            row.opp_board,
            row.pp,
            row.plans_nodes,
            row.plans_leaves,
            if row.plans_truncated { ", cut off" } else { "" }
        );
        println!(
            "  me: {}",
            card_names(catalog, &candidate.game, candidate.seat)
        );
        println!(
            "  opponent: {}",
            card_names(catalog, &candidate.game, candidate.seat.other())
        );
        let actions = candidate.game.legal_actions(db);
        println!("  legal actions: {}", actions.len());
        for action in actions.iter().take(6) {
            println!(
                "    {}",
                describe_action(&candidate.game, catalog, *action, Locale::Ja)
            );
        }
    }
}
