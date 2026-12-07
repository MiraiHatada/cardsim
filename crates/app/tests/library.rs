//! 利用者のDBの記録から、一覧の要約を作る。

use std::path::Path;

use cardsim_app::{Cards, GameSetup, RecordLibrary, Session, UserStore};
use cardsim_kamo::ResultValue;
use cardsim_record::move_count;

mod common;

/// デッキ名・`agent` を持つ対局の記録。行動を少し進めたもの。
fn record(cards: &Cards, seed: u64, actions: usize) -> cardsim_record::Record {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let players = [
        cardsim_app::deck_player(&sword, "greedy"),
        cardsim_app::deck_player(&dragon, "human"),
    ];
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    );
    let mut session = Session::start(cards, setup).expect("valid decks");
    let mut agent = cardsim_eumenides::RandomAgent::new(seed ^ 0x77);
    for _ in 0..actions {
        if session.is_over() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session.to_record(cards).expect("the record writes")
}

/// テストのDB `user/cardsim.db`。`name` ごとに分ける。
fn temp_store(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-record-library-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root.join("user").join("cardsim.db")
}

/// 一時ディレクトリを片付ける。
fn clean(path: &Path) {
    let root = path
        .parent()
        .and_then(Path::parent)
        .expect("the db is under the temporary root");
    let _ = std::fs::remove_dir_all(root);
}

/// ごみ箱に入っていない記録を `id` の昇順で返し、検索の欄を要約にする。
#[test]
fn the_library_lists_the_records_in_the_store_by_id() {
    let cards = common::test_cards();
    let record = record(&cards, 7, 5);
    assert!(move_count(&record) > 0, "the record has actions");

    let path = temp_store("list");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = cardsim_kamo::write_record(&record);
    let first = store
        .insert_record(&text)
        .expect("the first record is inserted");
    let second = store
        .insert_record(&text)
        .expect("the second record is inserted");

    let library = RecordLibrary::open(&store);
    assert_eq!(library.error, None);
    assert_eq!(library.records.len(), 2);
    let ids: Vec<_> = library.records.iter().map(|summary| summary.id).collect();
    assert_eq!(ids, [first, second], "the list is by id");

    let summary = &library.records[0];
    assert_eq!(summary.players[0].agent, "greedy");
    assert_eq!(summary.players[1].agent, "human");
    assert!(
        summary.players[0].deck_name.is_some(),
        "the deck name is kept"
    );
    assert_eq!(summary.players[0].deck_class.as_deref(), Some("sword"));
    assert_eq!(summary.result, ResultValue::Unfinished);
    // seedが7の対局で5手を進めた記録を書き出して手で数えた値：マリガン2つ、1ターン目の `play` と `end`、2ターン目の `play` で指し手は5つ。
    // 最後の `turn` の行は2。
    assert_eq!(summary.steps, 5);
    assert_eq!(summary.turns, 2);

    // ごみ箱に入れた記録は一覧に出ない。
    store.trash_record(first).expect("the record is trashed");
    let library = RecordLibrary::open(&store);
    let ids: Vec<_> = library.records.iter().map(|summary| summary.id).collect();
    assert_eq!(ids, [second]);

    clean(&path);
}

/// 記録の無いDBの一覧は空で、読めなかった理由も無い。
#[test]
fn an_empty_store_lists_no_records() {
    let path = temp_store("empty");
    let store = UserStore::open(&path).expect("the store opens");
    let library = RecordLibrary::open(&store);
    assert!(library.records.is_empty());
    assert_eq!(library.error, None);
    clean(&path);
}
