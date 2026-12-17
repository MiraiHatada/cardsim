//! DBを開くときの版とWAL。

use std::path::{Path, PathBuf};

use cardsim_core::Class;
use cardsim_kamo::{SeatClass, parse_guess, parse_record, record_hash};
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};
use cardsim_store::{
    DeckId, DeckVersionId, MatchKind, Player, PlayerId, STORE_VERSION, SeatArchetype, UserStore,
};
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

/// 表 `table` の列の名前。
fn columns_of(connection: &Connection, table: &str) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("PRAGMA table_info({table})"))
        .expect("the schema is readable");
    statement
        .query_map([], |row| row.get::<_, String>(1))
        .expect("the columns read")
        .map(|column| column.expect("a column"))
        .collect()
}

/// 版1の表（デッキだけ）。
const VERSION_ONE_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE TABLE deck_cards (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (deck_id, card_id)
);
";

/// 版2の表（デッキと記録。禁止・制限の一覧の連番の列は無い）。
const VERSION_TWO_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE TABLE deck_cards (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (deck_id, card_id)
);
CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER
);
CREATE TABLE guesses (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
";

/// 版2の記録の原文。見出しは形式の語を持たない `version` の行。
const OLD_RECORD: &str = r#"kamo 1 record full
version environment:9 revision:1
seat first player:"Alice" agent:human
seat second player:"Bob" agent:human
viewpoint none
hand first:visible second:visible

deck first source:declared
class sword
card 101 count:1
end-deck

deck second source:declared
class dragon
card 201 count:1
end-deck

opening
mulligan first return:-
mulligan second return:-
turn 1 first
end
result unfinished
"#;

/// 版2の仮定のシートの原文。
const OLD_GUESS: &str = r"kamo 1 guess
version environment:9 revision:1
record 0123456789abcdef

deck second source:assumed
card 201 count:1
end-deck
";

/// このビルドが書く版。段を足したらこの数も上げる。
#[test]
fn this_build_writes_the_current_store_version() {
    assert_eq!(STORE_VERSION, 14);
}

/// 新しいDBは、表を作って今の版にする。
#[test]
fn a_new_store_gets_the_current_version_and_the_tables() {
    let path = temp_store("new");
    let store = UserStore::open(&path).expect("the store opens");
    drop(store);
    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    for table in [
        "archetype_attributes",
        "archetype_variants",
        "archetypes",
        "deck_tags",
        "deck_version_cards",
        "deck_versions",
        "decks",
        "guesses",
        "players",
        "record_tags",
        "records",
    ] {
        let found: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("the schema is readable");
        assert_eq!(found, 1, "{table} is created");
    }
    clean(&path);
}

/// 版1のファイルは、記録の表を足して今の版になり、デッキはそのまま読める。
#[test]
fn a_version_one_store_gains_the_record_tables_and_keeps_its_decks() {
    let path = temp_store("version-one");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
    let connection = Connection::open(&path).expect("the database opens");
    connection
        .execute_batch(VERSION_ONE_SCHEMA)
        .expect("the version one tables are created");
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, environment, revision, added_at, updated_at)
             VALUES (1, 'old deck', 'sword', 'rotation', 10, 0, 1, 1)",
            [],
        )
        .expect("a deck is written");
    connection
        .execute(
            "INSERT INTO deck_cards (deck_id, card_id, count) VALUES (1, 101, 1)",
            [],
        )
        .expect("a card is written");
    connection
        .pragma_update(None, "user_version", 1)
        .expect("the version is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let decks = store.list_decks().expect("the decks are listed");
    assert_eq!(decks.len(), 1);
    assert_eq!(decks[0].name(), "old deck");
    assert_eq!(decks[0].file.class(), Class::Sword);
    assert_eq!(
        decks[0].file.format(),
        Some(Format::rotation(Environment::new(10, 0))),
        "the deck keeps its format"
    );
    let cards: Vec<(u32, u32)> = decks[0]
        .file
        .deck
        .cards
        .iter()
        .map(|card| (card.value.id.raw(), card.value.count))
        .collect();
    assert_eq!(cards, [(101, 1)], "the card rows are kept");
    // デッキの中身は版1に移る。
    let versions = store
        .deck_versions(DeckId::new(1))
        .expect("the versions are listed");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].number, 1);
    assert_eq!(
        versions[0].format,
        Format::rotation(Environment::new(10, 0))
    );
    assert_eq!(versions[0].saved_at, 1, "the deck keeps its added time");
    assert_eq!(versions[0].cards[0].id.raw(), 101);
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    for table in ["records", "guesses"] {
        let found: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("the schema is readable");
        assert_eq!(found, 1, "{table} is created");
    }
    clean(&path);
}

/// 版2の表を作ったDB。`user_version` は2。
fn create_version_two(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
    let connection = Connection::open(path).expect("the database opens");
    connection
        .execute_batch(VERSION_TWO_SCHEMA)
        .expect("the version two tables are created");
    connection
        .pragma_update(None, "user_version", 2)
        .expect("the version is written");
    connection
}

/// 版2のファイルは、一覧の連番の列を足す段で上がり、記録の見出しを `format` の行に直して検索の欄を作り直す。
#[test]
fn a_version_two_store_upgrades_its_records() {
    let path = temp_store("version-two");
    let connection = create_version_two(&path);
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, environment, revision, added_at, updated_at)
             VALUES (1, 'old deck', 'sword', 'rotation', 10, 0, 1, 1)",
            [],
        )
        .expect("a deck is written");
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns)
             VALUES (1, ?1, 1, 1, '0123456789abcdef', 'full', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'none', 'unfinished', 3, 1)",
            [OLD_RECORD],
        )
        .expect("a record is written");
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns, from_hash, from_step)
             VALUES (2, ?1, 1, 1, 'fedcba9876543210', 'full', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'none', 'unfinished', 4, 1,
                     '0123456789abcdef', 1)",
            [OLD_RECORD.replace(
                "\nopening\n",
                "\nfrom record:0123456789abcdef step:1\n\nopening\n",
            )],
        )
        .expect("a branching record is written");
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [OLD_GUESS],
        )
        .expect("a guess is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    assert_eq!(
        store
            .deck(cardsim_store::DeckId::new(1))
            .expect("the deck")
            .expect("stored")
            .file
            .format(),
        Some(Format::rotation(Environment::new(10, 0)))
    );
    let versions = store
        .deck_versions(cardsim_store::DeckId::new(1))
        .expect("the versions are listed");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].saved_at, 1);
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert_eq!(
        record.text.lines().nth(1),
        Some("format rotation environment:9.1"),
        "{}",
        record.text
    );
    let parsed = parse_record(&record.text).expect("the record reads in the new grammar");
    let parsed_hash = record_hash(&parsed);
    assert_eq!(record.entry.hash, parsed_hash);
    // 区画のクラスは席へ移り、区画には残らない。
    assert_eq!(parsed.seats[0].value.class, SeatClass::Class(Class::Sword));
    assert_eq!(parsed.seats[1].value.class, SeatClass::Class(Class::Dragon));
    assert!(!record.text.contains("\nclass "), "{}", record.text);
    assert_eq!(record.entry.seats[0].class, SeatClass::Class(Class::Sword));
    assert_eq!(record.entry.seats[1].class, SeatClass::Class(Class::Dragon));
    assert_eq!(record.entry.format, FormatKind::Rotation);
    assert_eq!(record.entry.card_set, 9);
    assert_eq!(record.entry.revision, 1);
    // 分岐元の `from` は、直した後のハッシュを指す。
    let branch = store
        .record(cardsim_store::RecordId::new(2))
        .expect("the branch reads")
        .expect("stored");
    let branch_record = parse_record(&branch.text).expect("the branch reads");
    assert_eq!(
        branch_record.from.as_ref().map(|from| from.value.record),
        Some(parsed_hash)
    );
    assert_eq!(branch.entry.from.map(|from| from.record), Some(parsed_hash));
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1);
    let guess = parse_guess(&guesses[0].text).expect("the guess reads in the new grammar");
    assert_eq!(guess.record.value, record.entry.hash);
    assert_eq!(guess.format.value, Format::rotation(Environment::new(9, 1)));
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    clean(&path);
}

