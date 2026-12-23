//! core の処理時間をランダム対局の局面で測る。
//! リポジトリのルートで `cargo run -p cardsim-probe --release --example step_bench -- <先手のデッキ> <後手のデッキ> [--games N] [--reps N] [--seed N]`。
//! seed を固定した `RandomAgent` どうしの対局を使い、見出し付きのTSVを標準出力に書き出す。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::collections::BTreeMap;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use clap::Parser;

use cardsim_core::{Action, CardDb, Game, Phase};
use cardsim_eumenides::{Agent, RandomAgent};
use cardsim_files::{DataDirs, load_deck};

/// FNV-1a 64の初期値と素数。
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Parser)]
#[command(
    about = "Measures the cost of clone, legal_actions and clone+step on random games without a net"
)]
struct Cli {
    #[arg(
        value_name = "first_deck",
        help = "Path of the first seat's deck (.damo)"
    )]
    first_deck: String,
    #[arg(
        value_name = "second_deck",
        help = "Path of the second seat's deck (.damo); the same file plays a mirror"
    )]
    second_deck: String,
    #[arg(long, value_name = "N", default_value_t = 40, help = "Number of games")]
    games: u64,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 40,
        help = "Timing repetitions per game"
    )]
    reps: u64,
    #[arg(
        long,
        value_name = "N",
        default_value_t = 1000,
        help = "First game seed"
    )]
    seed: u64,
}

fn main() {
    let cli = Cli::parse();
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .expect("the card catalog");
    let mut db = cardsim_cards::card_db_at(None, &table).expect("the card database");
    catalog.overlay(&mut db);
    let deck = |path: &str| {
        load_deck(Path::new(path))
            .expect("the deck")
            .deck_list()
            .expand()
    };
    let first = deck(&cli.first_deck);
    let second = deck(&cli.second_deck);

    println!("seed\tmark\titem\tpositions\tns_per_rep");
    for index in 0..cli.games {
        let game_seed = cli.seed.wrapping_add(index);
        measure_game(&db, &first, &second, game_seed, index, cli.reps);
    }
}

/// 対局ごとに局面を集めて各処理の時間を測る。
fn measure_game(
    db: &CardDb,
    first: &[cardsim_core::CardId],
    second: &[cardsim_core::CardId],
    seed: u64,
    index: u64,
    reps: u64,
) {
    let mut game = Game::new(db, [first.to_vec(), second.to_vec()], seed).expect("the game");
    let mut agents = [
        RandomAgent::new(index.wrapping_mul(2).wrapping_add(1)),
        RandomAgent::new(index.wrapping_mul(2).wrapping_add(2)),
    ];
    let mut all: Vec<Game> = Vec::new();
    let mut groups: BTreeMap<String, Vec<Game>> = BTreeMap::new();
    let mut mark = FNV_OFFSET;
    let mut steps = 0u32;
    while !game.is_over() && steps < 2000 {
        let Some(seat) = game.deciding_seat() else {
            break;
        };
        let actions = game.legal_actions(db);
        fnv_u64(&mut mark, actions.len() as u64);
        for action in &actions {
            fnv_u64(&mut mark, action.index() as u64);
        }
        let chosen = agents[seat.index()].act(db, &game);
        fnv_u64(&mut mark, chosen.index() as u64);
        if matches!(game.phase, Phase::Main(_) | Phase::Choosing(_)) {
            let kind = action_kind(actions[actions.len() / 2]);
            groups.entry(kind).or_default().push(game.clone());
            all.push(game.clone());
        }
        game.step(db, chosen).expect("a legal action");
        steps += 1;
    }
    for (item, positions, ns) in measure_positions(db, &all, &groups, reps) {
        println!("{seed}\t{mark:016x}\t{item}\t{positions}\t{ns:.0}");
    }
}

/// 項目ごとに対象の局面を測り、反復1回あたりの合計時間（ns）を返す。
fn measure_positions(
    db: &CardDb,
    all: &[Game],
    groups: &BTreeMap<String, Vec<Game>>,
    reps: u64,
) -> Vec<(String, usize, f64)> {
    let mut rows = Vec::new();
    if all.is_empty() {
        rows.push(("clone".to_string(), 0, 0.0));
        rows.push(("legal_actions".to_string(), 0, 0.0));
    } else {
        let ns = total_ns_per_rep(all, reps, |position| {
            black_box(position.clone());
        });
        rows.push(("clone".to_string(), all.len(), ns));
        let ns = total_ns_per_rep(all, reps, |position| {
            black_box(position.legal_actions(db));
        });
        rows.push(("legal_actions".to_string(), all.len(), ns));
    }
    let mut step_total = 0.0;
    let mut step_positions = 0usize;
    let mut kind_rows = Vec::new();
    for (kind, positions) in groups {
        if positions.is_empty() {
            continue;
        }
        let ns = total_ns_per_rep(positions, reps, |position| {
            let mut game = position.clone();
            let actions = game.legal_actions(db);
            let action = actions[actions.len() / 2];
            game.step(db, action).expect("a legal action");
            // 進めた盤面の書き換えが最適化で省かれないようにする。
            black_box(&game);
        });
        step_total += ns;
        step_positions += positions.len();
        kind_rows.push((format!("clone+step:{kind}"), positions.len(), ns));
    }
    rows.push(("clone+step".to_string(), step_positions, step_total));
    rows.extend(kind_rows);
    rows
}

/// 対象の局面を繰り返し測り、経過時間を反復回数で割る。
fn total_ns_per_rep(positions: &[Game], reps: u64, measure: impl Fn(&Game)) -> f64 {
    if reps == 0 {
        return 0.0;
    }
    let start = Instant::now();
    for _ in 0..reps {
        for position in positions {
            measure(position);
        }
    }
    start.elapsed().as_nanos() as f64 / reps as f64
}

/// 版ごとの `Action` のバリアントを列挙せず、`Debug` 出力の先頭から行動の種類を取る。
fn action_kind(action: Action) -> String {
    format!("{action:?}")
        .chars()
        .take_while(|character| character.is_alphanumeric())
        .collect()
}

/// `value` のリトルエンディアン表現をFNV-1a 64に取り込む。
fn fnv_u64(hash: &mut u64, value: u64) {
    for byte in value.to_le_bytes() {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}
