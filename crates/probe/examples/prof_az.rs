//! 1スレッドのAZ自己対局の計測。
//! リポジトリのルートで `cargo run -p cardsim-probe --release --example prof_az -- <net.bin> [games] [sims] [candidates]`。
//! 1局あたりの実時間と、その対局で集めた局面を使った処理ごとの費用を表示する。
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the example prints its measurements"
)]

use std::hint::black_box;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use clap::Parser;

use cardsim_belief::{KnownList, PlayerKnowledge, generate, open_decklist};
use cardsim_core::{Game, Phase, Seat};
use cardsim_eumenides::{AzAgent, AzConfig, AzNet};
use cardsim_files::{DataDirs, load_deck};

#[derive(Parser)]
#[command(
    about = "Measures one-thread AZ self-play: the wall time per game and the cost of each step on the positions collected in those games"
)]
struct Cli {
    #[arg(value_name = "net.bin", help = "Path of the net (.bin)")]
    net: String,
    #[arg(value_name = "games", default_value_t = 4, help = "Number of games")]
    games: u64,
    #[arg(
        value_name = "sims",
        default_value_t = 400,
        help = "Simulations per decision"
    )]
    sims: usize,
    #[arg(
        value_name = "candidates",
        default_value_t = 4,
        help = "Candidates per decision"
    )]
    candidates: usize,
}

fn main() {
    let Cli {
        net: net_path,
        games,
        sims,
        candidates,
    } = Cli::parse();
    let net_path = &net_path;

    // `Cards` を持たない入口なので、ここで一度だけ読む。
    let table = cardsim_cards::card_id_table();
    let catalog = cardsim_files::load_catalog(
        &DataDirs::from_env(None)
            .expect("the data root")
            .cards_json(cardsim_data::DataLang::Ja),
    )
    .unwrap();
    let mut db = cardsim_cards::card_db_at(None, &table).unwrap();
    catalog.overlay(&mut db);
    let a = load_deck(Path::new("fixtures/decks/sword_knights.damo"))
        .unwrap()
        .deck_list()
        .expand();
    let b = load_deck(Path::new("fixtures/decks/dragon_ramp.damo"))
        .unwrap()
        .deck_list()
        .expand();
    let bytes = std::fs::read(net_path).unwrap();
    let net = Arc::new(AzNet::from_bytes(&bytes, &db).unwrap());

    let mut positions: Vec<Game> = Vec::new();
    let mut decisions = 0u64;
    let mut checksum = 0u64;
    let t0 = Instant::now();
    for g in 0..games {
        let mut game = Game::new(&db, [a.clone(), b.clone()], 1000 + g).unwrap();
        let mut agents = [
            AzAgent::new(g * 2 + 1, AzConfig::selfplay(net.clone(), candidates, sims)),
            AzAgent::new(g * 2 + 2, AzConfig::selfplay(net.clone(), candidates, sims)),
        ];
        let mut steps = 0;
        while !matches!(game.phase, Phase::Over(_)) && steps < 2000 {
            let seat = game.deciding_seat().expect("the game is not over");
            if matches!(game.phase, Phase::Main(_) | Phase::Choosing(_)) {
                positions.push(game.clone());
                decisions += 1;
            }
            let (act, _) = agents[seat.index()].search_and_act(&db, &game);
            checksum = checksum.wrapping_mul(31).wrapping_add(act.index() as u64);
            game.step(&db, act).unwrap();
            steps += 1;
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(format!("{:?}", game.phase).len() as u64);
        println!("game {g}: {:?} steps={steps}", game.phase);
    }
    let el = t0.elapsed().as_secs_f64();
    println!(
        "{games} games, {decisions} decisions, {:.3} s/game, {:.2} ms/decision, checksum {checksum}",
        el / games as f64,
        el * 1e3 / decisions as f64
    );

    // 集めた局面を使った、処理ごとの計測。
    let n = positions.len();
    let reps = 20;
    let time = |label: &str, f: &mut dyn FnMut(&Game)| {
        let t = Instant::now();
        for _ in 0..reps {
            for p in &positions {
                f(p);
            }
        }
        let ns = t.elapsed().as_nanos() as f64 / (reps * n) as f64;
        println!("{label:>14}: {ns:8.0} ns");
    };
    let mut eval_bits = 0u64;
    for p in &positions {
        let (v, logits) = net.eval(&db, p, Seat::First);
        eval_bits = eval_bits
            .wrapping_mul(31)
            .wrapping_add(u64::from(v.to_bits()));
        for l in logits {
            eval_bits = eval_bits
                .wrapping_mul(31)
                .wrapping_add(u64::from(l.to_bits()));
        }
    }
    println!("eval bits checksum {eval_bits}");
    println!("Game size_of = {} bytes", std::mem::size_of::<Game>());
    time("clone", &mut |p| {
        black_box(p.clone());
    });
    time("legal_actions", &mut |p| {
        black_box(p.legal_actions(&db));
    });
    time("candidate", &mut |p| {
        let s = match p.phase {
            Phase::Main(s) | Phase::Choosing(s) => s,
            _ => Seat::First,
        };
        // 観測できない決定点（相手が選択中など）は測らない。
        if let (Ok(knowledge), Some(list)) = (PlayerKnowledge::observe(p, s), open_decklist(p, s)) {
            black_box(generate(&db, &knowledge, &KnownList::new(list), 7).ok());
        }
    });
    let spec = net.encoder.spec().clone();
    let mut floats = vec![0.0f32; spec.float_len];
    let mut cards = vec![0i32; spec.card_slots];
    time("encode", &mut |p| {
        net.encoder
            .encode_into(&db, p, Seat::First, &mut floats, &mut cards);
        black_box(&floats);
    });
    time("net.eval", &mut |p| {
        black_box(net.eval(&db, p, Seat::First));
    });
    time("clone+step", &mut |p| {
        let mut g = p.clone();
        let acts = g.legal_actions(&db);
        let a = acts[acts.len() / 2];
        black_box(g.step(&db, a).ok());
    });
}