/// 見出しや `record` の行の前に注釈だけの行があっても、移行は行の名前で探して直す。
#[test]
fn a_version_two_store_upgrades_rows_with_annotations() {
    let path = temp_store("version-two-annotated");
    let connection = create_version_two(&path);
    let record_text = OLD_RECORD.replace(
        "kamo 1 record full\nversion environment:9 revision:1",
        "; 記録の頭の注釈\nkamo 1 record full\n; 版の行の注釈\nversion environment:9 revision:1",
    );
    assert_ne!(record_text, OLD_RECORD, "the annotation is in the fixture");
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns)
             VALUES (1, ?1, 1, 1, '0123456789abcdef', 'full', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'none', 'unfinished', 3, 1)",
            [record_text],
        )
        .expect("a record with annotations is written");
    let guess_text = OLD_GUESS.replace(
        "version environment:9 revision:1\nrecord 0123456789abcdef",
        "; 形式の行の注釈\nversion environment:9 revision:1\n; 記録の行の注釈\nrecord 0123456789abcdef",
    );
    assert_ne!(guess_text, OLD_GUESS, "the annotation is in the fixture");
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [guess_text],
        )
        .expect("a guess with annotations is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert!(
        record.text.contains("; 記録の頭の注釈\nkamo 1 record full"),
        "{}",
        record.text
    );
    assert!(
        record
            .text
            .contains("; 版の行の注釈\nformat rotation environment:9.1"),
        "{}",
        record.text
    );
    let parsed = parse_record(&record.text).expect("the record reads in the new grammar");
    assert_eq!(record.entry.hash, record_hash(&parsed));
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1);
    assert!(
        guesses[0].text.contains("; 記録の行の注釈\nrecord "),
        "{}",
        guesses[0].text
    );
    let guess = parse_guess(&guesses[0].text).expect("the guess reads in the new grammar");
    assert_eq!(guess.record.value, record.entry.hash);
    assert_eq!(guess.format.value, Format::rotation(Environment::new(9, 1)));
    drop(store);
    clean(&path);
}

/// 版3の記録の原文。席に `class` が無く、区画に `class` を持つ。
const VERSION_THREE_RECORD: &str = r#"kamo 1 record full
format rotation environment:9 revision:1
seat first player:"Alice" agent:human
seat second player:"Bob" agent:human
viewpoint none
hand first:visible second:visible

deck first source:declared
class sword
card 101 count:1
end-deck

deck second source:declared
class dragon
card 201 count:1
end-deck

opening
mulligan first return:-
mulligan second return:-
turn 1 first
end
result unfinished
"#;

/// 版3の観測の記録の原文。席にも区画にも `class` が無い。
const VERSION_THREE_OBSERVED: &str = r#"kamo 1 record observed
format rotation environment:9 revision:1
seat first player:"Alice" agent:human
seat second player:"Bob" agent:human
viewpoint first
hand first:hidden second:hidden
deck first source:unknown
end-deck
deck second source:unknown
end-deck
opening
  dealt first count:4
  dealt second count:4
result unknown
"#;

/// 版3の仮定のシートの原文。区画に `class` を持つ。
const VERSION_THREE_GUESS: &str = r"kamo 1 guess
format rotation environment:9 revision:1
record 0123456789abcdef

deck second source:assumed
class sword
card 201 count:1
end-deck
";

/// 版3の表を作ったDB。`user_version` は3。
fn create_version_three(path: &Path) -> Connection {
    let connection = create_version_two(path);
    connection
        .execute_batch(
            "ALTER TABLE decks ADD COLUMN limits INTEGER;
             ALTER TABLE records ADD COLUMN limits INTEGER;",
        )
        .expect("the version three columns are added");
    connection
        .pragma_update(None, "user_version", 3)
        .expect("the version is written");
    connection
}

/// 版3の記録を1行入れる。検索の欄は移行が作り直すので、仮の値でよい。
fn insert_version_three_record(
    connection: &Connection,
    id: i64,
    text: &str,
    hash: &str,
    from: Option<(&str, i64)>,
) {
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns, from_hash, from_step)
             VALUES (?1, ?2, 1, 1, ?3, 'full', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'none', 'unfinished', 3, 1, ?4, ?5)",
            rusqlite::params![
                id,
                text,
                hash,
                from.map(|from| from.0),
                from.map(|from| from.1)
            ],
        )
        .expect("a record is written");
}

fn insert_version_three_observed(connection: &Connection, id: i64, text: &str, hash: &str) {
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns)
             VALUES (?1, ?2, 1, 1, ?3, 'observed', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'first', 'unknown', 0, 0)",
            rusqlite::params![id, text, hash],
        )
        .expect("an observed record is written");
}

fn insert_version_three_deck(connection: &Connection, id: i64, class: Option<&str>) {
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, environment, revision, added_at, updated_at)
             VALUES (?1, 'a deck', ?2, 'rotation', 9, 1, 1, 1)",
            rusqlite::params![id, class],
        )
        .expect("a deck is written");
}

/// 版3の区画の `class` は席へ移り、`from` と仮定のシートのハッシュも合う。
#[test]
fn a_version_three_store_moves_the_section_class_to_the_seat() {
    let path = temp_store("version-three");
    let connection = create_version_three(&path);
    insert_version_three_deck(&connection, 1, Some("sword"));
    insert_version_three_record(
        &connection,
        1,
        VERSION_THREE_RECORD,
        "0123456789abcdef",
        None,
    );
    let branch = VERSION_THREE_RECORD.replace(
        "\nopening\n",
        "\nfrom record:0123456789abcdef step:1\n\nopening\n",
    );
    insert_version_three_record(
        &connection,
        2,
        &branch,
        "fedcba9876543210",
        Some(("0123456789abcdef", 1)),
    );
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [VERSION_THREE_GUESS],
        )
        .expect("a guess is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    let parsed = parse_record(&record.text).expect("the record reads");
    assert_eq!(parsed.seats[0].value.class, SeatClass::Class(Class::Sword));
    assert_eq!(parsed.seats[1].value.class, SeatClass::Class(Class::Dragon));
    assert!(!record.text.contains("\nclass "), "{}", record.text);
    assert_eq!(record.entry.hash, record_hash(&parsed));
    assert_eq!(record.entry.seats[0].class, SeatClass::Class(Class::Sword));
    assert_eq!(record.entry.seats[1].class, SeatClass::Class(Class::Dragon));
    // デッキのクラスは変わらない。
    assert_eq!(
        store
            .deck(cardsim_store::DeckId::new(1))
            .expect("the deck")
            .expect("stored")
            .file
            .class(),
        Class::Sword
    );
    // 分岐元の `from` は、移した後のハッシュを指す。
    let branch = store
        .record(cardsim_store::RecordId::new(2))
        .expect("the branch reads")
        .expect("stored");
    let branch_record = parse_record(&branch.text).expect("the branch reads");
    assert_eq!(
        branch_record.from.as_ref().map(|from| from.value.record),
        Some(record.entry.hash)
    );
    assert_eq!(
        branch.entry.from.map(|from| from.record),
        Some(record.entry.hash)
    );
    // 仮定のシートも、移した後のハッシュを指す。
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1);
    let guess = parse_guess(&guesses[0].text).expect("the guess reads");
    assert_eq!(guess.record.value, record.entry.hash);
    assert!(!guesses[0].text.contains("\nclass "), "{}", guesses[0].text);
    drop(store);
    clean(&path);
}

/// 区画に `class` の無い観測の記録は、席のクラスを `?` にする。
#[test]
fn a_version_three_observed_record_without_a_class_gets_a_hidden_seat_class() {
    let path = temp_store("version-three-observed");
    let connection = create_version_three(&path);
    insert_version_three_observed(&connection, 1, VERSION_THREE_OBSERVED, "0123456789abcdef");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    let parsed = parse_record(&record.text).expect("the record reads");
    assert_eq!(parsed.seats[0].value.class, SeatClass::Hidden);
    assert_eq!(parsed.seats[1].value.class, SeatClass::Hidden);
    assert_eq!(record.entry.seats[0].class, SeatClass::Hidden);
    assert_eq!(record.entry.seats[1].class, SeatClass::Hidden);
    drop(store);
    clean(&path);
}

/// 区画に `class` の無い再現できる記録は、記録のIDを出してエラーにし、DBを変えない。
#[test]
fn a_version_three_record_without_a_class_is_an_error_and_changes_nothing() {
    let path = temp_store("version-three-record-error");
    let connection = create_version_three(&path);
    let text = VERSION_THREE_RECORD.replace("class sword\n", "");
    insert_version_three_record(&connection, 1, &text, "0123456789abcdef", None);
    drop(connection);

    let error = UserStore::open(&path)
        .err()
        .expect("the record has no class");
    assert!(error.contains("record 1"), "{error}");
    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, 3, "the failed step rolled back");
    let stored: String = connection
        .query_row("SELECT text FROM records WHERE id = 1", [], |row| {
            row.get(0)
        })
        .expect("the record is readable");
    assert_eq!(stored, text);
    clean(&path);
}

/// クラスの無いデッキは、デッキのIDを出してエラーにし、DBを変えない。
#[test]
fn a_version_three_deck_without_a_class_is_an_error_and_changes_nothing() {
    let path = temp_store("version-three-deck-error");
    let connection = create_version_three(&path);
    insert_version_three_deck(&connection, 7, None);
    drop(connection);

    let error = UserStore::open(&path).err().expect("the deck has no class");
    assert!(error.contains("deck 7"), "{error}");
    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, 3, "the failed step rolled back");
    let class: Option<String> = connection
        .query_row("SELECT class FROM decks WHERE id = 7", [], |row| row.get(0))
        .expect("the deck is readable");
    assert_eq!(class, None);
    clean(&path);
}

