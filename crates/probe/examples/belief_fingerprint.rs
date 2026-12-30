//! 候補生成の変更前後で対局を別々に実行し、標本番号と候補番号ごとに候補の要約を比べる。
//! 要約には仮説の相手デッキ、非公開の手札・デッキ・消滅したカード、近似の並び、検査結果を記録する。
//! 完了した出来事は件数とハッシュ、盤面は内部状態を含む場合と除く場合のハッシュで比べる。
//!
//! 書き出し：
//! `cargo run -p cardsim-probe --release --example belief_fingerprint -- --out <file> [--games N] [--seed S] [--candidates K] [--moves M,..] [--decks <dir>]`
//! 比較：
//! `cargo run -p cardsim-probe --release --example belief_fingerprint -- --left <a> --right <b>`
//!
//! `belief_bench` の `known` と同じ条件で、指定した範囲の対局から `--moves` の手数（既定は10・30・60）の標本を取る。
//! 観測者はその時点で行動を選ぶプレイヤー。事前分布には実際の相手デッキのリストを使う。
//! `--decks` を指定すると、指定ディレクトリの異なるデッキ2つの組を順に使って対局する。
//! 各標本では `seed + k`（`k = 0..candidates`）で候補を作る。既定の候補数は `belief_bench` と同じ4。
//! 書き出した後に、作れた候補の数と、それらの候補を作るために進め直した回数の合計を出す。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements and differences"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::Parser;

use cardsim_belief::{Generator, Hypothesis, KnownList, OpponentHidden, PlayerKnowledge};
use cardsim_core::{CardDb, CardId, Class, Game, Phase, Rng, Seat};
use cardsim_eumenides::{Agent, GreedyAgent};
use cardsim_files::{list_decks, load_deck};
use cardsim_probe::fuzz::{card_pool, random_deck};
use cardsim_probe::pair_of;

/// 対局のデッキの取り方。
enum DeckSource {
    /// 対局の番号が偶数なら見本のデッキ2つ、奇数ならランダムなデッキ。
    FixturesAndRandom([Vec<CardId>; 2]),
    /// 一覧から選んだ異なるデッキ2つの組。
    Pairs(Vec<Vec<CardId>>),
}

struct Sample {
    threshold: usize,
    game: Game,
    observer: Seat,
}

#[derive(Parser)]
#[command(about = "Writes or compares summaries of generated candidates")]
struct Cli {
    #[arg(
        long,
        value_name = "N",
        default_value_t = 200,
        help = "Number of games"
    )]
    games: u64,
    #[arg(long, value_name = "S", default_value_t = 0, help = "First seed")]
    seed: u64,
    #[arg(
        long,
        value_name = "K",
        default_value_t = 4,
        help = "Candidates per sample"
    )]
    candidates: usize,
    #[arg(
        long,
        value_name = "M",
        value_delimiter = ',',
        default_values_t = [10, 30, 60],
        help = "Numbers of actions at which to sample a game"
    )]
    moves: Vec<usize>,
    #[arg(long, value_name = "file", help = "Write the summaries to this file")]
    out: Option<PathBuf>,
    #[arg(long, value_name = "file", help = "Left side of a comparison")]
    left: Option<PathBuf>,
    #[arg(long, value_name = "file", help = "Right side of a comparison")]
    right: Option<PathBuf>,
    #[arg(
        long,
        value_name = "dir",
        help = "Play the pairs of decks of this directory in turn"
    )]
    decks: Option<PathBuf>,
}

fn main() {
    let mut cli = Cli::parse();
    cli.moves.sort_unstable();
    cli.moves.dedup();
    match (cli.left, cli.right, cli.out) {
        (Some(left), Some(right), None) => {
            compare(&left, &right);
        }
        (None, None, Some(out)) => {
            write_summaries(
                &out,
                cli.decks.as_deref(),
                cli.games,
                cli.seed,
                cli.candidates,
                &cli.moves,
            );
        }
        _ => {
            eprintln!("give either --out <file> or both --left <file> and --right <file>");
            std::process::exit(2);
        }
    }
}

