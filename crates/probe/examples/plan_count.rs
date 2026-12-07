//! ターン内の計画数を列挙方法ごとに比較する計測ツール。
//!
//! リポジトリのルートで動かす。
//!
//! ```text
//! cargo run -p cardsim-probe --release --example plan_count -- [options]
//! ```
//!
//! オプション（すべて省略できる）：
//! `--boards N`（上限、既定300）、`--per-turn N`（既定20）、`--max-nodes N`（既定50000）、`--max-ms N`（既定1000）、
//! `--raw-nodes N`（既定20000）、`--raw-ms N`（既定200）、`--probe-boards N`（既定8）、`--true-boards N`（既定20）、
//! `--deep N`（測り直す重い盤面の数、既定2）、`--deep-nodes N`（既定1000000）、`--deep-ms N`（既定20000）、`--seed N`（既定20261022）、`--out PATH`（既定 `target/plan-count.tsv`）。
//!
//! `fixtures/decks/` のデッキと fuzz のランダムなデッキで貪欲法同士を対戦させる。
//! ターンごとに開始盤面を収集して、手番のプレイヤーの知識だけから候補を作る。
//! 候補は相手の手札と相手のデッキを作り直し、後続の乱数状態も置き換える。
//! 計画は(a) `Game::state_hash_with_internals` でマージ、(b) `board_key` でマージ、(c)マージ無しで列挙する。
//! 表の見出しとTSVの列名もこの記号を使う。
//! 盤面ごとに1行を `--out` に書き、最後に分布、ターン数・手札の枚数・場の数ごとの表、重い盤面10件とその最初の行動の費用を表示する。
//! マージの検査の結果、対局で実際に起きた盤面と候補の盤面の比較、上限を外した重い盤面の測り直しも表示する。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Parser;

use cardsim_belief::{KnownList, PlayerKnowledge, generate, open_decklist};
use cardsim_core::{Action, CardDb, CardId, Game, Phase, Seat};
use cardsim_data::CardCatalog;
use cardsim_describe::describe_action;
use cardsim_eumenides::{
    Agent, GreedyAgent, LeafKinds, PlanConfig, PlanKey, PlanReport, board_key, enumerate_plans,
    replay,
};
use cardsim_files::list_decks;
use cardsim_kamo::DeckFile;
use cardsim_locale::Locale;
use cardsim_probe::fuzz::{Policy, Setup};

#[derive(Clone, Debug, Parser)]
#[command(
    about = "Compares the number of in-turn plans between the enumeration methods",
    long_about = "Compares the number of in-turn plans between the enumeration methods.\n\nPlays greedy agents against each other with the decks of fixtures/decks/ and with random fuzz decks, collects the board at the start of each turn, and prints the distribution and the tables."
)]
struct Options {
    #[arg(
        long,
        value_name = "N",
        default_value_t = 300,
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
    #[arg(long, value_name = "N", default_value_t = 50_000)]
    max_nodes: usize,
    #[arg(long, value_name = "N", default_value_t = 1_000)]
    max_ms: u64,
    #[arg(long, value_name = "N", default_value_t = 20_000)]
    raw_nodes: usize,
    #[arg(long, value_name = "N", default_value_t = 200)]
    raw_ms: u64,
    #[arg(long, value_name = "N", default_value_t = 8)]
    probe_boards: usize,
    #[arg(long, value_name = "N", default_value_t = 20)]
    true_boards: usize,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 2,
        help = "Number of heavy boards searched again with the limits widened"
    )]
    deep: usize,
    #[arg(long, value_name = "N", default_value_t = 1_000_000)]
    deep_nodes: usize,
    #[arg(long, value_name = "N", default_value_t = 20_000)]
    deep_ms: u64,
    #[arg(long, value_name = "N", default_value_t = 20_261_022)]
    seed: u64,
    #[arg(
        long,
        value_name = "PATH",
        default_value = "target/plan-count.tsv",
        help = "Output table"
    )]
    out: PathBuf,
}
/// ターン開始時の盤面と、収集元の対局のプレイヤー・ターン数・デッキ情報。
#[derive(Clone)]
struct Candidate {
    game: Game,
    seat: Seat,
    turn: u32,
    /// 自分の席のデッキ（`fixtures/decks/` のファイル名か `fuzz`）。
    deck: String,
    /// 自分のデッキのクラスのラベル。
    class: String,
}