/// デッキのクラスがニュートラル（リーダーになれない）でも、段は断る。
#[test]
fn a_version_three_deck_with_the_neutral_class_is_an_error() {
    let path = temp_store("version-three-neutral");
    let connection = create_version_three(&path);
    insert_version_three_deck(&connection, 3, Some("neutral"));
    drop(connection);

    let error = UserStore::open(&path)
        .err()
        .expect("the deck's class is neutral");
    assert!(error.contains("deck 3"), "{error}");
    clean(&path);
}

/// デッキのクラスが知らない語でも、段は断る（読むときに初めて落ちるのでなく、段で止める）。
#[test]
fn a_version_three_deck_with_an_unknown_class_word_is_an_error() {
    let path = temp_store("version-three-unknown-class");
    let connection = create_version_three(&path);
    insert_version_three_deck(&connection, 4, Some("elf"));
    drop(connection);

    let error = UserStore::open(&path)
        .err()
        .expect("the deck's class is not a class word");
    assert!(error.contains("deck 4"), "{error}");
    assert!(error.contains("`elf`"), "{error}");
    clean(&path);
}

/// 版4の表（デッキのクラスが必須で、弾・リビジョン・一覧の連番の列が `created_*` になる前）。
const VERSION_FOUR_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT NOT NULL,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    limits INTEGER
);
CREATE TABLE deck_cards (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (deck_id, card_id)
);
CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    limits INTEGER,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER
);
CREATE TABLE guesses (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
";

/// 版4の表を作ったDB。`user_version` は4。
fn create_version_four(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
    let connection = Connection::open(path).expect("the database opens");
    connection
        .execute_batch(VERSION_FOUR_SCHEMA)
        .expect("the version four tables are created");
    connection
        .pragma_update(None, "user_version", 4)
        .expect("the version is written");
    connection
}

/// 版4のファイルは、デッキの列の名前を変える段で版5になり、値はそのまま読める。
#[test]
fn a_version_four_store_renames_the_deck_columns_and_keeps_the_values() {
    let path = temp_store("version-four");
    let connection = create_version_four(&path);
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, environment, revision, added_at, updated_at, limits)
             VALUES (1, 'old deck', 'sword', 'unlimited', 9, 1, 1, 1, 2)",
            [],
        )
        .expect("a deck is written");
    connection
        .execute(
            "INSERT INTO deck_cards (deck_id, card_id, count) VALUES (1, 101, 3)",
            [],
        )
        .expect("a card is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let deck = store
        .deck(DeckId::new(1))
        .expect("the deck reads")
        .expect("stored");
    assert_eq!(
        deck.file.format(),
        Some(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(2)
            },
            Environment::new(9, 1)
        )),
        "the values of the renamed columns are kept"
    );
    assert_eq!(deck.file.class(), Class::Sword);
    assert_eq!(deck.name(), "old deck");
    let cards: Vec<(u32, u32)> = deck
        .file
        .deck
        .cards
        .iter()
        .map(|card| (card.value.id.raw(), card.value.count))
        .collect();
    assert_eq!(cards, [(101, 3)]);
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    // デッキの行は名前・クラス・メモ・時刻・ごみ箱の印を持ち、形式と組んだときの環境は版の列に移る。
    let deck_columns = columns_of(&connection, "decks");
    for kept in [
        "name",
        "class",
        "memo",
        "added_at",
        "updated_at",
        "deleted_at",
    ] {
        assert!(
            deck_columns.iter().any(|column| column == kept),
            "decks has {kept}: {deck_columns:?}"
        );
    }
    for moved in [
        "format",
        "created_card_set",
        "created_revision",
        "created_limits",
    ] {
        assert!(
            !deck_columns.iter().any(|column| column == moved),
            "{moved} is not on decks: {deck_columns:?}"
        );
    }
    let version_columns = columns_of(&connection, "deck_versions");
    for kept in [
        "created_card_set",
        "created_revision",
        "created_limits",
        "format",
        "saved_at",
    ] {
        assert!(
            version_columns.iter().any(|column| column == kept),
            "deck_versions has {kept}: {version_columns:?}"
        );
    }
    for old in ["created_environment", "environment", "revision", "limits"] {
        assert!(
            !version_columns.iter().any(|column| column == old),
            "{old} is not renamed into deck_versions: {version_columns:?}"
        );
    }
    clean(&path);
}

/// 版5の表（デッキの列が `created_*` で、記録の列は `environment` のまま）。
const VERSION_FIVE_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT NOT NULL,
    format TEXT NOT NULL,
    created_environment INTEGER NOT NULL,
    created_revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    created_limits INTEGER
);
CREATE TABLE deck_cards (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (deck_id, card_id)
);
CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    limits INTEGER,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER
);
CREATE TABLE guesses (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
";

/// 版5の記録の原文。`format` の行は旧い形（`environment` と `revision` を分ける）。
const VERSION_FIVE_RECORD: &str = r#"kamo 1 record full
format rotation environment:9 revision:1
seat first player:"Alice" agent:human class:sword
seat second player:"Bob" agent:human class:dragon
viewpoint none
hand first:visible second:visible

deck first source:declared
card 101 count:1
end-deck

deck second source:declared
card 201 count:1
end-deck

opening
mulligan first return:-
mulligan second return:-
turn 1 first
end
result unfinished
"#;

/// 版5の仮定のシートの原文。
const VERSION_FIVE_GUESS: &str = r"kamo 1 guess
format rotation environment:9 revision:1
record 0123456789abcdef

deck second source:assumed
card 201 count:1
end-deck
";

/// 版5の表を作ったDB。`user_version` は5。
fn create_version_five(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
    let connection = Connection::open(path).expect("the database opens");
    connection
        .execute_batch(VERSION_FIVE_SCHEMA)
        .expect("the version five tables are created");
    connection
        .pragma_update(None, "user_version", 5)
        .expect("the version is written");
    connection
}

/// 版5の記録を1行入れる。検索の欄は移行が作り直すので、仮の値でよい。
fn insert_version_five_record(
    connection: &Connection,
    id: i64,
    text: &str,
    hash: &str,
    from: Option<(&str, i64)>,
) {
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns, from_hash, from_step)
             VALUES (?1, ?2, 1, 1, ?3, 'full', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'none', 'unfinished', 3, 1, ?4, ?5)",
            rusqlite::params![
                id,
                text,
                hash,
                from.map(|from| from.0),
                from.map(|from| from.1)
            ],
        )
        .expect("a record is written");
}

/// 版5のファイルは、列を `card_set` に変える段で版6になり、`format` の行とハッシュを直す。
#[test]
fn a_version_five_store_renames_the_columns_and_rewrites_the_format_rows() {
    let path = temp_store("version-five");
    let connection = create_version_five(&path);
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, created_environment, created_revision, added_at, updated_at)
             VALUES (1, 'old deck', 'sword', 'rotation', 9, 1, 1, 1)",
            [],
        )
        .expect("a deck is written");
    insert_version_five_record(
        &connection,
        1,
        VERSION_FIVE_RECORD,
        "0123456789abcdef",
        None,
    );
    let branch = VERSION_FIVE_RECORD.replace(
        "\nopening\n",
        "\nfrom record:0123456789abcdef step:1\n\nopening\n",
    );
    insert_version_five_record(
        &connection,
        2,
        &branch,
        "fedcba9876543210",
        Some(("0123456789abcdef", 1)),
    );
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [VERSION_FIVE_GUESS],
        )
        .expect("a guess is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert!(
        record.text.contains("\nformat rotation environment:9.1\n"),
        "{}",
        record.text
    );
    assert!(!record.text.contains("revision:1"), "{}", record.text);
    let parsed = parse_record(&record.text).expect("the record reads in the new grammar");
    assert_eq!(record.entry.hash, record_hash(&parsed));
    assert_eq!(record.entry.card_set, 9);
    assert_eq!(record.entry.revision, 1);
    assert_eq!(
        parsed.seats[0].value.class,
        SeatClass::Class(Class::Sword),
        "the seat class is kept"
    );
    let branch = store
        .record(cardsim_store::RecordId::new(2))
        .expect("the branch reads")
        .expect("stored");
    let branch_record = parse_record(&branch.text).expect("the branch reads");
    assert_eq!(
        branch_record.from.as_ref().map(|from| from.value.record),
        Some(record.entry.hash)
    );
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1);
    let guess = parse_guess(&guesses[0].text).expect("the guess reads in the new grammar");
    assert_eq!(guess.record.value, record.entry.hash);
    assert_eq!(guess.format.value, Format::rotation(Environment::new(9, 1)));
    assert!(
        guesses[0]
            .text
            .contains("\nformat rotation environment:9.1\n"),
        "{}",
        guesses[0].text
    );
    let deck = store
        .deck(DeckId::new(1))
        .expect("the deck reads")
        .expect("stored");
    assert_eq!(
        deck.file.format(),
        Some(Format::rotation(Environment::new(9, 1)))
    );
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    for (table, expected) in [
        ("deck_versions", "created_card_set"),
        ("records", "card_set"),
    ] {
        let columns = columns_of(&connection, table);
        assert!(
            columns.iter().any(|column| column == expected),
            "{table} has {expected}: {columns:?}"
        );
        assert!(
            !columns
                .iter()
                .any(|column| { column == "environment" || column == "created_environment" }),
            "{table} keeps no old column: {columns:?}"
        );
    }
    clean(&path);
}

