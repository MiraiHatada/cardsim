//! 対局を回すサービスの約束：集計はスレッドの数によらず、記録は1局ずつ呼び手へ渡る。

use std::sync::{Arc, Mutex};

use cardsim_arena::{AgentKind, Matchup, Side, play_games, random_game};
use cardsim_core::{CardDb, Class};
use cardsim_eumenides::MctsConfig;
use cardsim_loadout::{Environment, Format};
use cardsim_record::{Record, replay};

fn matchup(agents: [AgentKind; 2]) -> Matchup {
    let [sword, dragon] = cardsim_testcards::decks();
    Matchup {
        sides: [
            Side {
                deck: sword.ids(),
                name: Some(sword.name.to_string()),
                class: Class::Sword,
            },
            Side {
                deck: dragon.ids(),
                name: None,
                class: Class::Dragon,
            },
        ],
        agents,
        mcts: [MctsConfig::default(), MctsConfig::default()],
        az: [None, None],
        format: Format::rotation(Environment::new(10, 0)),
    }
}

fn db() -> CardDb {
    cardsim_testcards::db()
}

/// 対局ごとの seed は対局の番号で決まるので、1本でも3本でも同じ集計になる。
#[test]
fn the_stats_do_not_depend_on_the_number_of_threads() {
    let db = db();
    let matchup = matchup([AgentKind::Greedy; 2]);
    let one = play_games(&db, &matchup, 3, 5, 1, 5_000, None);
    let three = play_games(&db, &matchup, 3, 5, 3, 5_000, None);
    assert_eq!(one, three);
    assert_eq!(
        one.games_a_first + one.games_a_second,
        3,
        "every game is counted once"
    );
}

/// 記録は、終わった対局ごとに値で呼び手へ渡る。溜めず、seed も添える。
#[test]
fn each_game_hands_its_record_to_the_caller() {
    let db = db();
    let matchup = matchup([AgentKind::Greedy; 2]);
    let records: Arc<Mutex<Vec<(u64, Record)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&records);
    let stats = play_games(
        &db,
        &matchup,
        2,
        0,
        2,
        5_000,
        Some(&move |seed, record| {
            sink.lock().expect("the records").push((seed, record));
        }),
    );
    assert_eq!(stats.stuck, 0, "both games end before the step limit");
    let mut records = records.lock().expect("the records");
    records.sort_by_key(|(seed, _)| *seed);
    assert_eq!(
        records.iter().map(|(seed, _)| *seed).collect::<Vec<_>>(),
        [0, 1]
    );
    for (seed, record) in records.iter() {
        let replayed = replay(&db, record).expect("the record replays");
        assert!(replayed.agrees(), "seed {seed}: the record drifts");
    }
}

/// 一様ランダムの1局は、上限までに終われば手数を返す。
#[test]
fn a_random_game_counts_the_actions_it_played() {
    let db = db();
    let [sword, dragon] = cardsim_testcards::decks();
    let result = random_game(&db, [sword.ids(), dragon.ids()], 3, 5_000);
    assert!(result.is_some(), "the game ends before the step limit");
    assert!(result.expect("a result").1 > 0);
}