/// 探索結果の集計値。
/// 葉の盤面や行動の並びを全件保持するとメモリを消費するため、`PlanReport` から数値だけを取り出す。
#[derive(Clone, Copy, Debug, Default)]
struct Stats {
    plans: usize,
    nodes: usize,
    clones: usize,
    merges: usize,
    truncated: bool,
    ms: f64,
    kinds: LeafKinds,
}

impl Stats {
    fn of(report: &PlanReport) -> Self {
        Self {
            plans: report.plans,
            nodes: report.nodes,
            clones: report.clones,
            merges: report.merges,
            truncated: report.truncated,
            ms: report.elapsed.as_secs_f64() * 1e3,
            kinds: report.kinds,
        }
    }
}

/// 盤面ごとの計測結果。探索方式ごとの `Stats` と計測元の対局情報を持つ。
struct Row {
    turn: u32,
    seat: Seat,
    deck: String,
    class: String,
    hand: usize,
    my_board: usize,
    opp_board: usize,
    pp: u8,
    b: Stats,
    a: Stats,
    raw: Stats,
}

impl Row {
    fn line(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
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
            self.b.plans,
            self.b.nodes,
            self.b.clones,
            u8::from(self.b.truncated),
            self.b.kinds.opponent_turn,
            self.b.kinds.opponent_choice,
            self.b.kinds.game_over,
            self.a.plans,
            self.a.nodes,
            u8::from(self.a.truncated),
            self.raw.plans,
            self.raw.nodes,
            u8::from(self.raw.truncated),
            self.b.merges,
            self.a.merges,
            self.b.ms,
            self.a.ms,
            self.raw.ms,
        );
        out
    }
}

const TSV_HEADER: &str = "turn\tseat\tdeck\tclass\thand\tmy_board\topp_board\tpp\t\
                          b_leaves\tb_nodes\tb_clones\tb_trunc\tb_opp_turn\tb_opp_choice\tb_game_over\t\
                          a_leaves\ta_nodes\ta_trunc\traw_plans\traw_nodes\traw_trunc\tb_merges\ta_merges\t\
                          b_ms\ta_ms\traw_ms";

/// 集計表の定義（見出し・`Row` から集計キーを求める関数・単位）。
type RowGroup = (&'static str, fn(&Row) -> usize, &'static str);

