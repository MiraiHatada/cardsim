//! デッキの表：書き込み・一覧・ごみ箱・トランザクションの単位。
//!
//! カードIDテーブルを知らないので、デッキは自作のカード（`cardsim-testcards`）の名前・クラス・カードIDと枚数で作る。

use std::path::{Path, PathBuf};

use cardsim_core::Class;
use cardsim_kamo::CardEntry;
use cardsim_loadout::{DeckList, Environment, Format, FormatKind, LimitId};
use cardsim_store::{DeckId, DeckSave, DeckVersionId, NewDeck, StoredDeck, UserStore};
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

/// カードの行から組んだデッキ。
fn deck_list(class: Class, cards: &[CardEntry]) -> DeckList {
    DeckList::from_entries(class, cards.iter().map(|card| (card.id, card.count)))
}

/// デッキの中身を版として保存する。
fn save(
    store: &mut UserStore,
    id: DeckId,
    class: Class,
    format: Format,
    cards: &[CardEntry],
) -> DeckSave {
    let mut write = store.write().expect("the write starts");
    let saved = write
        .save_deck(id, &deck_list(class, cards), format)
        .expect("the version saves");
    write.commit().expect("the write commits");
    saved
}

/// 版の中身に戻す。
fn restore(store: &mut UserStore, version: DeckVersionId) -> DeckSave {
    let mut write = store.write().expect("the write starts");
    let saved = write
        .restore_deck_version(version)
        .expect("the version restores");
    write.commit().expect("the write commits");
    saved
}

/// DBから戻したデッキのカードの行。
fn stored_rows(deck: &StoredDeck) -> Vec<CardEntry> {
    deck.file.deck.cards.iter().map(|card| card.value).collect()
}

/// デッキの `updated_at`。
fn updated_at(path: &Path, id: DeckId) -> i64 {
    let connection = Connection::open(path).expect("the database opens");
    connection
        .query_row(
            "SELECT updated_at FROM decks WHERE id = ?1",
            [id.raw()],
            |row| row.get(0),
        )
        .expect("the time reads")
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
            "SELECT created_limits FROM deck_versions WHERE deck_id = ?1 AND number = 1",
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

/// ごみ箱のデッキは、入れた新しい順に並ぶ。同じ秒でも、後から入れたものが先。
#[test]
fn the_deck_trash_lists_the_deck_that_went_in_last_first() {
    let path = temp_store("deck-trash-order");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let first = insert(&mut store, &new_deck("一", Class::Sword, &rows));
    let second = insert(&mut store, &new_deck("二", Class::Sword, &rows));
    let third = insert(&mut store, &new_deck("三", Class::Sword, &rows));
    // IDの順でも逆順でもない並びで入れる。
    for id in [third, first, second] {
        store.trash_deck(id).expect("the deck is trashed");
    }
    // どれも同じ秒に入れたことにする。秒だけでは前後が決まらない。
    let connection = Connection::open(&path).expect("the database opens");
    connection
        .execute("UPDATE decks SET deleted_at = 1000", [])
        .expect("the trash time is made the same");
    drop(connection);

    let trashed: Vec<DeckId> = store
        .trashed_decks()
        .expect("the trash is listed")
        .iter()
        .map(|deck| deck.id)
        .collect();
    assert_eq!(
        trashed,
        [second, first, third],
        "the deck that went in last is first"
    );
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

/// カードを変えて保存すると版2ができ、版1は元のまま読める。
#[test]
fn saving_changed_cards_creates_the_next_version_and_keeps_the_first() {
    let path = temp_store("save-changed");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let mut changed = rows.clone();
    changed[0].count -= 1;

    let saved = save(&mut store, id, Class::Sword, format(), &changed);
    assert!(matches!(saved, DeckSave::Saved(_)), "{saved:?}");
    let versions = store.deck_versions(id).expect("the versions are listed");
    assert_eq!(versions.len(), 2);
    assert_eq!(saved.version(), versions[1].id);
    assert_eq!(versions[0].number, 1);
    assert_eq!(versions[0].cards, rows, "version 1 keeps its cards");
    assert_eq!(versions[1].number, 2);
    assert_eq!(versions[1].cards, changed);
    assert_eq!(
        store.deck_version(versions[0].id).expect("version 1 reads"),
        Some(versions[0].clone()),
        "version 1 is still readable"
    );
    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(stored.version_id, versions[1].id);
    assert_eq!(stored.version_number, 2);
    assert_eq!(stored_rows(&stored), changed);
    clean(&path);
}

/// 同じカードなら、組んだときの環境が違っても版が増えず、最新の版の環境も変わらない。
#[test]
fn saving_the_same_contents_in_another_environment_keeps_the_latest_version() {
    let path = temp_store("save-same");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let before = store.deck(id).expect("the deck reads").expect("stored");
    let time = updated_at(&path, id);

    let saved = save(
        &mut store,
        id,
        Class::Sword,
        Format::rotation(Environment::new(10, 3)),
        &rows,
    );
    assert!(matches!(saved, DeckSave::Unchanged(_)), "{saved:?}");
    assert_eq!(saved.version(), before.version_id);
    let versions = store.deck_versions(id).expect("the versions are listed");
    assert_eq!(versions.len(), 1, "no version is made");
    assert_eq!(
        versions[0].format,
        format(),
        "the environment of the version is unchanged"
    );
    assert_eq!(updated_at(&path, id), time, "the updated time is unchanged");
    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(stored.file.format(), Some(format()));
    assert_eq!(stored.version_id, before.version_id);
    clean(&path);
}

/// 形式の語だけが違うと、版が増える。
#[test]
fn a_format_word_change_creates_a_new_version() {
    let path = temp_store("save-format");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let unlimited = Format::new(
        FormatKind::Unlimited {
            limits: LimitId::new(2),
        },
        Environment::new(10, 0),
    );

    let saved = save(&mut store, id, Class::Sword, unlimited, &rows);
    assert!(matches!(saved, DeckSave::Saved(_)), "{saved:?}");
    let versions = store.deck_versions(id).expect("the versions are listed");
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].format, format());
    assert_eq!(versions[1].format, unlimited);
    clean(&path);
}