fn write_summaries(
    out: &Path,
    decks: Option<&Path>,
    games: u64,
    seed: u64,
    candidates: usize,
    moves: &[usize],
) {
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &cardsim_files::DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .expect("load cards.json");
    let mut db = cardsim_cards::card_db_at(None, &table).expect("build the card database");
    catalog.overlay(&mut db);
    let source = match decks {
        Some(dir) => DeckSource::Pairs(
            list_decks(dir)
                .expect("the deck directory")
                .into_iter()
                .map(|(_, deck)| deck.deck_list().expand())
                .collect(),
        ),
        None => DeckSource::FixturesAndRandom(
            [cardsim_probe::SWORD_DECK, cardsim_probe::DRAGON_DECK].map(|path| {
                load_deck(Path::new(path))
                    .expect("deck")
                    .deck_list()
                    .expand()
            }),
        ),
    };
    if let DeckSource::Pairs(list) = &source {
        assert!(
            list.len() >= 2,
            "the deck directory needs two decks or more"
        );
    }
    let samples = collect(&db, &source, games, seed, moves);
    let mut text = String::new();
    writeln!(
        text,
        "# belief_fingerprint v1 games={games} seed={seed} candidates={candidates}"
    )
    .unwrap();
    let mut written = 0usize;
    let mut made = 0usize;
    let mut restarts = 0usize;
    for &threshold in moves {
        for (sample_index, sample) in samples
            .iter()
            .filter(|s| s.threshold == threshold)
            .enumerate()
        {
            let knowledge = PlayerKnowledge::observe(&sample.game, sample.observer)
                .expect("a decision point of the observer");
            let truth =
                Hypothesis::from_truth(&sample.game, sample.observer).expect("a sealed game");
            let prior = KnownList::new(truth.opponent_deck);
            let generator = Generator::new(&db, &knowledge);
            for k in 0..candidates {
                let candidate_seed = seed + k as u64;
                let key = format!("move={threshold} sample={sample_index} k={k}");
                writeln!(text, "[{key}]").unwrap();
                match generator.generate(&prior, candidate_seed) {
                    Ok(candidate) => {
                        made += 1;
                        restarts += candidate.restarts;
                        let hidden = OpponentHidden::from_truth(&candidate.game, sample.observer);
                        let (trace_len, trace_hash_a, trace_hash_b) =
                            trace_summary(&candidate.hypothesis.completed);
                        writeln!(
                            text,
                            "status=ok seed={candidate_seed} check={}",
                            cardsim_belief::check(&db, &knowledge, &candidate.hypothesis).passed()
                        )
                        .unwrap();
                        writeln!(
                            text,
                            "opponent_deck={:?}",
                            candidate.hypothesis.opponent_deck
                        )
                        .unwrap();
                        writeln!(text, "hand={:?}", hidden.zones.hand).unwrap();
                        writeln!(text, "hidden_deck={:?}", hidden.zones.deck).unwrap();
                        writeln!(text, "banished={:?}", hidden.zones.banished).unwrap();
                        writeln!(text, "approximations={:?}", candidate.approximations).unwrap();
                        writeln!(text, "restarts={}", candidate.restarts).unwrap();
                        writeln!(
                            text,
                            "trace_len={trace_len} trace_hash_a={trace_hash_a:016x} trace_hash_b={trace_hash_b:016x}"
                        )
                        .unwrap();
                        writeln!(
                            text,
                            "game_hash={:016x} game_hash_internals={:016x}",
                            candidate.game.state_hash(),
                            candidate.game.state_hash_with_internals()
                        )
                        .unwrap();
                    }
                    Err(error) => {
                        writeln!(text, "status=err seed={candidate_seed} error={error:?}").unwrap();
                    }
                }
                writeln!(text).unwrap();
                written += 1;
            }
        }
    }
    std::fs::write(out, text).expect("write the summaries");
    println!(
        "wrote {written} candidates from {} samples to {}",
        samples.len(),
        out.display()
    );
    println!("made {made} of {written} candidates, {restarts} restarts in the made ones");
}