/// 版5の記録の旧い `format` の行を差し替える。
fn version_five_record_with(row: &str) -> String {
    VERSION_FIVE_RECORD.replace("format rotation environment:9 revision:1", row)
}

/// 注釈の付いた `format` の行も、語と注釈の単位で直し、注釈の中の字は変えない。
#[test]
fn a_version_five_store_keeps_the_annotations_of_the_format_row() {
    let path = temp_store("version-five-annotations");
    let connection = create_version_five(&path);
    for (id, row) in [
        (1, "format rotation environment:9 [第9弾] revision:1"),
        (2, "format rotation environment:9 revision:1 [第1弾]"),
        (3, "format rotation environment:9 [第9弾] revision:1 [一]"),
        (
            4,
            "format rotation environment:9 revision:1 ; environment:9 revision:1",
        ),
    ] {
        insert_version_five_record(
            &connection,
            id,
            &version_five_record_with(row),
            &format!("{id:016x}"),
            None,
        );
    }
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    for (id, want) in [
        (1, "environment:9.1 [第9弾]"),
        (2, "environment:9.1 [第1弾]"),
        (3, "environment:9.1 [第9弾 一]"),
    ] {
        let record = store
            .record(cardsim_store::RecordId::new(id))
            .expect("the record reads")
            .expect("stored");
        assert!(
            record.text.contains(&format!("\nformat rotation {want}\n")),
            "record {id}: {}",
            record.text
        );
        let parsed = parse_record(&record.text).expect("the record reads in the new grammar");
        assert_eq!(
            parsed.format.value,
            Format::rotation(Environment::new(9, 1))
        );
        assert!(!parsed.format.annotations.generated.is_empty());
        assert_eq!(
            parsed.format.annotations.generated[0].text,
            want.split_once('[')
                .expect("an annotation")
                .1
                .trim_end_matches(']')
        );
    }
    let commented = store
        .record(cardsim_store::RecordId::new(4))
        .expect("the record reads")
        .expect("stored");
    assert!(
        commented
            .text
            .contains("\nformat rotation environment:9.1 ; environment:9 revision:1\n"),
        "{}",
        commented.text
    );
    let parsed = parse_record(&commented.text).expect("the commented record reads");
    assert_eq!(
        parsed.format.annotations.trailing.as_deref(),
        Some(" environment:9 revision:1"),
        "the free annotation is kept"
    );
    drop(store);
    clean(&path);
}

/// 版2の `version` の行に付いた注釈も、`format` の行に直すときに残す。
#[test]
fn a_version_two_store_keeps_the_annotation_of_the_version_row() {
    let path = temp_store("version-two-annotation");
    let connection = create_version_two(&path);
    let text = OLD_RECORD.replace(
        "version environment:9 revision:1",
        "version environment:9 [第9弾] revision:1",
    );
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, hash, kind, format, environment, revision,
              first_player, first_agent, second_player, second_agent, viewpoint, result,
              steps, turns)
             VALUES (1, ?1, 1, 1, '0123456789abcdef', 'full', 'rotation', 9, 1,
                     'Alice', 'human', 'Bob', 'human', 'none', 'unfinished', 3, 1)",
            [text],
        )
        .expect("a record is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert!(
        record
            .text
            .contains("\nformat rotation environment:9.1 [第9弾]\n"),
        "{}",
        record.text
    );
    let parsed = parse_record(&record.text).expect("the record reads in the new grammar");
    assert_eq!(parsed.format.annotations.generated[0].text, "第9弾");
    drop(store);
    clean(&path);
}

/// 版6の表（デッキの中身が `decks` の行と `deck_cards` の表にある）。
const VERSION_SIX_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT NOT NULL,
    format TEXT NOT NULL,
    created_card_set INTEGER NOT NULL,
    created_revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    created_limits INTEGER
);
CREATE TABLE deck_cards (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (deck_id, card_id)
);
CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    card_set INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    limits INTEGER,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER
);
CREATE TABLE guesses (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
";

/// 版6の表を作ったDB。`user_version` は6。
fn create_version_six(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
    let connection = Connection::open(path).expect("the database opens");
    connection
        .execute_batch(VERSION_SIX_SCHEMA)
        .expect("the version six tables are created");
    connection
        .pragma_update(None, "user_version", 6)
        .expect("the version is written");
    connection
}

/// 版6のファイルは、今あるデッキの中身を版1に移して版7になる。メモとタグは空から始まる。
/// ごみ箱のデッキも同じ。
#[test]
fn a_version_six_store_moves_the_deck_contents_into_version_one() {
    let path = temp_store("version-six");
    let connection = create_version_six(&path);
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, created_card_set, created_revision, added_at, updated_at,
              deleted_at, created_limits)
             VALUES (1, 'trashed deck', 'sword', 'rotation', 10, 0, 7, 8, 42, NULL)",
            [],
        )
        .expect("a trashed deck is written");
    for (card, count) in [(101, 3), (102, 1)] {
        connection
            .execute(
                "INSERT INTO deck_cards (deck_id, card_id, count) VALUES (1, ?1, ?2)",
                [card, count],
            )
            .expect("a card is written");
    }
    connection
        .execute(
            "INSERT INTO decks
             (id, name, class, format, created_card_set, created_revision, added_at, updated_at,
              created_limits)
             VALUES (2, 'unlimited deck', 'dragon', 'unlimited', 9, 1, 11, 12, 2)",
            [],
        )
        .expect("a deck is written");
    connection
        .execute(
            "INSERT INTO deck_cards (deck_id, card_id, count) VALUES (2, 201, 2)",
            [],
        )
        .expect("a card is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    // ごみ箱のデッキも版1になる。
    let trashed = store.trashed_decks().expect("the trash is listed");
    assert_eq!(trashed.len(), 1);
    let deck = &trashed[0];
    assert_eq!(deck.id, DeckId::new(1));
    assert_eq!(deck.name(), "trashed deck");
    assert_eq!(deck.file.class(), Class::Sword);
    assert_eq!(
        deck.file.format(),
        Some(Format::rotation(Environment::new(10, 0))),
        "the format moved to version 1"
    );
    let cards: Vec<(u32, u32)> = deck
        .file
        .deck
        .cards
        .iter()
        .map(|card| (card.value.id.raw(), card.value.count))
        .collect();
    assert_eq!(cards, [(101, 3), (102, 1)], "the card rows moved");
    assert_eq!(deck.version_number, 1);
    assert!(deck.tags.is_empty(), "{:?}", deck.tags);
    assert_eq!(deck.memo, "");
    let versions = store
        .deck_versions(DeckId::new(1))
        .expect("the versions are listed");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].number, 1);
    assert_eq!(
        versions[0].format,
        Format::rotation(Environment::new(10, 0))
    );
    assert_eq!(
        versions[0].saved_at, 7,
        "the version keeps the deck's added time"
    );
    let version_cards: Vec<(u32, u32)> = versions[0]
        .cards
        .iter()
        .map(|card| (card.id.raw(), card.count))
        .collect();
    assert_eq!(version_cards, [(101, 3), (102, 1)]);
    assert!(
        store
            .list_decks()
            .expect("the live decks are listed")
            .iter()
            .all(|deck| deck.id != DeckId::new(1)),
        "the trashed deck stays in the trash"
    );
    // アンリミテッドのデッキは一覧の連番も版に移る。
    let live = store
        .deck(DeckId::new(2))
        .expect("the deck reads")
        .expect("stored");
    assert_eq!(
        live.file.format(),
        Some(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(2)
            },
            Environment::new(9, 1)
        ))
    );
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    // `deck_cards` の表と、デッキから落とした列は無い。
    let tables: Vec<String> = {
        let mut statement = connection
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
            )
            .expect("the schema is readable");
        statement
            .query_map([], |row| row.get(0))
            .expect("the tables are listed")
            .map(|name| name.expect("a table name"))
            .collect()
    };
    assert!(
        !tables.iter().any(|table| table == "deck_cards"),
        "{tables:?}"
    );
    let deck_columns = columns_of(&connection, "decks");
    for dropped in [
        "format",
        "created_card_set",
        "created_revision",
        "created_limits",
    ] {
        assert!(
            !deck_columns.iter().any(|column| column == dropped),
            "{dropped} is dropped: {deck_columns:?}"
        );
    }
    assert!(
        deck_columns.iter().any(|column| column == "memo"),
        "decks has memo: {deck_columns:?}"
    );
    clean(&path);
}