/// クラスがデッキと違えば、エラーにして何も書かない。
#[test]
fn a_class_change_is_an_error_and_changes_nothing() {
    let path = temp_store("save-class");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let versions = store.deck_versions(id).expect("the versions are listed");

    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .save_deck(id, &deck_list(Class::Dragon, &rows), format())
            .expect_err("the class is not the deck's");
        assert!(error.contains("class"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    assert_eq!(
        store.deck_versions(id).expect("the versions are listed"),
        versions,
        "the versions do not change"
    );
    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(stored.file.class(), Class::Sword);
    assert_eq!(stored.version_number, 1);
    clean(&path);
}

/// 古い版に戻すと、その中身の新しい版ができ、古い版は変わらない。最新の版に戻すと何も増えない。
#[test]
fn restoring_an_old_version_saves_it_as_the_next_version() {
    let path = temp_store("restore");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let mut second = rows.clone();
    second[0].count -= 1;
    let mut third = rows.clone();
    third[1].count -= 1;
    save(&mut store, id, Class::Sword, format(), &second);
    save(&mut store, id, Class::Sword, format(), &third);
    let before = store.deck_versions(id).expect("the versions are listed");
    assert_eq!(before.len(), 3);

    let restored = restore(&mut store, before[0].id);
    assert!(matches!(restored, DeckSave::Saved(_)), "{restored:?}");
    let after = store.deck_versions(id).expect("the versions are listed");
    assert_eq!(after.len(), 4);
    assert_eq!(restored.version(), after[3].id);
    assert_eq!(after[3].number, 4);
    assert_eq!(after[3].cards, before[0].cards);
    assert_eq!(
        after[3].format, before[0].format,
        "the environment of the version is restored"
    );
    assert_eq!(&after[..3], &before[..], "the old versions do not change");

    let restored = restore(&mut store, after[3].id);
    assert!(matches!(restored, DeckSave::Unchanged(_)), "{restored:?}");
    assert_eq!(
        store.deck_versions(id).expect("the versions are listed"),
        after,
        "the latest version is not saved again"
    );
    clean(&path);
}

/// 複製は最新の版の中身・タグ・メモを写し、版は1つだけ。複製を保存しても元は変わらない。
#[test]
fn duplicating_a_deck_copies_the_latest_contents_tags_and_memo() {
    let path = temp_store("duplicate");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_tags(
                id,
                &[
                    "テンポ".to_string(),
                    "アグロ".to_string(),
                    "アグロ".to_string(),
                ],
            )
            .expect("the tags change");
        write
            .set_deck_memo(id, "1行目\n2行目")
            .expect("the memo changes");
        write.commit().expect("the write commits");
    }
    let mut changed = rows.clone();
    changed[0].count -= 1;
    save(&mut store, id, Class::Sword, format(), &changed);
    let latest = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(latest.version_number, 2);

    let copy = {
        let mut write = store.write().expect("the write starts");
        let copy = write
            .duplicate_deck(id, "  写し  ")
            .expect("the deck duplicates");
        write.commit().expect("the write commits");
        copy
    };
    let copied = store.deck(copy).expect("the copy reads").expect("stored");
    assert_eq!(copied.name(), "写し", "the name is trimmed");
    assert_eq!(copied.file.class(), Class::Sword);
    assert_eq!(stored_rows(&copied), stored_rows(&latest));
    assert_eq!(copied.file.format(), latest.file.format());
    assert_eq!(copied.tags, latest.tags);
    assert_eq!(copied.memo, latest.memo);
    assert_eq!(copied.version_number, 1);
    assert_eq!(
        store
            .deck_versions(copy)
            .expect("the versions are listed")
            .len(),
        1
    );

    // 複製した側を保存しても、元のデッキは変わらない。
    let mut copy_rows = stored_rows(&copied);
    copy_rows[0].count -= 1;
    save(
        &mut store,
        copy,
        Class::Sword,
        copied.file.format().expect("the copy has a format"),
        &copy_rows,
    );
    assert_eq!(
        store
            .deck_versions(id)
            .expect("the versions are listed")
            .len(),
        2,
        "the original keeps its versions"
    );
    assert_eq!(
        store
            .deck_versions(copy)
            .expect("the versions are listed")
            .len(),
        2
    );
    let original = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(original.version_id, latest.version_id);
    assert_eq!(stored_rows(&original), stored_rows(&latest));
    clean(&path);
}

/// 名前・メモ・タグを変えても版は増えない。
#[test]
fn the_name_memo_and_tags_change_without_a_version() {
    let path = temp_store("deck-words");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    {
        let mut write = store.write().expect("the write starts");
        write
            .rename_deck(id, "  新しい名前  ")
            .expect("the name changes");
        write.commit().expect("the write commits");
    }
    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(stored.name(), "新しい名前", "the name is trimmed");
    assert_eq!(stored.version_number, 1);
    assert_eq!(
        store
            .deck_versions(id)
            .expect("the versions are listed")
            .len(),
        1,
        "the name change makes no version"
    );

    // 同じ名前を書き直しても、デッキの `updated_at` は変わらない。
    let time = updated_at(&path, id);
    {
        let mut write = store.write().expect("the write starts");
        write
            .rename_deck(id, "新しい名前")
            .expect("the same name is accepted");
        write.commit().expect("the write commits");
    }
    assert_eq!(updated_at(&path, id), time);

    // メモは改行もそのまま持つ。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_memo(id, "1行目\n2行目")
            .expect("the memo changes");
        write.commit().expect("the write commits");
    }
    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(stored.memo, "1行目\n2行目");
    assert_eq!(
        store
            .deck_versions(id)
            .expect("the versions are listed")
            .len(),
        1,
        "the memo change makes no version"
    );

    // タグは前後の空白を落とし、重なりを1つにまとめて昇順に並べる。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_tags(
                id,
                &[
                    " テンポ ".to_string(),
                    "アグロ".to_string(),
                    "アグロ".to_string(),
                ],
            )
            .expect("the tags change");
        write.commit().expect("the write commits");
    }
    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(
        stored.tags,
        ["アグロ".to_string(), "テンポ".to_string()],
        "the tags are trimmed, deduplicated and sorted"
    );
    assert_eq!(
        store
            .deck_versions(id)
            .expect("the versions are listed")
            .len(),
        1,
        "the tag change makes no version"
    );

    // 同じタグを書き直しても、デッキの `updated_at` は変わらない。
    let time = updated_at(&path, id);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_tags(id, &["アグロ".to_string(), "テンポ".to_string()])
            .expect("the same tags are accepted");
        write.commit().expect("the write commits");
    }
    assert_eq!(updated_at(&path, id), time);
    clean(&path);
}