fn main() {
    let opts = Options::parse();
    let cards_json = cardsim_files::DataDirs::from_env(None)
        .expect("the data root")
        .cards_json(cardsim_data::DataLang::Ja);
    let catalog = cardsim_files::load_catalog(&cards_json).expect("load cards.json");
    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let mut db = cardsim_cards::card_db_at(None, &table).expect("the card ID table builds");
    catalog.overlay(&mut db);

    println!("cards: {}, seed {}", cards_json.display(), opts.seed);
    let candidates = collect_boards(&db, opts.seed);
    println!("boards collected: {}", candidates.len());
    let picked = sample(&candidates, opts.per_turn, opts.boards);
    let turns: BTreeMap<u32, usize> = {
        let mut m = BTreeMap::new();
        for c in &picked {
            *m.entry(c.turn).or_insert(0) += 1;
        }
        m
    };
    println!(
        "boards searched: {} (turns: {})",
        picked.len(),
        turns
            .iter()
            .map(|(t, n)| format!("{t}:{n}"))
            .collect::<Vec<_>>()
            .join(" ")
    );

    let search = PlanConfig {
        max_nodes: opts.max_nodes,
        max_time: limit(opts.max_ms),
        keep_actions: false,
        max_probes: 0,
    };
    let raw_config = PlanConfig {
        max_nodes: opts.raw_nodes,
        max_time: limit(opts.raw_ms),
        keep_actions: false,
        max_probes: 0,
    };

    let mut rows = Vec::with_capacity(picked.len());
    let mut tsv = String::from(TSV_HEADER);
    tsv.push('\n');
    for (i, cand) in picked.iter().enumerate() {
        let det = candidate_board(&db, cand, i);
        let b = Stats::of(&enumerate_plans(
            &db,
            &det,
            cand.seat,
            PlanKey::BoardKey,
            &search,
        ));
        let a = Stats::of(&enumerate_plans(
            &db,
            &det,
            cand.seat,
            PlanKey::StateHash,
            &search,
        ));
        let raw = Stats::of(&enumerate_plans(
            &db,
            &det,
            cand.seat,
            PlanKey::None,
            &raw_config,
        ));
        let row = Row {
            turn: cand.turn,
            seat: cand.seat,
            deck: cand.deck.clone(),
            class: cand.class.clone(),
            hand: det.player(cand.seat).hand.len(),
            my_board: det.player(cand.seat).board.len(),
            opp_board: det.player(cand.seat.other()).board.len(),
            pp: det.player(cand.seat).available_pp(),
            b,
            a,
            raw,
        };
        tsv.push_str(&row.line());
        tsv.push('\n');
        if (i + 1) % 25 == 0 || i + 1 == picked.len() {
            println!("  {}/{} searched", i + 1, picked.len());
        }
        rows.push(row);
    }
    if let Some(dir) = opts.out.parent() {
        fs::create_dir_all(dir).expect("make the output directory");
    }
    fs::write(&opts.out, &tsv).expect("write the per-board table");
    println!("per-board table: {}", opts.out.display());

    print_distributions(&rows);
    print_tables(&rows);
    print_top(&db, &catalog, &picked, &rows, &search);
    print_probes(&db, &picked, &rows, opts.probe_boards);
    print_true_boards(&db, &picked, &rows, &search, opts.true_boards);
    print_deep(&db, &picked, &rows, &opts);
}

/// 重い盤面を、数がどこまで伸びるか分かるほど広い上限で測り直す。
fn print_deep(db: &CardDb, picked: &[Candidate], rows: &[Row], opts: &Options) {
    if opts.deep == 0 {
        return;
    }
    println!("\n== the heaviest boards again (past the limit) ==");
    let config = PlanConfig {
        max_nodes: opts.deep_nodes,
        max_time: limit(opts.deep_ms),
        keep_actions: false,
        max_probes: 0,
    };
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i].b.plans));
    for &i in order.iter().take(opts.deep) {
        let row = &rows[i];
        let cand = &picked[i];
        let det = candidate_board(db, cand, i);
        let report = enumerate_plans(db, &det, cand.seat, PlanKey::BoardKey, &config);
        println!(
            "#{i} turn {} {} {} (hand {}, my board {}, opponent board {}, PP {})",
            row.turn, row.deck, row.class, row.hand, row.my_board, row.opp_board, row.pp
        );
        println!(
            "  at the search limit: {} leaves (truncated {}); deeper: {} leaves (nodes {}, clones {}, \
             merges {}, {:.1} s{})",
            row.b.plans,
            row.b.truncated,
            report.plans,
            report.nodes,
            report.clones,
            report.merges,
            report.elapsed.as_secs_f64(),
            if report.truncated {
                ", truncated here too"
            } else {
                ""
            },
        );
    }
}

/// 開始盤面の手番のプレイヤーの知識だけから作った候補。相手のデッキのリストは公開として読む。
fn candidate_board(db: &CardDb, cand: &Candidate, index: usize) -> Game {
    let knowledge = PlayerKnowledge::observe(&cand.game, cand.seat).expect("a decision point");
    let list = open_decklist(&cand.game, cand.seat).expect("a sealed game");
    generate(
        db,
        &knowledge,
        &KnownList::new(list),
        0x9E37_79B9_7F4A_7C15 ^ index as u64,
    )
    .expect("a candidate")
    .game
}