/// 書き込みは、始めたときからロックを持つ。
/// 読んでからロックを取る形だと、別のスレッドの書き込みと重なったときに待たずに失敗する。
#[test]
fn a_write_holds_the_lock_from_its_start() {
    let path = temp_store("write-lock");
    let mut store = UserStore::open(&path).expect("the store opens");
    let other = Connection::open(&path).expect("the database opens");
    other
        .busy_timeout(std::time::Duration::ZERO)
        .expect("the other connection does not wait");
    let write = store.write().expect("the write starts");
    assert!(
        other.execute_batch("BEGIN IMMEDIATE").is_err(),
        "the lock is taken before the first row"
    );
    write.commit().expect("the write commits");
    other
        .execute_batch("BEGIN IMMEDIATE; ROLLBACK")
        .expect("the lock is released");
    drop(other);
    drop(store);
    clean(&path);
}

/// 版7の表（デッキ・記録・仮定のシート。プレイヤーの表と、原文に無い記録の欄は無い）。
const VERSION_SEVEN_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT NOT NULL,
    memo TEXT NOT NULL DEFAULT '',
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE TABLE deck_versions (
    id INTEGER PRIMARY KEY,
    deck_id INTEGER NOT NULL REFERENCES decks(id),
    number INTEGER NOT NULL,
    format TEXT NOT NULL,
    created_card_set INTEGER NOT NULL,
    created_revision INTEGER NOT NULL,
    created_limits INTEGER,
    saved_at INTEGER NOT NULL,
    UNIQUE (deck_id, number)
);
CREATE TABLE deck_version_cards (
    version_id INTEGER NOT NULL REFERENCES deck_versions(id),
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (version_id, card_id)
);
CREATE TABLE deck_tags (
    deck_id INTEGER NOT NULL REFERENCES decks(id),
    tag TEXT NOT NULL,
    PRIMARY KEY (deck_id, tag)
);
CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    card_set INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    limits INTEGER,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER
);
CREATE TABLE guesses (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
";

/// 版7の記録の原文。今の文法の正規形。
const VERSION_SEVEN_RECORD: &str = r#"kamo 1 record full
format rotation environment:10.0
seat first player:"Alice" agent:human class:sword
seat second player:"Bob" agent:greedy class:dragon
viewpoint none
hand first:visible second:hidden

deck first source:declared
deck-name "test sword"
card 101 count:1
end-deck

deck second source:declared
deck-name "test dragon"
card 201 count:1
end-deck

opening
mulligan first return:-
mulligan second return:-

turn 1 first
play hand:1 id:101
end

result unfinished
"#;

/// 版7の仮定のシートの原文。
const VERSION_SEVEN_GUESS: &str = r"kamo 1 guess
format rotation environment:10.0
record 0123456789abcdef

deck second source:assumed
card 201 count:1
end-deck
";

/// 版7の表を作ったDB。`user_version` は7。
fn create_version_seven(path: &Path) -> Connection {
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
    let connection = Connection::open(path).expect("the database opens");
    connection
        .execute_batch(VERSION_SEVEN_SCHEMA)
        .expect("the version seven tables are created");
    connection
        .pragma_update(None, "user_version", 7)
        .expect("the version is written");
    connection
}

/// 版7の記録を1行入れる。検索の欄は版8の段が変えないので、本文に適合する値を書き込む。
fn insert_version_seven_record(
    connection: &Connection,
    id: i64,
    text: &str,
    hash: &str,
    deleted_at: Option<i64>,
) {
    connection
        .execute(
            "INSERT INTO records
             (id, text, original_text, added_at, updated_at, deleted_at, hash, kind, format,
              card_set, revision, first_player, first_agent, first_deck_name, first_class,
              second_player, second_agent, second_deck_name, second_class, viewpoint, result,
              steps, turns)
             VALUES (?1, ?2, NULL, 1, 1, ?3, ?4, 'full', 'rotation', 10, 0,
                     'Alice', 'human', 'test sword', 'sword', 'Bob', 'greedy',
                     'test dragon', 'dragon', 'none', 'unfinished', 4, 1)",
            rusqlite::params![id, text, deleted_at, hash],
        )
        .expect("a record is written");
}

/// 版7のファイルは、記録にプレイヤー・デッキの版・対戦の種類・時刻・タグ・メモの欄を足して版8になる。
/// 今ある記録の原文・検索の欄・仮定のシートは変えず、足した欄は空から始まる。
#[test]
fn a_version_seven_store_gains_the_record_fields_and_keeps_its_rows() {
    let path = temp_store("version-seven");
    let connection = create_version_seven(&path);
    insert_version_seven_record(
        &connection,
        1,
        VERSION_SEVEN_RECORD,
        "0123456789abcdef",
        None,
    );
    insert_version_seven_record(
        &connection,
        2,
        VERSION_SEVEN_RECORD,
        "fedcba9876543210",
        Some(42),
    );
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [VERSION_SEVEN_GUESS],
        )
        .expect("a guess is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    assert_eq!(
        store.players().expect("the players are listed"),
        [
            Player {
                id: PlayerId::UNKNOWN,
                name: None
            },
            Player {
                id: PlayerId::SELF,
                name: None
            }
        ],
        "the user's row and the unnamed player's row are made"
    );
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert_eq!(record.text, VERSION_SEVEN_RECORD, "the text is kept");
    assert_eq!(
        record.entry.seats[0].player, "Alice",
        "the search columns are kept"
    );
    assert_eq!(record.entry.seats[1].agent, "greedy");
    assert_eq!(record.entry.result, cardsim_kamo::ResultValue::Unfinished);
    assert_eq!(record.entry.steps, 4);
    assert_eq!(record.entry.turns, 1);
    assert_eq!(record.entry.hash.to_string(), "0123456789abcdef");
    assert_eq!(record.entry.player_ids, [None, None]);
    assert_eq!(record.entry.deck_version_ids, [None, None]);
    assert_eq!(record.entry.match_kind, MatchKind::Unknown);
    assert_eq!(record.entry.played_at, None);
    assert!(record.entry.tags.is_empty(), "{:?}", record.entry.tags);
    assert_eq!(record.entry.memo, "");
    assert_eq!(record.original_text, None);

    // ごみ箱の記録も同じく空の欄を持つ。
    let trashed = store.trashed_records().expect("the trash is listed");
    assert_eq!(trashed.len(), 1);
    assert_eq!(trashed[0].id, cardsim_store::RecordId::new(2));
    assert_eq!(trashed[0].match_kind, MatchKind::Unknown);
    assert_eq!(trashed[0].player_ids, [None, None]);
    assert_eq!(trashed[0].deck_version_ids, [None, None]);

    // 仮定のシートは書き直さない。
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1);
    assert_eq!(guesses[0].text, VERSION_SEVEN_GUESS);
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    let record_columns = columns_of(&connection, "records");
    for added in [
        "first_player_id",
        "second_player_id",
        "first_deck_version_id",
        "second_deck_version_id",
        "match_kind",
        "played_at",
        "memo",
    ] {
        assert!(
            record_columns.iter().any(|column| column == added),
            "records has {added}: {record_columns:?}"
        );
    }
    clean(&path);
}

/// 版8のファイルを開くと、「不明」の行ができ、手数は選択と有効化を数えない数に直る。
/// 利用者が足したプレイヤーと、記録の席は変えない。
#[test]
fn a_version_eight_store_adds_the_unnamed_player_and_recounts_the_moves() {
    let path = temp_store("version-eight-unnamed");
    let connection = create_version_eight(&path);
    // 指し手4つと、プレイに続く選択の行、後攻の有効化の行が1行ずつある記録。
    // 版8の手数は選択と有効化も数えるので6。
    let text = VERSION_SEVEN_RECORD.replace(
        "play hand:1 id:101\nend",
        "play hand:1 id:101\nchoose enemy:1 id:101\nend\n\nturn 1 second\narm-extra-pp",
    );
    insert_version_seven_record(&connection, 1, &text, "0123456789abcdef", None);
    connection
        .execute("UPDATE records SET steps = 6", [])
        .expect("the old step count is written");
    // 利用者が足したプレイヤーを、先攻の席に当ててある。
    connection
        .execute("INSERT INTO players (id, name) VALUES (2, 'Alice')", [])
        .expect("a player is written");
    connection
        .execute("UPDATE records SET first_player_id = 2", [])
        .expect("the player is bound to the seat");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    assert_eq!(
        store
            .players()
            .expect("the players are listed")
            .into_iter()
            .map(|player| (player.id, player.name))
            .collect::<Vec<_>>(),
        [
            (PlayerId::UNKNOWN, None),
            (PlayerId::SELF, None),
            (PlayerId::new(2), Some("Alice".to_string()))
        ],
        "the named row is kept and the unnamed row is added"
    );
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert_eq!(
        record.entry.steps, 4,
        "the choice and the arm are not moves"
    );
    assert_eq!(record.entry.player_ids, [Some(PlayerId::new(2)), None]);
    assert_eq!(record.entry.seats[0].player, "Alice", "the text is kept");
    clean(&path);
}