/// 空・空白だけ・改行を含む名前とタグは断り、何も変えない。
#[test]
fn an_empty_whitespace_or_multiline_name_and_tag_are_refused() {
    let path = temp_store("deck-words-refused");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));

    for name in ["", " \t ", "改行\nあり"] {
        let mut write = store.write().expect("the write starts");
        let error = write
            .rename_deck(id, name)
            .expect_err("the name is refused");
        assert!(error.contains("deck name"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    for tag in ["", "  ", "改行\nあり"] {
        let mut write = store.write().expect("the write starts");
        let error = write
            .set_deck_tags(id, &[tag.to_string()])
            .expect_err("the tag is refused");
        assert!(error.contains("tag"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }

    let stored = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(stored.name(), sword.name, "the name is unchanged");
    assert!(stored.tags.is_empty(), "{:?}", stored.tags);
    assert_eq!(stored.version_number, 1);
    clean(&path);
}

/// ごみ箱のデッキは、どの書き込みも断る。戻すと通る。
#[test]
fn a_trashed_deck_refuses_every_write_until_it_is_restored() {
    let path = temp_store("trash-writes");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    let id = insert(&mut store, &new_deck(sword.name, Class::Sword, &rows));
    let version = store
        .deck(id)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    store.trash_deck(id).expect("the deck is trashed");

    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .save_deck(id, &deck_list(Class::Sword, &rows), format())
            .expect_err("the trashed deck refuses a save");
        assert!(error.contains("trash"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .restore_deck_version(version)
            .expect_err("the trashed deck refuses a restore");
        assert!(error.contains("trash"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .duplicate_deck(id, "写し")
            .expect_err("the trashed deck refuses a duplicate");
        assert!(error.contains("trash"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .rename_deck(id, "新しい名前")
            .expect_err("the trashed deck refuses a name");
        assert!(error.contains("trash"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .set_deck_memo(id, "メモ")
            .expect_err("the trashed deck refuses a memo");
        assert!(error.contains("trash"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .set_deck_tags(id, &["アグロ".to_string()])
            .expect_err("the trashed deck refuses tags");
        assert!(error.contains("trash"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    assert_eq!(
        store
            .deck_versions(id)
            .expect("the versions are listed")
            .len(),
        1,
        "the refused writes make no version"
    );

    store.restore_deck(id).expect("the deck is restored");
    {
        let mut write = store.write().expect("the write starts");
        write
            .rename_deck(id, "戻した後")
            .expect("the restored deck takes a name");
        write.commit().expect("the write commits");
    }
    let saved = save(&mut store, id, Class::Sword, format(), &rows);
    assert!(matches!(saved, DeckSave::Unchanged(_)), "{saved:?}");
    clean(&path);
}

/// 無いデッキと無い版は断る。
#[test]
fn a_missing_deck_or_version_is_refused() {
    let path = temp_store("missing");
    let mut store = UserStore::open(&path).expect("the store opens");
    let [sword, _] = cardsim_testcards::decks();
    let rows = rows(&sword);
    assert!(
        store
            .deck_versions(DeckId::new(999))
            .expect_err("the deck does not exist")
            .contains("no deck 999")
    );
    assert_eq!(
        store
            .deck_version(DeckVersionId::new(999))
            .expect("the version reads"),
        None
    );

    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .save_deck(DeckId::new(999), &deck_list(Class::Sword, &rows), format())
            .is_err()
    );
    assert!(write.restore_deck_version(DeckVersionId::new(999)).is_err());
    assert!(write.duplicate_deck(DeckId::new(999), "写し").is_err());
    assert!(write.rename_deck(DeckId::new(999), "新しい名前").is_err());
    assert!(write.set_deck_memo(DeckId::new(999), "メモ").is_err());
    assert!(write.set_deck_tags(DeckId::new(999), &[]).is_err());
    assert!(write.commit().is_err(), "a broken write did not commit");
    assert!(store.list_decks().expect("the decks are listed").is_empty());
    clean(&path);
}
