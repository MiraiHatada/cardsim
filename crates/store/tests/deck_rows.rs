//! デッキの表：書き込み・一覧・ごみ箱・トランザクションの単位。
//!
//! カードIDテーブルを知らないので、デッキは自作のカード（`cardsim-testcards`）の名前・クラス・カードIDと枚数で作る。

use std::path::{Path, PathBuf};

use cardsim_core::Class;
use cardsim_kamo::CardEntry;
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};
use cardsim_store::{DeckId, NewDeck, UserStore};
use cardsim_testcards::TestDeck;
use rusqlite::Connection;

/// テストのDB `user/cardsim.db`。`name` ごとに分ける。
fn temp_store(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cardsim-store-{}-{name}", std::process::id()));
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

/// 取り込むときに確定する形式。
fn format() -> Format {
    Format::rotation(Environment::new(10, 0))
}

/// 自作のカードのクラスの語を `Class` に直す。
fn class(name: &str) -> Class {
    match name {
        "Sword" => Class::Sword,
        "Dragon" => Class::Dragon,
        other => panic!("the test cards have no class {other}"),
    }
}

/// 自作のデッキのカードの行（カードIDの昇順）。
fn rows(deck: &TestDeck) -> Vec<CardEntry> {
    let mut rows: Vec<CardEntry> = deck
        .cards
        .iter()
        .map(|&(id, count)| CardEntry {
            id,
            count: u32::try_from(count).expect("a test deck has at most 40 cards"),
        })
        .collect();
    rows.sort_by_key(|entry| entry.id);
    rows
}

/// 表に書くデッキ1件。
fn new_deck<'a>(name: &'a str, class: Class, cards: &'a [CardEntry]) -> NewDeck<'a> {
    NewDeck {
        name,
        class,
        format: format(),
        cards,
    }
}

/// デッキを1件書いてIDを返す。
fn insert(store: &mut UserStore, deck: &NewDeck<'_>) -> DeckId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_deck(deck).expect("the deck is inserted");
    write.commit().expect("the write commits");
    id
}

/// 表から戻したデッキは、書いた名前・クラス・形式・カードの行と同じ。
#[test]
fn a_deck_round_trips_through_the_table() {
    let path = temp_store("round-trip");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, class(sword.class), &rows));

    let listed = store.list_decks().expect("the decks are listed");
    assert_eq!(listed.len(), 1);
    let stored = &listed[0];
    assert_eq!(stored.id, id);
    assert_eq!(stored.name(), sword.name);
    assert_eq!(stored.file.class(), Class::Sword);
    assert_eq!(stored.file.format(), Some(format()));
    let found: Vec<CardEntry> = stored
        .file
        .deck
        .cards
        .iter()
        .map(|card| card.value)
        .collect();
    assert_eq!(found, rows);

    let one = store.deck(id).expect("the deck is readable");
    assert_eq!(one.as_ref(), Some(stored));
    assert_eq!(store.deck(DeckId::new(999)).expect("no rows"), None);
    clean(&path);
}

/// アンリミテッドとインフィニティの形式も、一覧の連番とともに戻る。
#[test]
fn every_format_round_trips_through_the_table() {
    let path = temp_store("formats");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let formats = [
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(2),
            },
            Environment::new(10, 1),
        ),
        Format::new(FormatKind::Infinity, Environment::new(9, 0)),
    ];
    let mut ids = Vec::new();
    for (index, format) in formats.into_iter().enumerate() {
        ids.push(insert(
            &mut store,
            &NewDeck {
                name: sword.name,
                class: Class::Sword,
                format,
                cards: &rows,
            },
        ));
        assert_eq!(
            store
                .deck(ids[index])
                .expect("the deck")
                .expect("stored")
                .file
                .format(),
            Some(format)
        );
    }
    // アンリミテッドでない行の一覧の連番は空。
    drop(store);
    let connection = Connection::open(&path).expect("the database opens");
    let limits: Option<i64> = connection
        .query_row(
            "SELECT created_limits FROM decks WHERE id = ?1",
            [ids[1].raw()],
            |row| row.get(0),
        )
        .expect("the row reads");
    assert_eq!(limits, None);
    clean(&path);
}