/// 版8で記録に足した表と欄。
const VERSION_EIGHT_RECORD_FIELDS: &str = "
CREATE TABLE players (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE,
    CHECK (id = 1 OR name IS NOT NULL)
);
INSERT INTO players (id, name) VALUES (1, NULL);
CREATE TABLE record_tags (
    record_id INTEGER NOT NULL REFERENCES records(id),
    tag TEXT NOT NULL,
    PRIMARY KEY (record_id, tag)
);
ALTER TABLE records ADD COLUMN first_player_id INTEGER REFERENCES players(id);
ALTER TABLE records ADD COLUMN second_player_id INTEGER REFERENCES players(id);
ALTER TABLE records ADD COLUMN first_deck_version_id INTEGER REFERENCES deck_versions(id);
ALTER TABLE records ADD COLUMN second_deck_version_id INTEGER REFERENCES deck_versions(id);
ALTER TABLE records ADD COLUMN match_kind TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE records ADD COLUMN played_at INTEGER;
ALTER TABLE records ADD COLUMN memo TEXT NOT NULL DEFAULT '';
";

/// 版8の表を作ったDB。`user_version` は8。
fn create_version_eight(path: &Path) -> Connection {
    let connection = create_version_seven(path);
    connection
        .execute_batch(VERSION_EIGHT_RECORD_FIELDS)
        .expect("the version eight tables and columns are added");
    connection
        .pragma_update(None, "user_version", 8)
        .expect("the version is written");
    connection
}

/// 版8のファイルは、記録に名前の欄を足して版9になる。
/// 今ある記録の名前は空で、ほかの欄はそのまま。
#[test]
fn a_version_eight_store_gains_the_record_names_and_keeps_its_rows() {
    let path = temp_store("version-eight");
    let connection = create_version_eight(&path);
    insert_version_seven_record(
        &connection,
        1,
        VERSION_SEVEN_RECORD,
        "0123456789abcdef",
        None,
    );
    insert_version_seven_record(
        &connection,
        2,
        VERSION_SEVEN_RECORD,
        "fedcba9876543210",
        Some(42),
    );
    connection
        .execute(
            "INSERT INTO decks (id, name, class, memo, added_at, updated_at) \
             VALUES (1, 'test deck', 'sword', '', 1, 1)",
            [],
        )
        .expect("a deck is written");
    connection
        .execute(
            "INSERT INTO deck_versions
             (id, deck_id, number, format, created_card_set, created_revision, saved_at)
             VALUES (1, 1, 1, 'rotation', 10, 0, 1)",
            [],
        )
        .expect("a deck version is written");
    connection
        .execute(
            "UPDATE records SET first_player_id = 1, first_deck_version_id = 1, \
             match_kind = 'ranked', played_at = 1234, memo = 'メモ' WHERE id = 1",
            [],
        )
        .expect("the version eight columns are written");
    connection
        .execute(
            "INSERT INTO record_tags (record_id, tag) VALUES (1, 'tag')",
            [],
        )
        .expect("a tag is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let record = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert_eq!(record.entry.name, "", "the name starts empty");
    assert_eq!(record.text, VERSION_SEVEN_RECORD, "the text is kept");
    assert_eq!(record.entry.hash.to_string(), "0123456789abcdef");
    assert_eq!(record.entry.seats[0].player, "Alice");
    assert_eq!(record.entry.player_ids, [Some(PlayerId::SELF), None]);
    assert_eq!(
        record.entry.deck_version_ids,
        [Some(DeckVersionId::new(1)), None]
    );
    assert_eq!(record.entry.match_kind, MatchKind::Ranked);
    assert_eq!(record.entry.played_at, Some(1234));
    assert_eq!(record.entry.memo, "メモ");
    assert_eq!(record.entry.tags, ["tag".to_string()]);
    assert_eq!(record.entry.added_at, 1);
    assert_eq!(record.entry.updated_at, 1);

    // ごみ箱の記録も名前は空。
    let trashed = store.trashed_records().expect("the trash is listed");
    assert_eq!(trashed.len(), 1);
    assert_eq!(trashed[0].id, cardsim_store::RecordId::new(2));
    assert_eq!(trashed[0].name, "");
    assert_eq!(trashed[0].match_kind, MatchKind::Unknown);
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("the version is readable");
    assert_eq!(version, STORE_VERSION);
    let record_columns = columns_of(&connection, "records");
    assert!(
        record_columns.iter().any(|column| column == "name"),
        "records has name: {record_columns:?}"
    );
    clean(&path);
}

/// 版9の欄：記録の名前。
const VERSION_NINE_RECORD_NAME: &str = "
ALTER TABLE records ADD COLUMN name TEXT NOT NULL DEFAULT '';
";

/// 版10の表：プレイヤーに「不明」（ID -1、名前は空）の行を足し、名無しの行を許す。
const VERSION_TEN_PLAYERS: &str = "
CREATE TABLE players_with_unknown (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE,
    CHECK (id IN (1, -1) OR name IS NOT NULL)
);
INSERT INTO players_with_unknown (id, name) SELECT id, name FROM players;
INSERT INTO players_with_unknown (id, name) VALUES (-1, NULL);
DROP TABLE players;
ALTER TABLE players_with_unknown RENAME TO players;
";

/// 版11の表を作ったDB。`user_version` は11。
fn create_version_eleven(path: &Path) -> Connection {
    let connection = create_version_eight(path);
    connection
        .execute_batch(VERSION_NINE_RECORD_NAME)
        .expect("the version nine column is added");
    connection
        .execute_batch(VERSION_TEN_PLAYERS)
        .expect("the version ten table is created");
    connection
        .pragma_update(None, "user_version", 11)
        .expect("the version is written");
    connection
}

/// 版11の記録を1行入れる。`deleted_at` のある行はごみ箱にある。
fn insert_version_eleven_record(connection: &Connection, id: i64, deleted_at: Option<i64>) {
    connection
        .execute(
            "INSERT INTO records
             (id, text, added_at, updated_at, deleted_at, hash, kind, format, card_set, revision,
              first_player, first_agent, first_deck_name, first_class, second_player,
              second_agent, second_deck_name, second_class, viewpoint, result, steps, turns)
             VALUES (?1, ?2, 1, 1, ?3, ?4, 'full', 'rotation', 10, 0,
                     'Alice', 'human', 'test sword', 'sword', 'Bob', 'human',
                     'test dragon', 'dragon', 'none', 'unfinished', 4, 1)",
            rusqlite::params![id, VERSION_SEVEN_RECORD, deleted_at, format!("{id:016x}")],
        )
        .expect("a record is written");
}

/// 版11のデッキを1行入れる。`deleted_at` のあるデッキはごみ箱にある。
/// ごみ箱の一覧は最新の版を結合して読むので、版1も入れる。
fn insert_version_eleven_deck(connection: &Connection, id: i64, deleted_at: Option<i64>) {
    connection
        .execute(
            "INSERT INTO decks (id, name, class, memo, added_at, updated_at, deleted_at)
             VALUES (?1, 'a deck', 'sword', '', 1, 1, ?2)",
            rusqlite::params![id, deleted_at],
        )
        .expect("a deck is written");
    connection
        .execute(
            "INSERT INTO deck_versions
             (id, deck_id, number, format, created_card_set, created_revision, saved_at)
             VALUES (?1, ?1, 1, 'rotation', 10, 0, 1)",
            [id],
        )
        .expect("a deck version is written");
}

/// 版11のファイルは、ごみ箱の行の `deleted_at` をそのまま順番にして版12になる。
/// もとからごみ箱にある行は、`deleted_at` の新しい順（同じ秒なら `id` の大きい順）に並ぶ。
/// 開いた後にごみ箱へ入れた行は、もとからある行より前に並ぶ。
#[test]
fn a_version_eleven_store_orders_the_trash_by_when_its_rows_went_in() {
    let path = temp_store("version-eleven");
    let connection = create_version_eleven(&path);
    // 記録2と3は同じ秒に、記録1はその後にごみ箱へ入った。記録4はまだごみ箱の外にある。
    for (id, deleted_at) in [(1, Some(40)), (2, Some(30)), (3, Some(30)), (4, None)] {
        insert_version_eleven_record(&connection, id, deleted_at);
    }
    // デッキ1はデッキ2より後にごみ箱へ入り、デッキ3はまだごみ箱の外にある。
    for (id, deleted_at) in [(1, Some(50)), (2, Some(20)), (3, None)] {
        insert_version_eleven_deck(&connection, id, deleted_at);
    }
    drop(connection);

    let mut store = UserStore::open(&path).expect("the store opens and migrates");
    let trashed: Vec<i64> = store
        .trashed_records()
        .expect("the record trash is listed")
        .iter()
        .map(|record| record.id.raw())
        .collect();
    assert_eq!(
        trashed,
        [1, 3, 2],
        "the rows from the old trash are ordered by deleted_at, the same second by id"
    );
    let decks: Vec<i64> = store
        .trashed_decks()
        .expect("the deck trash is listed")
        .iter()
        .map(|deck| deck.id.raw())
        .collect();
    assert_eq!(
        decks,
        [1, 2],
        "the decks from the old trash are ordered by deleted_at"
    );

    store
        .trash_record(cardsim_store::RecordId::new(4))
        .expect("the record is trashed");
    store
        .trash_deck(DeckId::new(3))
        .expect("the deck is trashed");
    let trashed: Vec<i64> = store
        .trashed_records()
        .expect("the record trash is listed")
        .iter()
        .map(|record| record.id.raw())
        .collect();
    assert_eq!(
        trashed,
        [4, 1, 3, 2],
        "a record put into the trash now comes first"
    );
    let decks: Vec<i64> = store
        .trashed_decks()
        .expect("the deck trash is listed")
        .iter()
        .map(|deck| deck.id.raw())
        .collect();
    assert_eq!(
        decks,
        [3, 1, 2],
        "a deck put into the trash now comes first"
    );
    drop(store);
    clean(&path);
}

/// 版12で足す欄：デッキと記録をごみ箱へ入れた順番。
const VERSION_TWELVE_TRASH_ORDER: &str = "
ALTER TABLE decks ADD COLUMN trash_order INTEGER;
ALTER TABLE records ADD COLUMN trash_order INTEGER;
UPDATE decks SET trash_order = deleted_at WHERE deleted_at IS NOT NULL;
UPDATE records SET trash_order = deleted_at WHERE deleted_at IS NOT NULL;
";

/// 版12の表を作ったDB。`user_version` は12。
fn create_version_twelve(path: &Path) -> Connection {
    let connection = create_version_eleven(path);
    connection
        .execute_batch(VERSION_TWELVE_TRASH_ORDER)
        .expect("the version twelve columns are added");
    connection
        .pragma_update(None, "user_version", 12)
        .expect("the version is written");
    connection
}

/// 版12のDBを開いて記録の表を作り直しても、記録の内容と番号は変わらない。
/// 仮定のシートとタグは同じ記録に、席は同じプレイヤーとデッキの版に結び付いたままになる。
/// 最大の番号の記録を完全に削除しても、次に入れた記録にはそれより大きい番号が付く。
#[test]
fn a_version_twelve_store_rebuilds_the_records_without_reusing_a_number() {
    let path = temp_store("version-twelve-records");
    let connection = create_version_twelve(&path);
    // ごみ箱の外に記録1、ごみ箱に記録5。5がいちばん大きい。
    insert_version_seven_record(
        &connection,
        1,
        VERSION_SEVEN_RECORD,
        "0123456789abcdef",
        None,
    );
    insert_version_seven_record(
        &connection,
        5,
        VERSION_SEVEN_RECORD,
        "fedcba9876543210",
        Some(30),
    );
    insert_version_eleven_deck(&connection, 1, None);
    connection
        .execute_batch(
            "UPDATE records SET trash_order = 30 WHERE id = 5;
             UPDATE records SET first_player_id = 1, first_deck_version_id = 1 WHERE id = 1;
             INSERT INTO record_tags (record_id, tag) VALUES (1, 'live'), (5, 'gone');",
        )
        .expect("the rows that point at the records are written");
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [VERSION_SEVEN_GUESS],
        )
        .expect("a guess is written");
    drop(connection);

    let mut store = UserStore::open(&path).expect("the store opens and migrates");
    let live = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("the record is kept");
    assert_eq!(live.text, VERSION_SEVEN_RECORD, "the record text is kept");
    assert_eq!(
        live.entry.player_ids,
        [Some(PlayerId::SELF), None],
        "the player of the seat is kept"
    );
    assert_eq!(
        live.entry.deck_version_ids,
        [Some(DeckVersionId::new(1)), None],
        "the deck version of the seat is kept"
    );
    assert_eq!(live.entry.tags, ["live".to_string()], "the tags are kept");
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1, "the guess stays bound to the record");
    assert_eq!(
        guesses[0].record_id,
        cardsim_store::RecordId::new(1),
        "the guess points at the same record"
    );
    let trashed = store.trashed_records().expect("the trash is listed");
    assert_eq!(trashed.len(), 1);
    assert_eq!(
        trashed[0].id,
        cardsim_store::RecordId::new(5),
        "the trashed record keeps its number"
    );
    assert_eq!(trashed[0].deleted_at, Some(30), "the trash mark is kept");
    assert_eq!(trashed[0].tags, ["gone".to_string()]);

    // 移行時の最大の番号5を消してから記録を入れる。SQLiteが5を記憶していれば、次の番号は6になる。
    store
        .delete_record(cardsim_store::RecordId::new(5))
        .expect("the trashed record is deleted");
    let mut write = store.write().expect("the write starts");
    let next = write
        .insert_record(VERSION_SEVEN_RECORD)
        .expect("the record is inserted");
    write.commit().expect("the write commits");
    assert_eq!(
        next,
        cardsim_store::RecordId::new(6),
        "the number above the old largest is used"
    );
    // その6を完全に消しても、次は7で、6を使い回さない。
    store.trash_record(next).expect("the record is trashed");
    store.delete_record(next).expect("the record is deleted");
    let mut write = store.write().expect("the write starts");
    let after = write
        .insert_record(VERSION_SEVEN_RECORD)
        .expect("the record is inserted");
    write.commit().expect("the write commits");
    assert_eq!(
        after,
        cardsim_store::RecordId::new(7),
        "the number of the deleted record is not reused"
    );
    drop(store);
    clean(&path);
}