/// ミリ秒の上限。`ms` が0なら上限なし（ノード数だけで区切った実行は毎回同じ数になる）。
fn limit(ms: u64) -> Option<Duration> {
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// `fixtures/decks/` のすべてのファイルと fuzz のランダムなデッキで貪欲法どうしを戦わせ、両方の席の各ターンの始まりの盤面を残す。
fn collect_boards(db: &CardDb, seed: u64) -> Vec<Candidate> {
    let mut out = Vec::new();
    let decks: Vec<DeckFile> = list_decks(Path::new("fixtures/decks"))
        .expect("read fixtures/decks/")
        .into_iter()
        .map(|(_, deck)| deck)
        .collect();
    println!(
        "decks: {}",
        decks
            .iter()
            .map(|d| d.deck.name().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (i, a) in decks.iter().enumerate() {
        for (j, b) in decks.iter().enumerate() {
            if i == j {
                continue;
            }
            for k in 0..2u64 {
                let game_seed = seed ^ (i as u64 * 1_000 + j as u64 * 10 + k);
                let labels = [
                    a.deck.name().unwrap_or_default().to_string(),
                    b.deck.name().unwrap_or_default().to_string(),
                ];
                let classes = [format!("{:?}", a.class()), format!("{:?}", b.class())];
                play_and_collect(
                    db,
                    [a.deck_list().expand(), b.deck_list().expand()],
                    game_seed,
                    &labels,
                    &classes,
                    &mut out,
                );
            }
        }
    }
    for s in 0..10u64 {
        let setup = Setup::from_seed(db, 100 + s);
        let labels = [
            format!("fuzz {:?}", setup.classes[0]),
            format!("fuzz {:?}", setup.classes[1]),
        ];
        let classes = [
            format!("{:?}", setup.classes[0]),
            format!("{:?}", setup.classes[1]),
        ];
        let setup = Setup {
            policies: [Policy::Greedy, Policy::Greedy],
            ..setup
        };
        play_and_collect(
            db,
            setup.decks.clone(),
            setup.seed,
            &labels,
            &classes,
            &mut out,
        );
    }
    out
}

fn play_and_collect(
    db: &CardDb,
    decks: [Vec<CardId>; 2],
    seed: u64,
    labels: &[String; 2],
    classes: &[String; 2],
    out: &mut Vec<Candidate>,
) {
    let mut game = Game::new(db, decks, seed).expect("valid decks");
    let mut agents = [GreedyAgent::new(seed * 2), GreedyAgent::new(seed * 2 + 1)];
    let mut last_turn = [u32::MAX; 2];
    for _ in 0..5_000 {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        if let Phase::Main(seat) = game.phase
            && game.turn != last_turn[seat.index()]
        {
            last_turn[seat.index()] = game.turn;
            out.push(Candidate {
                game: game.clone(),
                seat,
                turn: game.turn,
                deck: labels[seat.index()].clone(),
                class: classes[seat.index()].clone(),
            });
        }
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("legal action must succeed");
    }
}

/// 盤面をターンの番号に散らして残す。
/// 1つのターンからはそのターンの盤面から均等に `per_turn` 枚まで、全体で `boards` 枚まで。
fn sample(candidates: &[Candidate], per_turn: usize, boards: usize) -> Vec<Candidate> {
    let mut by_turn: BTreeMap<u32, Vec<&Candidate>> = BTreeMap::new();
    for c in candidates {
        by_turn.entry(c.turn).or_default().push(c);
    }
    let turns = by_turn.len().max(1);
    let per_turn = per_turn.min(boards.div_ceil(turns).max(1));
    let mut picked = Vec::new();
    for group in by_turn.values() {
        let k = per_turn.min(group.len());
        for i in 0..k {
            picked.push(group[i * group.len() / k].clone());
        }
    }
    picked.truncate(boards);
    picked
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx]
}

fn summarize(name: &str, values: &[f64], truncated: usize) {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "{name}: median {:.0} / 90% {:.0} / 99% {:.0} / max {:.0} / truncated {}",
        quantile(&sorted, 0.5),
        quantile(&sorted, 0.9),
        quantile(&sorted, 0.99),
        sorted.last().copied().unwrap_or(0.0),
        truncated
    );
}

fn column(rows: &[Row], f: fn(&Row) -> usize) -> Vec<f64> {
    rows.iter().map(|r| f(r) as f64).collect()
}

fn ms_column(rows: &[Row], f: fn(&Row) -> f64) -> Vec<f64> {
    rows.iter().map(f).collect()
}

fn print_distributions(rows: &[Row]) {
    println!("\n== distributions ({} boards) ==", rows.len());
    let b_trunc = rows.iter().filter(|r| r.b.truncated).count();
    let a_trunc = rows.iter().filter(|r| r.a.truncated).count();
    let raw_trunc = rows.iter().filter(|r| r.raw.truncated).count();
    summarize(
        "(b) leaves under the board key",
        &column(rows, |r| r.b.plans),
        b_trunc,
    );
    summarize(
        "(a) leaves under state_hash",
        &column(rows, |r| r.a.plans),
        a_trunc,
    );
    summarize(
        "unmerged action sequences",
        &column(rows, |r| r.raw.plans),
        raw_trunc,
    );
    summarize("(b) nodes", &column(rows, |r| r.b.nodes), b_trunc);
    summarize("(a) nodes", &column(rows, |r| r.a.nodes), a_trunc);
    summarize("(b) clones", &column(rows, |r| r.b.clones), b_trunc);
    summarize("(b) time ms", &ms_column(rows, |r| r.b.ms), b_trunc);
    summarize("(a) time ms", &ms_column(rows, |r| r.a.ms), a_trunc);
    summarize(
        "unmerged time ms",
        &ms_column(rows, |r| r.raw.ms),
        raw_trunc,
    );
    let b_leaves: usize = rows.iter().map(|r| r.b.plans).sum();
    let a_leaves: usize = rows.iter().map(|r| r.a.plans).sum();
    let merges: usize = rows.iter().map(|r| r.b.merges).sum();
    let a_merges: usize = rows.iter().map(|r| r.a.merges).sum();
    let kinds = rows.iter().fold(LeafKinds::default(), |mut acc, r| {
        acc.opponent_turn += r.b.kinds.opponent_turn;
        acc.opponent_choice += r.b.kinds.opponent_choice;
        acc.game_over += r.b.kinds.game_over;
        acc
    });
    println!(
        "total: (b) leaves {b_leaves}, (a) leaves {a_leaves} ({:.2} times (b)), (b) merges {merges}, \
         (a) merges {a_merges}",
        if b_leaves == 0 {
            0.0
        } else {
            a_leaves as f64 / b_leaves as f64
        }
    );
    println!(
        "leaf kinds ((b)): the opponent's turn {} / the opponent picks {} / the game ends {}",
        kinds.opponent_turn, kinds.opponent_choice, kinds.game_over
    );
}

fn print_tables(rows: &[Row]) {
    println!("\n== by turn ((b)) ==");
    println!("turn\tboards\tleaf median\tleaf 90%\tleaf max\ttruncated\tnode median");
    let mut by_turn: BTreeMap<u32, Vec<&Row>> = BTreeMap::new();
    for r in rows {
        by_turn.entry(r.turn).or_default().push(r);
    }
    for (turn, group) in by_turn {
        let mut leaves: Vec<f64> = group.iter().map(|r| r.b.plans as f64).collect();
        leaves.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut nodes: Vec<f64> = group.iter().map(|r| r.b.nodes as f64).collect();
        nodes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "{turn}\t{}\t{:.0}\t{:.0}\t{:.0}\t{}\t{:.0}",
            group.len(),
            quantile(&leaves, 0.5),
            quantile(&leaves, 0.9),
            leaves.last().copied().unwrap_or(0.0),
            group.iter().filter(|r| r.b.truncated).count(),
            quantile(&nodes, 0.5),
        );
    }
    let tables: [RowGroup; 3] = [
        ("by hand size", |r| r.hand, "cards"),
        ("by my board size", |r| r.my_board, "units"),
        ("by opponent board size", |r| r.opp_board, "units"),
    ];
    for (title, pick, unit) in tables {
        println!("\n== {title} ((b)) ==");
        println!("{unit}\tboards\tleaf median\tleaf 90%\tleaf max\ttruncated");
        let mut groups: BTreeMap<usize, Vec<&Row>> = BTreeMap::new();
        for r in rows {
            groups.entry(pick(r)).or_default().push(r);
        }
        for (n, group) in groups {
            let mut leaves: Vec<f64> = group.iter().map(|r| r.b.plans as f64).collect();
            leaves.sort_by(|a, b| a.partial_cmp(b).unwrap());
            println!(
                "{n}\t{}\t{:.0}\t{:.0}\t{:.0}\t{}",
                group.len(),
                quantile(&leaves, 0.5),
                quantile(&leaves, 0.9),
                leaves.last().copied().unwrap_or(0.0),
                group.iter().filter(|r| r.b.truncated).count(),
            );
        }
    }
}