/// 同じ名前のデッキは別のIDで2つ持てる。一覧は `id` の昇順。
#[test]
fn decks_with_the_same_name_are_kept_apart_and_listed_by_id() {
    let path = temp_store("same-name");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let first = insert(&mut store, &new_deck("同じ名前", Class::Sword, &rows));
    let second = insert(&mut store, &new_deck("同じ名前", Class::Sword, &rows));
    let third = insert(&mut store, &new_deck("三つ目", Class::Dragon, &rows));
    assert!(first < second && second < third);
    let listed = store.list_decks().expect("the decks are listed");
    let ids: Vec<DeckId> = listed.iter().map(|deck| deck.id).collect();
    assert_eq!(ids, [first, second, third]);
    assert_eq!(listed[0].name(), "同じ名前");
    assert_eq!(listed[1].name(), "同じ名前");
    assert_eq!(listed[2].name(), "三つ目");
    clean(&path);
}

/// ごみ箱に入れると一覧から消え、戻すとまた現れる。
#[test]
fn the_trash_hides_a_deck_and_the_restore_brings_it_back() {
    let path = temp_store("trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, dragon] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let other = insert(&mut store, &new_deck(dragon.name, Class::Dragon, &rows));

    store.trash_deck(id).expect("the deck is trashed");
    let listed: Vec<DeckId> = store
        .list_decks()
        .expect("the decks are listed")
        .iter()
        .map(|deck| deck.id)
        .collect();
    assert_eq!(listed, [other]);
    let trashed: Vec<DeckId> = store
        .trashed_decks()
        .expect("the trash is listed")
        .iter()
        .map(|deck| deck.id)
        .collect();
    assert_eq!(trashed, [id]);

    store.restore_deck(id).expect("the deck is restored");
    let listed: Vec<DeckId> = store
        .list_decks()
        .expect("the decks are listed")
        .iter()
        .map(|deck| deck.id)
        .collect();
    assert_eq!(listed, [id, other]);
    assert!(
        store
            .trashed_decks()
            .expect("the trash is empty")
            .is_empty()
    );

    // 無いIDはエラー。
    assert!(store.trash_deck(DeckId::new(999)).is_err());
    assert!(store.restore_deck(DeckId::new(999)).is_err());
    clean(&path);
}

/// 確定していないトランザクションは、書いた行を残さない。
#[test]
fn a_write_that_is_not_committed_leaves_no_rows() {
    let path = temp_store("dropped");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    {
        let mut write = store.write().expect("the write starts");
        write
            .insert_deck(&new_deck(sword.name, Class::Sword, &rows))
            .expect("the deck is inserted");
        // 確定せずに捨てる。
    }
    assert!(store.list_decks().expect("the decks are listed").is_empty());
    clean(&path);
}

/// 確定したデッキは、同じファイルを開いている別の `UserStore` からも読める。
#[test]
fn another_store_sees_the_committed_deck() {
    let path = temp_store("two-stores");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let mut first = UserStore::open(&path).expect("the first store opens");
    let second = UserStore::open(&path).expect("the second store opens while the first is open");
    let id = insert(&mut first, &new_deck(sword.name, Class::Sword, &rows));
    let listed = second
        .list_decks()
        .expect("the second store lists the decks");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, id);
    assert_eq!(listed[0].name(), sword.name);
    clean(&path);
}

/// デッキの時刻はUNIXの秒で、入れたときは `added_at` と `updated_at` が同じ。
#[test]
fn the_deck_times_are_seconds_since_the_epoch() {
    let path = temp_store("deck-times");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    drop(store);
    let connection = Connection::open(&path).expect("the database opens");
    let (added, updated, deleted): (i64, i64, Option<i64>) = connection
        .query_row(
            "SELECT added_at, updated_at, deleted_at FROM decks WHERE id = ?1",
            [id.raw()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("the times read");
    assert_eq!(added, updated);
    assert!(
        (1_600_000_000..100_000_000_000).contains(&added),
        "the time is not in seconds: {added}"
    );
    assert_eq!(deleted, None);
    clean(&path);
}

/// 途中で失敗したトランザクションは確定できず、入れかけた行も残らない。
#[test]
fn a_broken_write_cannot_commit_and_leaves_no_rows() {
    let path = temp_store("broken");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let duplicate = [rows[0], rows[0]];
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .insert_deck(&new_deck(sword.name, Class::Sword, &duplicate))
            .expect_err("the same card id is written twice");
        assert!(write.commit().is_err(), "a broken write did not commit");
        drop(error);
    }
    assert!(store.list_decks().expect("the decks are listed").is_empty());
    clean(&path);
}