/// 開いたDBはWALで、別の接続からも同じモードに見える。
#[test]
fn the_store_uses_wal() {
    let path = temp_store("wal");
    let store = UserStore::open(&path).expect("the store opens");
    let connection = Connection::open(&path).expect("a second connection opens");
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .expect("the journal mode is readable");
    assert!(mode.eq_ignore_ascii_case("wal"), "{mode}");
    drop(connection);
    drop(store);
    clean(&path);
}

/// 表はデッキと記録のものだけ。指し手・評価値・思考の候補の表は作らない。
#[test]
fn the_store_has_only_the_deck_and_record_tables() {
    let path = temp_store("tables");
    let store = UserStore::open(&path).expect("the store opens");
    drop(store);
    let connection = Connection::open(&path).expect("the database opens");
    let mut statement = connection
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
             ORDER BY name",
        )
        .expect("the schema is readable");
    let names: Vec<String> = statement
        .query_map([], |row| row.get(0))
        .expect("the tables are listed")
        .map(|name| name.expect("a table name"))
        .collect();
    assert_eq!(
        names,
        [
            "archetype_attributes",
            "archetype_variants",
            "archetypes",
            "deck_tags",
            "deck_version_cards",
            "deck_versions",
            "decks",
            "guesses",
            "players",
            "record_tags",
            "records"
        ]
    );
    clean(&path);
}