fn compare(left: &Path, right: &Path) {
    let left_text = std::fs::read_to_string(left).expect("read the left file");
    let right_text = std::fs::read_to_string(right).expect("read the right file");
    let left_records = parse(&left_text);
    let right_records = parse(&right_text);
    let mut mismatches = 0usize;
    let mut missing = 0usize;
    let mut extra = 0usize;
    let mut shown = 0usize;
    for (key, fields) in &left_records {
        match right_records.get(key) {
            None => {
                missing += 1;
                if shown < 10 {
                    println!("missing on the right: {key}");
                    shown += 1;
                }
            }
            Some(other) if other != fields => {
                mismatches += 1;
                if shown < 10 {
                    println!("differs: {key}");
                    for name in fields.keys().chain(other.keys()) {
                        if fields.get(name) != other.get(name) {
                            println!(
                                "  {name}: left={:?} right={:?}",
                                fields.get(name),
                                other.get(name)
                            );
                        }
                    }
                    shown += 1;
                }
            }
            Some(_) => {}
        }
    }
    for key in right_records.keys() {
        if !left_records.contains_key(key) {
            extra += 1;
            if shown < 10 {
                println!("extra on the right: {key}");
                shown += 1;
            }
        }
    }
    println!(
        "compared {} entries: identical {} mismatched {} missing_right {} extra_right {}",
        left_records.len().max(right_records.len()),
        left_records
            .iter()
            .filter(|(k, v)| right_records.get(*k).is_some_and(|o| o == *v))
            .count(),
        mismatches,
        missing,
        extra
    );
    if mismatches + missing + extra > 0 {
        std::process::exit(1);
    }
}

fn parse(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut records: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current_key: Option<String> = None;
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(key) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current_key = Some(key.to_string());
            records.entry(key.to_string()).or_default();
            continue;
        }
        let (name, value) = line.split_once('=').expect("a field line");
        let key = current_key.as_ref().expect("a field belongs to a record");
        records
            .get_mut(key)
            .expect("the record exists")
            .insert(name.to_string(), value.to_string());
    }
    records
}

fn trace_summary(trace: &cardsim_core::Trace) -> (usize, u64, u64) {
    let mut count = 0usize;
    let mut a = 0xcbf2_9ce4_8422_2325u64;
    let mut b = 0x9e37_79b9_7f4a_7c15u64;
    for event in trace.events() {
        let text = format!("{event:?}");
        for byte in text.bytes() {
            a ^= u64::from(byte);
            a = a.wrapping_mul(0x0000_0100_0000_01b3);
            b = b.wrapping_mul(0x0000_0100_0000_01b3) ^ u64::from(byte);
        }
        a ^= 0xff;
        a = a.wrapping_mul(0x0000_0100_0000_01b3);
        count += 1;
    }
    (count, a, b)
}

fn collect(
    db: &CardDb,
    source: &DeckSource,
    games: u64,
    seed: u64,
    moves: &[usize],
) -> Vec<Sample> {
    let workers = std::thread::available_parallelism()
        .map(std::num::NonZero::get)
        .unwrap_or(1);
    let mut out: Vec<(u64, Vec<Sample>)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers as u64)
            .map(|w| {
                s.spawn(move || {
                    let mut out = Vec::new();
                    for g in (w..games).step_by(workers) {
                        out.push((g, play(db, source, seed + g, g, moves)));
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

/// `moves` は昇順。
fn play(db: &CardDb, source: &DeckSource, seed: u64, index: u64, moves: &[usize]) -> Vec<Sample> {
    let decks = match source {
        DeckSource::FixturesAndRandom(fixtures) if index.is_multiple_of(2) => fixtures.clone(),
        DeckSource::FixturesAndRandom(_) => {
            let mut rng = Rng::new(seed ^ 0xBE11_EF00);
            let classes = [Class::Sword, Class::Dragon];
            classes.map(|c| random_deck(db, &card_pool(db, c), &mut rng))
        }
        DeckSource::Pairs(list) => pair_of(index, list.len()).map(|i| list[i].clone()),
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
        if next < moves.len() && actions >= moves[next] && matches!(game.phase, Phase::Main(_)) {
            samples.push(Sample {
                threshold: moves[next],
                game: game.clone(),
                observer: seat,
            });
            next += 1;
            while next < moves.len() && actions >= moves[next] {
                next += 1;
            }
        }
        let action = agents[seat.index()].act(db, &game);
        game.step(db, action).expect("a legal action");
        actions += 1;
    }
    samples
}