fn card_names(catalog: &CardCatalog, game: &Game, seat: Seat) -> String {
    let p = game.player(seat);
    let hand: Vec<String> = p
        .hand
        .iter()
        .map(|h| {
            catalog
                .get(h.card)
                .map_or("?", |m| m.def.name.as_str())
                .to_string()
        })
        .collect();
    let board: Vec<String> = p
        .board
        .iter()
        .map(|u| {
            format!(
                "{} {}/{}",
                catalog.get(u.card).map_or("?", |m| m.def.name.as_str()),
                u.atk,
                u.life
            )
        })
        .collect();
    format!("hand[{}] board[{}]", hand.join(", "), board.join(", "))
}

/// 重い盤面10件。カードは何か、最初の行動ごとに葉がいくつになるか。
fn print_top(
    db: &CardDb,
    catalog: &CardCatalog,
    picked: &[Candidate],
    rows: &[Row],
    search: &PlanConfig,
) {
    println!("\n== the ten heaviest boards ((b) leaves) ==");
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i].b.plans));
    let mut attribution = PlanConfig {
        max_nodes: 10_000,
        max_time: None,
        ..search.clone()
    };
    attribution.keep_actions = false;
    for &i in order.iter().take(10) {
        let row = &rows[i];
        let cand = &picked[i];
        let det = candidate_board(db, cand, i);
        let seat = match row.seat {
            Seat::First => "first",
            Seat::Second => "second",
        };
        println!(
            "\n#{i} turn {} {seat} {} {}: leaves {} (nodes {}, clones {}, merges {}{}), (a) leaves {}, \
             unmerged sequences {}",
            row.turn,
            row.deck,
            row.class,
            row.b.plans,
            row.b.nodes,
            row.b.clones,
            row.b.merges,
            if row.b.truncated { ", truncated" } else { "" },
            row.a.plans,
            row.raw.plans,
        );
        println!("  me: {}", card_names(catalog, &det, cand.seat));
        println!(
            "  opponent: {}",
            card_names(catalog, &det, cand.seat.other())
        );
        let mut first: Vec<(Action, PlanReport)> = Vec::new();
        for action in det.legal_actions(db) {
            let mut child = det.clone();
            child.step(db, action).expect("legal");
            let report = match child.phase {
                Phase::Main(s) | Phase::Choosing(s) if s == cand.seat => {
                    enumerate_plans(db, &child, cand.seat, PlanKey::BoardKey, &attribution)
                }
                _ => PlanReport {
                    plans: 1,
                    ..PlanReport::default()
                },
            };
            first.push((action, report));
        }
        first.sort_by_key(|(_, r)| std::cmp::Reverse(r.plans));
        for (action, report) in first.iter().take(6) {
            println!(
                "    {} -> leaves {}{}",
                describe_action(&det, catalog, *action, Locale::Ja),
                report.plans,
                if report.truncated { "+" } else { "" }
            );
        }
    }
}

