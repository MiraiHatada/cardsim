//! カードIDテーブルのカードでルールの fuzz を回す。
//!
//! 取得したデータを読まないので、データの無い環境でも実行できる。
//! 不変条件の検査は `cardsim_probe::fuzz` のものを使う。

use cardsim_core::CardDb;
use cardsim_probe::fuzz::{self, Failure, FuzzOptions, Setup};

const GAMES: u64 = 50;

fn table_db() -> CardDb {
    cardsim_cards::card_db()
}

#[test]
fn card_id_table_cards_keep_the_invariants() {
    let db = table_db();
    let db = &db;
    let opts = FuzzOptions::default();
    let opts = &opts;
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get) as u64;
    let results: Vec<Vec<Failure>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                s.spawn(move || {
                    let mut failures = Vec::new();
                    for seed in (w..GAMES).step_by(workers as usize) {
                        let setup = Setup::from_seed(db, seed);
                        if let Err(failure) = fuzz::run_catching(db, &setup, opts) {
                            failures.push(failure);
                        }
                    }
                    failures
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("worker"))
            .collect()
    });
    let mut failures: Vec<Failure> = results.into_iter().flatten().collect();
    failures.sort_by_key(|failure| failure.seed);
    if let Some(first) = failures.first() {
        panic!("{} failing games, the first: {first}", failures.len());
    }
}