/// 外部キーを持つ列は `REFERENCES` を宣言し、効かせた接続では親の無い行を入れられない。
#[test]
fn the_store_declares_and_enforces_its_foreign_keys() {
    let path = temp_store("foreign-keys");
    let store = UserStore::open(&path).expect("the store opens");
    drop(store);
    let connection = Connection::open(&path).expect("the database opens");
    for (table, parent) in [
        ("deck_versions", "decks"),
        ("deck_version_cards", "deck_versions"),
        ("deck_tags", "decks"),
        ("guesses", "records"),
        ("record_tags", "records"),
    ] {
        let sql: String = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("the schema is readable");
        assert!(
            sql.contains(&format!("REFERENCES {parent}")),
            "{table} has no foreign key to {parent}: {sql}"
        );
    }
    // 記録の席のプレイヤーとデッキの版も、それぞれの表を指す。
    {
        let sql: String = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'records'",
                [],
                |row| row.get(0),
            )
            .expect("the schema is readable");
        for parent in ["players", "deck_versions"] {
            assert!(
                sql.contains(&format!("REFERENCES {parent}")),
                "records has no foreign key to {parent}: {sql}"
            );
        }
    }
    // デッキも版も消さないので、外部キーに連鎖の削除は付けない。
    for table in ["deck_versions", "deck_version_cards", "deck_tags"] {
        let sql: String = connection
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("the schema is readable");
        assert!(!sql.contains("CASCADE"), "{table} cascades: {sql}");
    }
    connection
        .execute_batch("PRAGMA foreign_keys = ON")
        .expect("foreign keys are on");
    for sql in [
        "INSERT INTO deck_versions (deck_id, number, format, created_card_set, created_revision, saved_at) \
         VALUES (999, 1, 'rotation', 10, 0, 1)",
        "INSERT INTO deck_version_cards (version_id, card_id, count) VALUES (999, 1, 1)",
        "INSERT INTO deck_tags (deck_id, tag) VALUES (999, 'tag')",
    ] {
        assert!(
            connection.execute(sql, []).is_err(),
            "a row without its parent is inserted: {sql}"
        );
    }
    clean(&path);
}

/// 知らない版のDBはエラーにし、ファイルを変えない。
#[test]
fn an_unknown_version_is_an_error_and_leaves_the_file_alone() {
    let path = temp_store("unknown");
    UserStore::open(&path).expect("the store opens");
    let connection = Connection::open(&path).expect("the database opens");
    connection
        .pragma_update(None, "user_version", STORE_VERSION + 1)
        .expect("the version is written");
    drop(connection);
    let before = std::fs::read(&path).expect("the file is readable");
    let error = UserStore::open(&path)
        .err()
        .expect("the version is unknown");
    assert!(
        error.contains(&format!("unknown store version {}", STORE_VERSION + 1)),
        "{error}"
    );
    assert_eq!(
        std::fs::read(&path).expect("the file is still readable"),
        before,
        "the failed open changed the file"
    );
    for suffix in ["-wal", "-shm"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        assert!(
            !PathBuf::from(side).exists(),
            "the failed open made a {suffix} file"
        );
    }
    clean(&path);
}

/// 版13で記録の表を作り直すSQL。
const VERSION_THIRTEEN_RECORDS: &str = "
CREATE TABLE records_with_ids (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    card_set INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    limits INTEGER,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER,
    first_player_id INTEGER REFERENCES players(id),
    second_player_id INTEGER REFERENCES players(id),
    first_deck_version_id INTEGER REFERENCES deck_versions(id),
    second_deck_version_id INTEGER REFERENCES deck_versions(id),
    match_kind TEXT NOT NULL DEFAULT 'unknown',
    played_at INTEGER,
    memo TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '',
    trash_order INTEGER
);
INSERT INTO records_with_ids (
    id, text, original_text, added_at, updated_at, deleted_at, hash, kind, format, card_set,
    revision, limits, first_player, first_agent, first_deck_name, first_class, second_player,
    second_agent, second_deck_name, second_class, viewpoint, result, steps, turns, from_hash,
    from_step, first_player_id, second_player_id, first_deck_version_id,
    second_deck_version_id, match_kind, played_at, memo, name, trash_order
)
SELECT id, text, original_text, added_at, updated_at, deleted_at, hash, kind, format, card_set,
    revision, limits, first_player, first_agent, first_deck_name, first_class, second_player,
    second_agent, second_deck_name, second_class, viewpoint, result, steps, turns, from_hash,
    from_step, first_player_id, second_player_id, first_deck_version_id,
    second_deck_version_id, match_kind, played_at, memo, name, trash_order
FROM records;
DROP TABLE records;
ALTER TABLE records_with_ids RENAME TO records;
";

/// 版13のDBを手書きのSQLで作る。
fn create_version_thirteen(path: &Path) -> Connection {
    let connection = create_version_twelve(path);
    connection
        .execute_batch(VERSION_THIRTEEN_RECORDS)
        .expect("the version thirteen records are created");
    connection
        .pragma_update(None, "user_version", 13)
        .expect("the version is written");
    connection
}

/// 版13から版14へ移行するとアーキタイプの表と列が増える。
/// デッキ・記録・ごみ箱の記録の既存の値は変わらず、新しい列は `NULL` または `none` になる。
#[test]
fn a_version_thirteen_store_gains_the_archetype_tables_and_columns() {
    let path = temp_store("version-thirteen");
    let connection = create_version_thirteen(&path);
    insert_version_seven_record(
        &connection,
        1,
        VERSION_SEVEN_RECORD,
        "0123456789abcdef",
        None,
    );
    insert_version_seven_record(
        &connection,
        5,
        VERSION_SEVEN_RECORD,
        "fedcba9876543210",
        Some(30),
    );
    insert_version_eleven_deck(&connection, 1, None);
    connection
        .execute_batch(
            "UPDATE records SET trash_order = 30 WHERE id = 5;
             UPDATE records SET first_player_id = 1, first_deck_version_id = 1,
                 name = '名前', memo = 'メモ', match_kind = 'ranked', played_at = 1234
                 WHERE id = 1;
             INSERT INTO record_tags (record_id, tag) VALUES (1, 'live'), (5, 'gone');
             INSERT INTO players (id, name) VALUES (2, 'Alice');
             UPDATE records SET second_player_id = 2 WHERE id = 1;",
        )
        .expect("the rows are written");
    connection
        .execute(
            "INSERT INTO guesses (id, record_id, text, added_at) VALUES (1, 1, ?1, 1)",
            [VERSION_SEVEN_GUESS],
        )
        .expect("a guess is written");
    drop(connection);

    let store = UserStore::open(&path).expect("the store opens and migrates");
    let live = store
        .record(cardsim_store::RecordId::new(1))
        .expect("the record reads")
        .expect("stored");
    assert_eq!(live.text, VERSION_SEVEN_RECORD, "the text is kept");
    assert_eq!(
        live.entry.player_ids,
        [Some(PlayerId::SELF), Some(PlayerId::new(2))]
    );
    assert_eq!(
        live.entry.deck_version_ids,
        [Some(DeckVersionId::new(1)), None]
    );
    assert_eq!(live.entry.match_kind, MatchKind::Ranked);
    assert_eq!(live.entry.played_at, Some(1234));
    assert_eq!(live.entry.memo, "メモ");
    assert_eq!(live.entry.name, "名前");
    assert_eq!(live.entry.tags, ["live".to_string()]);
    assert_eq!(
        live.entry.seat_archetypes,
        [SeatArchetype::None, SeatArchetype::None]
    );
    let trashed = store.trashed_records().expect("the trash is listed");
    assert_eq!(trashed.len(), 1);
    assert_eq!(trashed[0].id, cardsim_store::RecordId::new(5));
    assert_eq!(trashed[0].deleted_at, Some(30));
    assert_eq!(trashed[0].tags, ["gone".to_string()]);
    assert_eq!(
        trashed[0].seat_archetypes,
        [SeatArchetype::None, SeatArchetype::None]
    );
    let version = store
        .deck_version(DeckVersionId::new(1))
        .expect("the version reads")
        .expect("stored");
    assert_eq!(version.archetype, None);
    assert_eq!(
        store
            .deck(DeckId::new(1))
            .expect("the deck reads")
            .expect("stored")
            .archetype,
        None
    );
    let guesses = store
        .guesses(cardsim_store::RecordId::new(1))
        .expect("the guesses read");
    assert_eq!(guesses.len(), 1, "the guess stays");
    assert!(store.archetypes().expect("the archetypes read").is_empty());
    drop(store);

    let connection = Connection::open(&path).expect("the database opens");
    for (sql, expected) in [
        (
            "SELECT first_archetype_source FROM records WHERE id = 1",
            "none",
        ),
        (
            "SELECT second_archetype_source FROM records WHERE id = 1",
            "none",
        ),
        (
            "SELECT first_archetype_source FROM records WHERE id = 5",
            "none",
        ),
    ] {
        let value: String = connection
            .query_row(sql, [], |row| row.get(0))
            .expect("the source reads");
        assert_eq!(value, expected, "{sql}");
    }
    for sql in [
        "SELECT first_archetype_id FROM records WHERE id = 1",
        "SELECT second_archetype_id FROM records WHERE id = 1",
        "SELECT first_variant_id FROM records WHERE id = 5",
        "SELECT archetype_id FROM deck_versions WHERE id = 1",
        "SELECT variant_id FROM deck_versions WHERE id = 1",
    ] {
        let value: Option<i64> = connection
            .query_row(sql, [], |row| row.get(0))
            .expect("the column reads");
        assert_eq!(value, None, "{sql}");
    }
    for table in ["archetypes", "archetype_attributes", "archetype_variants"] {
        let found: i64 = connection
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("the schema is readable");
        assert_eq!(found, 1, "{table} is created");
    }
    clean(&path);
}