/// `board_key` でマージした盤面をいくつか調べる。
/// 2本の列を再生し、その先に起こりうることを比べる。
/// それぞれから合法手を実行し、1手先で到達できる盤面のキーの集合を比較する。
/// 集合の違いを、マージで失われうる盤面の手がかりにする。
///
/// マージ数が多い盤面から指定件数を調べる。
fn print_probes(db: &CardDb, picked: &[Candidate], rows: &[Row], probe_boards: usize) {
    println!("\n== checking the merges (board key, one ply ahead) ==");
    let config = PlanConfig {
        max_nodes: 50_000,
        max_time: None,
        keep_actions: true,
        max_probes: 16,
    };
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i].b.merges));
    let mut probes = 0usize;
    let mut same_key = 0usize;
    let mut same_actions = 0usize;
    let mut same_next = 0usize;
    let mut same_next_hash = 0usize;
    let mut failed = 0usize;
    let mut boards = 0usize;
    for &i in order.iter().take(probe_boards) {
        let cand = &picked[i];
        let det = candidate_board(db, cand, i);
        let report = enumerate_plans(db, &det, cand.seat, PlanKey::BoardKey, &config);
        boards += 1;
        for probe in &report.probes {
            let (Ok(first), Ok(second)) = (
                replay(db, &det, &probe.first),
                replay(db, &det, &probe.second),
            ) else {
                failed += 1;
                continue;
            };
            probes += 1;
            same_key += usize::from(board_key(&first) == board_key(&second));
            let actions_first = first.legal_actions(db);
            let actions_second = second.legal_actions(db);
            same_actions += usize::from(actions_first == actions_second);
            let mut keys_first = Vec::new();
            let mut keys_second = Vec::new();
            let mut hashes_first = Vec::new();
            let mut hashes_second = Vec::new();
            for &action in &actions_first {
                let mut child = first.clone();
                child.step(db, action).expect("legal");
                keys_first.push(board_key(&child));
                hashes_first.push(child.state_hash_with_internals());
            }
            for &action in &actions_second {
                let mut child = second.clone();
                child.step(db, action).expect("legal");
                keys_second.push(board_key(&child));
                hashes_second.push(child.state_hash_with_internals());
            }
            keys_first.sort_unstable();
            keys_second.sort_unstable();
            hashes_first.sort_unstable();
            hashes_second.sort_unstable();
            same_next += usize::from(keys_first == keys_second);
            same_next_hash += usize::from(hashes_first == hashes_second);
        }
    }
    println!(
        "{boards} boards (most merges first), {probes} merges ({failed} could not be replayed)"
    );
    println!(
        "  the two merged boards have the same key: {same_key}/{probes}, the same legal actions: \
         {same_actions}/{probes}"
    );
    println!(
        "  the same set of boards one ply ahead: {same_next}/{probes} (by state_hash_with_internals: \
         {same_next_hash}/{probes})"
    );
}

/// 探索の重い局面で元の盤面と候補の盤面の計画数を比べる。
/// 候補では相手の手札・相手のデッキ・後続の乱数状態が変わりうる。
fn print_true_boards(
    db: &CardDb,
    picked: &[Candidate],
    rows: &[Row],
    search: &PlanConfig,
    true_boards: usize,
) {
    println!("\n== the candidate board against the real board ==");
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i].b.plans));
    let mut same = 0usize;
    let mut different = 0usize;
    let mut truncated = 0usize;
    for &i in order.iter().take(true_boards) {
        let cand = &picked[i];
        let real = enumerate_plans(db, &cand.game, cand.seat, PlanKey::BoardKey, search);
        let det = rows[i].b.plans;
        truncated += usize::from(real.truncated);
        if real.plans == det && real.truncated == rows[i].b.truncated {
            same += 1;
        } else {
            different += 1;
            if different <= 5 {
                println!(
                    "  #{i} turn {}: real {} leaves / candidate {} leaves",
                    cand.turn, real.plans, det
                );
            }
        }
    }
    println!(
        "  of {} boards, the leaf count is equal for {same} and different for {different} \
         (truncated on the real side {truncated})",
        order.len().min(true_boards)
    );
}
