//! 記録の表：原文・検索の欄・書き換え・ごみ箱・仮定のシート。
//!
//! 原文は自作のカードのIDと名前で書いた正規形の `.kamo` を使う。カードIDテーブルは読まない。

use std::path::{Path, PathBuf};

use cardsim_core::{Class, Seat};
use cardsim_kamo::{
    Hash, Origin, RecordKind, ResultValue, SeatClass, Viewpoint, parse_record, record_hash,
    write_record,
};
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};
use cardsim_store::{DeckVersionId, MatchKind, NewDeck, PlayerId, RecordId, StoreWrite, UserStore};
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

/// 対局1局の正規形の原文。先攻はロイヤル、後攻はドラゴン。
///
/// 指し手はマリガン2つ・`play`・`end` の4つで、`turn` の行は1つ。
const RECORD: &str = r#"kamo 1 record full
format rotation environment:10.0
seat first player:"Alice" agent:human class:sword
seat second player:"Bob" agent:greedy class:dragon
viewpoint none
hand first:visible second:hidden

deck first source:declared
deck-name "test sword" ; a note on the name
card 101 [test card] count:1
end-deck

deck second source:declared
deck-name "test dragon"
card 201 [other test card] count:1
end-deck

opening
mulligan first return:-
mulligan second return:-

turn 1 first
play hand:1 id:101
end

result unfinished
"#;

/// 観測の記録。席のクラスは `!` と `?`。
const OBSERVED: &str = r#"kamo 1 record observed
format rotation environment:10.0
seat first player:"" agent:human class:!
seat second player:"" agent:human class:?
viewpoint none
hand first:hidden second:hidden

deck first source:observed
card 101 count:1
end-deck

deck second source:observed
card 201 count:1
end-deck

opening
result unknown
"#;

/// 原文を読んで書き直した正規形。
fn canonical(text: &str) -> String {
    write_record(&parse_record(text).expect("the record reads"))
}

/// 記録を入れてIDを返す。
fn insert(store: &mut UserStore, text: &str) -> RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(text).expect("the record is inserted");
    write.commit().expect("the write commits");
    id
}

/// 空のカードのデッキをDBに入れ、その最新の版のIDを返す。
fn deck_version(store: &mut UserStore, name: &str, class: Class) -> DeckVersionId {
    let format = Format::rotation(Environment::new(10, 0));
    let id = {
        let mut write = store.write().expect("the write starts");
        let id = write
            .insert_deck(&NewDeck {
                name,
                class,
                format,
                cards: &[],
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
        id
    };
    let deck = store.deck(id).expect("the deck reads").expect("stored");
    assert_eq!(deck.id, id);
    deck.version_id
}

/// プレイヤーを足してIDを返す。
fn player(store: &mut UserStore, name: &str) -> PlayerId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_player(name).expect("the player is inserted");
    write.commit().expect("the write commits");
    id
}

/// アンリミテッドの記録は、一覧の連番を検索の欄に持つ。
#[test]
fn the_search_columns_keep_the_format_of_the_record() {
    let path = temp_store("record-formats");
    let mut store = UserStore::open(&path).expect("the store opens");
    for (header, format) in [
        (
            "format unlimited environment:10.0 limits:3",
            FormatKind::Unlimited {
                limits: LimitId::new(3),
            },
        ),
        ("format infinity environment:10.0", FormatKind::Infinity),
    ] {
        let text = canonical(&RECORD.replace("format rotation environment:10.0", header));
        let id = insert(&mut store, &text);
        let entry = store
            .record(id)
            .expect("the record reads")
            .expect("stored")
            .entry;
        assert_eq!(entry.format, format, "{header}");
        assert_eq!(entry.card_set, 10, "{header}");
        assert_eq!(entry.revision, 0, "{header}");
    }
    clean(&path);
}

/// 2局目の原文。`deck-name` と結果だけが違う。
fn changed(text: &str, name: &str, result: &str) -> String {
    let text = text.replace("\"test sword\"", &format!("\"{name}\""));
    text.replace("result unfinished", &format!("result {result}"))
}

/// 保存した原文・検索の欄・読み直しが原文と合う。
#[test]
fn a_record_round_trips_with_its_search_columns() {
    let path = temp_store("record-round-trip");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let id = insert(&mut store, &text);

    let listed = store.list_records().expect("the records are listed");
    assert_eq!(listed.len(), 1);
    let entry = &listed[0];
    assert_eq!(entry.id, id, "one record");
    assert_eq!(
        entry.hash,
        record_hash(&parse_record(&text).expect("the record reads"))
    );
    assert_eq!(entry.kind, RecordKind::Full);
    assert_eq!(entry.format, FormatKind::Rotation);
    assert_eq!(entry.card_set, 10);
    assert_eq!(entry.revision, 0);
    assert_eq!(entry.seats[0].player, "Alice");
    assert_eq!(entry.seats[0].agent, "human");
    assert_eq!(entry.seats[0].deck_name.as_deref(), Some("test sword"));
    assert_eq!(
        entry.seats[0].class,
        SeatClass::Class(cardsim_core::Class::Sword)
    );
    assert_eq!(entry.seats[1].player, "Bob");
    assert_eq!(entry.seats[1].agent, "greedy");
    assert_eq!(entry.seats[1].deck_name.as_deref(), Some("test dragon"));
    assert_eq!(
        entry.seats[1].class,
        SeatClass::Class(cardsim_core::Class::Dragon)
    );
    assert_eq!(entry.viewpoint, Viewpoint::Nobody);
    assert_eq!(entry.result, ResultValue::Unfinished);
    // マリガン2つ・`play`・`end` の4つ。`turn` の行は1つ。
    assert_eq!(entry.steps, 4);
    assert_eq!(entry.turns, 1);
    assert_eq!(entry.from, None);
    assert_eq!(entry.deleted_at, None);

    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.entry, *entry);
    assert_eq!(stored.text, text, "the canonical text comes back as it was");
    assert!(
        stored.text.contains("[test card]"),
        "the annotations are kept"
    );
    assert_eq!(stored.original_text, None);
    assert_eq!(store.record(RecordId::new(999)).expect("no rows"), None);

    clean(&path);
}

/// `from` の行を持つ記録は、分岐元のハッシュと指し手の数を検索の欄に書く。
#[test]
fn a_branch_records_where_it_came_from() {
    let path = temp_store("record-from");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD).replace(
        "\nopening\n",
        "\nfrom record:0123456789abcdef step:2\n\nopening\n",
    );
    let id = insert(&mut store, &text);
    let entry = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry;
    assert_eq!(
        entry.from,
        Some(Origin {
            record: Hash::new(0x0123_4567_89ab_cdef),
            step: 2,
        })
    );
    clean(&path);
}

/// 読めない原文と正規形でない原文は入らず、表に残らない。
#[test]
fn text_that_does_not_read_or_is_not_canonical_is_refused() {
    let path = temp_store("record-refused");
    let mut store = UserStore::open(&path).expect("the store opens");
    let mut write = store.write().expect("the write starts");
    assert!(write.insert_record("not a record\n").is_err());
    assert!(write.commit().is_err(), "a broken write did not commit");
    // 旧い形の `format` の行（`environment:<弾> revision:<リビジョン>`）。
    let not_canonical = RECORD.replace(
        "format rotation environment:10.0",
        "format rotation revision:0 environment:10",
    );
    let mut write = store.write().expect("the write starts");
    let error = write
        .insert_record(&not_canonical)
        .expect_err("the record is not canonical");
    assert!(
        error.contains("environment:<card set>.<revision>"),
        "{error}"
    );
    assert!(write.commit().is_err(), "a broken write did not commit");
    assert!(
        store
            .list_records()
            .expect("the records are listed")
            .is_empty()
    );
    clean(&path);
}

/// 2回書き換えても、`original_text` は最初の書き換えの前の原文のまま。
/// 書き換えたことの無い記録は空。
#[test]
fn the_first_edit_keeps_the_original_text_and_later_edits_do_not_change_it() {
    let path = temp_store("record-original");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = canonical(RECORD);
    let id = insert(&mut store, &first);
    let untouched = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(untouched.original_text, None, "an unedited record is empty");

    let second = canonical(&changed(&first, "edited sword", "unfinished"));
    store
        .update_record_text(id, &second)
        .expect("the record is rewritten");
    let edited = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(edited.text, second);
    assert_eq!(edited.original_text.as_deref(), Some(first.as_str()));
    assert_eq!(
        edited.entry.seats[0].deck_name.as_deref(),
        Some("edited sword")
    );

    let third = canonical(&changed(&first, "edited again", "first-wins"));
    store
        .update_record_text(id, &third)
        .expect("the record is rewritten again");
    let edited = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(edited.text, third);
    assert_eq!(edited.original_text.as_deref(), Some(first.as_str()));
    assert_eq!(edited.entry.result, ResultValue::FirstWins);
    assert_eq!(
        edited.entry.hash,
        record_hash(&parse_record(&third).expect("the record reads")),
        "the search columns are rewritten with the text"
    );

    clean(&path);
}

/// ごみ箱に入れた記録は一覧から消え、戻すと現れる。
#[test]
fn the_trash_hides_a_record_and_the_restore_brings_it_back() {
    let path = temp_store("record-trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &canonical(RECORD));
    let second = insert(&mut store, &canonical(&changed(RECORD, "second", "draw")));
    store.trash_record(first).expect("the record is trashed");
    assert!(
        store
            .record(first)
            .expect("the trashed record reads")
            .is_some(),
        "a trashed record is still readable by id"
    );
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(listed, [second]);
    let trashed: Vec<RecordId> = store
        .trashed_records()
        .expect("the trash is listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(trashed, [first]);

    store.restore_record(first).expect("the record is restored");
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(
        listed,
        [second, first],
        "the list is the newest first, then the largest id"
    );
    assert!(
        store
            .trashed_records()
            .expect("the trash is empty")
            .is_empty()
    );

    assert!(store.trash_record(RecordId::new(999)).is_err());
    assert!(store.restore_record(RecordId::new(999)).is_err());
    clean(&path);
}

/// ごみ箱の記録は、入れた新しい順に並ぶ。同じ秒でも、後から入れたものが先。
#[test]
fn the_trash_lists_the_record_that_went_in_last_first() {
    let path = temp_store("record-trash-order");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let third = insert(&mut store, &text);
    // IDの順でも逆順でもない並びで入れる。
    for id in [third, first, second] {
        store.trash_record(id).expect("the record is trashed");
    }
    // どれも同じ秒に入れたことにする。秒だけでは前後が決まらない。
    let connection = Connection::open(&path).expect("the database opens");
    connection
        .execute("UPDATE records SET deleted_at = 1000", [])
        .expect("the trash time is made the same");
    drop(connection);

    let trashed: Vec<RecordId> = store
        .trashed_records()
        .expect("the trash is listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(
        trashed,
        [second, first, third],
        "the record that went in last is first"
    );
    clean(&path);
}

/// ごみ箱の記録を完全に消すと、記録を指す行が残らず、プレイヤーとデッキは残る。
/// ごみ箱に無い記録は断り、空にするとごみ箱の外の記録は残る。
#[test]
fn the_trash_can_be_deleted_for_good_without_taking_players_or_decks() {
    let path = temp_store("record-delete");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let first = insert(&mut store, &text);
    let second = insert(
        &mut store,
        &canonical(&RECORD.replace("result unfinished", "result draw")),
    );
    let live = insert(
        &mut store,
        &canonical(&RECORD.replace("result unfinished", "result first-wins")),
    );
    let hash = record_hash(&parse_record(&text).expect("the record reads"));
    store
        .insert_guess(&format!(
            "kamo 1 guess\nformat rotation environment:10.0\nrecord {hash}\n\n\
             deck second source:assumed\ncard 201 count:1\nend-deck\n"
        ))
        .expect("the guess is linked to the record");
    let version = deck_version(&mut store, "ランプ", Class::Sword);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_tags(first, &["大会前".to_string()])
            .expect("the tag is written");
        write
            .set_record_tags(second, &["空にする".to_string()])
            .expect("the tag is written");
        write
            .set_record_tags(live, &["残す".to_string()])
            .expect("the tag is written");
        write
            .set_record_player(first, Seat::First, Some(PlayerId::SELF))
            .expect("the player is written");
        write
            .set_record_deck_version(first, Seat::First, Some(version))
            .expect("the deck version is written");
        write.commit().expect("the write commits");
    }
    store.trash_record(first).expect("the record is trashed");
    store.trash_record(second).expect("the record is trashed");

    let error = store
        .delete_record(live)
        .expect_err("a live record is not deleted");
    assert!(error.contains("not in the trash"), "{error}");
    assert!(
        store.record(live).expect("the live record reads").is_some(),
        "the refused delete leaves the live record"
    );

    store
        .delete_record(first)
        .expect("the trashed record is deleted");
    assert!(
        store.record(first).expect("the record reads").is_none(),
        "the record row is gone"
    );
    let connection = Connection::open(&path).expect("the database opens");
    let tags: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM record_tags WHERE record_id = ?1",
            [first.raw()],
            |row| row.get(0),
        )
        .expect("the tags are counted");
    let guesses: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM guesses WHERE record_id = ?1",
            [first.raw()],
            |row| row.get(0),
        )
        .expect("the guesses are counted");
    assert_eq!(tags, 0, "the tags of the record are gone");
    assert_eq!(guesses, 0, "the guesses of the record are gone");
    drop(connection);
    assert!(
        store
            .players()
            .expect("the players read")
            .iter()
            .any(|player| player.id == PlayerId::SELF),
        "the player stays"
    );
    assert!(
        store
            .deck_version(version)
            .expect("the deck version reads")
            .is_some(),
        "the deck stays"
    );

    let emptied = store.empty_trash().expect("the trash is emptied");
    assert_eq!(emptied, 1, "only the trashed record is deleted");
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(listed, [live], "the record outside the trash stays");
    // 空にすると、ごみ箱の記録を指す行だけが消え、ごみ箱の外の記録の行は残る。
    let connection = Connection::open(&path).expect("the database opens");
    let tags_of = |id: RecordId| -> i64 {
        connection
            .query_row(
                "SELECT COUNT(*) FROM record_tags WHERE record_id = ?1",
                [id.raw()],
                |row| row.get(0),
            )
            .expect("the tags are counted")
    };
    assert_eq!(
        tags_of(second),
        0,
        "the tags of the emptied record are gone"
    );
    assert_eq!(tags_of(live), 1, "the tags of the live record stay");
    drop(connection);
    assert_eq!(
        store
            .empty_trash()
            .expect("the empty trash is emptied again"),
        0
    );
    assert!(store.delete_record(RecordId::new(999)).is_err());

    clean(&path);
}

/// ごみ箱から完全に消した記録の番号は、後に入れた記録に使い回さない。
/// ごみ箱を空にしたときも同じ。
#[test]
fn a_deleted_record_number_is_not_given_to_a_later_record() {
    let path = temp_store("record-number-reuse");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    // 番号1・2の記録が入る。
    insert(&mut store, &text);
    let second = insert(&mut store, &text);
    // いちばん大きい番号2の記録を完全に消してから、別の記録を入れる。番号は3。
    store.trash_record(second).expect("the record is trashed");
    store.delete_record(second).expect("the record is deleted");
    let third = insert(&mut store, &canonical(&changed(&text, "test new", "draw")));
    assert_eq!(
        third,
        RecordId::new(3),
        "the deleted number 2 is not reused"
    );
    // 空にしたときも、消した3の次になる。番号は4。
    store.trash_record(third).expect("the record is trashed");
    store.empty_trash().expect("the trash is emptied");
    let fourth = insert(
        &mut store,
        &canonical(&changed(&text, "test next", "first-wins")),
    );
    assert_eq!(
        fourth,
        RecordId::new(4),
        "the emptied numbers are not reused"
    );
    clean(&path);
}

/// 仮定のシートは、結ぶ記録のハッシュがあれば入り、無ければ入らない。
/// 同じハッシュの記録が複数あれば `id` の小さい方に結ぶ。
#[test]
fn a_guess_is_kept_only_when_its_record_exists() {
    let path = temp_store("record-guess");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let hash = record_hash(&parse_record(&text).expect("the record reads"));
    let guess = |hash: &str| {
        format!(
            "kamo 1 guess\nformat rotation environment:10.0\nrecord {hash}\n\n\
             deck second source:assumed\ncard 201 count:1\nend-deck\n"
        )
    };

    let missing = guess("0000000000000000");
    let error = store
        .insert_guess(&missing)
        .expect_err("the record does not exist");
    assert!(error.contains("0000000000000000"), "{error}");
    assert!(
        store
            .guesses(first)
            .expect("the guesses are listed")
            .is_empty()
    );

    let (id_of_guess, bound) = store
        .insert_guess(&guess(&hash.to_string()))
        .expect("the guess is linked to the record");
    assert_eq!(bound, first, "the guess binds to the smaller id");
    let guesses = store.guesses(first).expect("the guesses are listed");
    assert_eq!(guesses.len(), 1);
    assert_eq!(guesses[0].id, id_of_guess);
    assert_eq!(guesses[0].record_id, first);
    assert!(
        store
            .guesses(second)
            .expect("the guesses are listed")
            .is_empty(),
        "only the smaller id is bound"
    );
    assert_eq!(
        guesses[0].text,
        format!(
            "kamo 1 guess\nformat rotation environment:10.0\nrecord {hash}\n\n\
             deck second source:assumed\ncard 201 count:1\nend-deck\n"
        )
    );

    clean(&path);
}

/// 仮定のシートは、ごみ箱の外の記録を先に、その中で `id` の小さい方に結ぶ。
/// ごみ箱の外に無ければ、ごみ箱の記録の `id` の小さい方に結ぶ。
#[test]
fn a_guess_prefers_the_live_record_and_falls_back_to_the_trash() {
    let path = temp_store("record-guess-trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let hash = record_hash(&parse_record(&text).expect("the record reads"));
    let guess = format!(
        "kamo 1 guess\nformat rotation environment:10.0\nrecord {hash}\n\n\
         deck second source:assumed\ncard 201 count:1\nend-deck\n"
    );

    // ごみ箱の外に2つあるときは、`id` の小さい方。
    let (_, bound) = store.insert_guess(&guess).expect("the guess is linked");
    assert_eq!(bound, first, "both are live, so the smaller id is bound");

    // `id` の小さい方をごみ箱へ入れると、ごみ箱の外に残った記録に結ぶ。
    store.trash_record(first).expect("the record is trashed");
    let (_, bound) = store.insert_guess(&guess).expect("the guess is linked");
    assert_eq!(
        bound, second,
        "the live record is chosen over the one in the trash"
    );

    // ごみ箱の外に無くなると、ごみ箱の記録の `id` の小さい方に結ぶ。
    store.trash_record(second).expect("the record is trashed");
    let (_, bound) = store.insert_guess(&guess).expect("the guess is linked");
    assert_eq!(
        bound, first,
        "the smaller id in the trash is bound as before"
    );

    clean(&path);
}

/// 仮定のシートを結んだ記録は、注釈だけの書き換えはでき、ハッシュの変わる書き換えは断る。
/// 断ったときは原文も `original_text` も変えない。
#[test]
fn a_record_with_guesses_keeps_its_hash() {
    let path = temp_store("record-guess-edit");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let id = insert(&mut store, &text);
    let hash = record_hash(&parse_record(&text).expect("the record reads"));
    store
        .insert_guess(&format!(
            "kamo 1 guess\nformat rotation environment:10.0\nrecord {hash}\n\n\
             deck second source:assumed\ncard 201 count:1\nend-deck\n"
        ))
        .expect("the guess is linked to the record");

    // 注釈はハッシュに入らないので、書き換えられる [kamo:hash]。
    let noted = canonical(&RECORD.replace("; a note on the name", "; another note"));
    store
        .update_record_text(id, &noted)
        .expect("a note-only edit keeps the hash");

    // 指し手の後の結果を変えるとハッシュが変わり、断る。
    let moved = canonical(&noted.replace("result unfinished", "result first-wins"));
    let error = store
        .update_record_text(id, &moved)
        .expect_err("the hash would change under the guess");
    assert!(error.contains(&hash.to_string()), "{error}");
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.text, noted, "the refused edit leaves the text");
    assert_eq!(stored.original_text.as_deref(), Some(text.as_str()));

    // 仮定のシートの無い記録は、ハッシュが変わっても書き換えられる。
    let other = insert(&mut store, &text);
    store
        .update_record_text(other, &moved)
        .expect("a record without guesses takes any edit");

    clean(&path);
}

/// 同じ記録に複数の仮定のシートを結べ、`id` の昇順で返す。
#[test]
fn the_guesses_of_a_record_come_in_id_order() {
    let path = temp_store("record-guess-order");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let id = insert(&mut store, &text);
    let hash = record_hash(&parse_record(&text).expect("the record reads"));
    let guess = |note: &str| {
        format!(
            "kamo 1 guess\nformat rotation environment:10.0\nrecord {hash}\n\n\
             deck second source:assumed\ncard 201 count:1 ; {note}\nend-deck\n"
        )
    };
    let first = store
        .insert_guess(&guess("first"))
        .expect("the first guess is linked")
        .0;
    let second = store
        .insert_guess(&guess("second"))
        .expect("the second guess is linked")
        .0;
    assert!(first < second);
    let listed: Vec<_> = store
        .guesses(id)
        .expect("the guesses are listed")
        .into_iter()
        .map(|guess| guess.id)
        .collect();
    assert_eq!(listed, [first, second]);
    clean(&path);
}

/// 観測の記録の席の `?`・`!` は、検索の欄にもそのまま入る。
#[test]
fn the_hidden_and_unreadable_seat_classes_are_kept() {
    let path = temp_store("record-seat-marks");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, OBSERVED);
    let entry = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry;
    assert_eq!(entry.seats[0].class, SeatClass::Unread);
    assert_eq!(entry.seats[1].class, SeatClass::Hidden);
    clean(&path);
}

/// 原文に無い欄をすべて書き込み、読み直すと同じ値になる。
/// 先攻と後攻に違う値を書き込む。同じ値なら成功にして `updated_at` を変えない。
/// 原文を書き換えても欄は残り、欄は空に戻せる。
#[test]
fn the_fields_that_only_the_db_has_round_trip() {
    let path = temp_store("record-fields");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = deck_version(&mut store, "sword deck", Class::Sword);
    let dragon = deck_version(&mut store, "dragon deck", Class::Dragon);
    let first = player(&mut store, "first player");
    let second = player(&mut store, "second player");
    assert_ne!(first, second, "the two players are apart");
    let text = canonical(RECORD);
    let hash = record_hash(&parse_record(&text).expect("the record reads"));
    let id = insert(&mut store, &text);

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_player(id, Seat::First, Some(first))
            .expect("the first player is bound");
        write
            .set_record_player(id, Seat::Second, Some(second))
            .expect("the second player is bound");
        write
            .set_record_deck_version(id, Seat::First, Some(sword))
            .expect("the first deck is bound");
        write
            .set_record_deck_version(id, Seat::Second, Some(dragon))
            .expect("the second deck is bound");
        write
            .set_record_match_kind(id, MatchKind::Ranked)
            .expect("the kind is written");
        write
            .set_record_played_at(id, Some(1_700_000_000))
            .expect("the time is written");
        write
            .set_record_memo(id, "1行目\n2行目")
            .expect("the memo is written");
        write
            .set_record_name(id, "記録の名前")
            .expect("the name is written");
        write
            .set_record_tags(id, &["b".to_string(), "a".to_string(), "a".to_string()])
            .expect("the tags are written");
        write.commit().expect("the write commits");
    }
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    let entry = &stored.entry;
    assert_eq!(entry.player_ids, [Some(first), Some(second)]);
    assert_eq!(entry.deck_version_ids, [Some(sword), Some(dragon)]);
    assert_eq!(entry.match_kind, MatchKind::Ranked);
    assert_eq!(entry.played_at, Some(1_700_000_000));
    assert_eq!(
        entry.tags,
        ["a".to_string(), "b".to_string()],
        "the tags are trimmed, deduplicated and sorted"
    );
    assert_eq!(entry.memo, "1行目\n2行目");
    assert_eq!(entry.name, "記録の名前");
    assert_eq!(stored.text, text, "the text is not rewritten");
    assert_eq!(entry.hash, hash, "the hash is not rewritten");

    // 同じ値を書き直しても、`updated_at` は変わらない。
    let time = entry.updated_at;
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_player(id, Seat::First, Some(first))
            .expect("the same player is accepted");
        write
            .set_record_player(id, Seat::Second, Some(second))
            .expect("the same player is accepted");
        write
            .set_record_deck_version(id, Seat::First, Some(sword))
            .expect("the same deck is accepted");
        write
            .set_record_deck_version(id, Seat::Second, Some(dragon))
            .expect("the same deck is accepted");
        write
            .set_record_match_kind(id, MatchKind::Ranked)
            .expect("the same kind is accepted");
        write
            .set_record_played_at(id, Some(1_700_000_000))
            .expect("the same time is accepted");
        write
            .set_record_memo(id, "1行目\n2行目")
            .expect("the same memo is accepted");
        write
            .set_record_name(id, "記録の名前")
            .expect("the same name is accepted");
        write
            .set_record_tags(id, &["a".to_string(), "b".to_string()])
            .expect("the same tags are accepted");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .updated_at,
        time,
        "the same values do not touch the time"
    );

    // 原文の書き換えは、ここで足した欄を変えない。
    let rewritten = canonical(&changed(&text, "edited sword", "unfinished"));
    store
        .update_record_text(id, &rewritten)
        .expect("the text is rewritten");
    let edited = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(edited.text, rewritten, "the text is the edit");
    assert_eq!(edited.entry.player_ids, [Some(first), Some(second)]);
    assert_eq!(edited.entry.deck_version_ids, [Some(sword), Some(dragon)]);
    assert_eq!(edited.entry.match_kind, MatchKind::Ranked);
    assert_eq!(edited.entry.played_at, Some(1_700_000_000));
    assert_eq!(edited.entry.tags, ["a".to_string(), "b".to_string()]);
    assert_eq!(edited.entry.memo, "1行目\n2行目");
    assert_eq!(edited.entry.name, "記録の名前");

    // 欄は空に戻せる。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_player(id, Seat::First, None)
            .expect("the first player is cleared");
        write
            .set_record_player(id, Seat::Second, None)
            .expect("the second player is cleared");
        write
            .set_record_deck_version(id, Seat::First, None)
            .expect("the first deck is cleared");
        write
            .set_record_deck_version(id, Seat::Second, None)
            .expect("the second deck is cleared");
        write
            .set_record_match_kind(id, MatchKind::Unknown)
            .expect("the kind is cleared");
        write
            .set_record_played_at(id, None)
            .expect("the time is cleared");
        write.set_record_memo(id, "").expect("the memo is cleared");
        write.set_record_name(id, "").expect("the name is cleared");
        write
            .set_record_tags(id, &[])
            .expect("the tags are cleared");
        write.commit().expect("the write commits");
    }
    let cleared = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(cleared.entry.player_ids, [None, None]);
    assert_eq!(cleared.entry.deck_version_ids, [None, None]);
    assert_eq!(cleared.entry.match_kind, MatchKind::Unknown);
    assert_eq!(cleared.entry.played_at, None);
    assert!(cleared.entry.tags.is_empty(), "{:?}", cleared.entry.tags);
    assert_eq!(cleared.entry.memo, "");
    assert_eq!(cleared.entry.name, "");
    clean(&path);
}

/// 記録の名前を書き、読み、消せる。無い記録とごみ箱の記録は誤り。
/// 原文を書き換えても名前は残り、同じ値なら `updated_at` を変えない。
#[test]
fn a_record_name_round_trips_and_survives_a_text_edit() {
    let path = temp_store("record-name");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let id = insert(&mut store, &text);
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .name,
        "",
        "a saved record starts without a name"
    );

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(id, "付けた名前")
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    let named = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(named.entry.name, "付けた名前");
    assert_eq!(
        store.list_records().expect("the records are listed")[0].name,
        "付けた名前",
        "the list reads the name too"
    );
    let time = named.entry.updated_at;

    // 同じ値なら `updated_at` を変えない。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(id, "付けた名前")
            .expect("the same name is accepted");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .updated_at,
        time,
        "the same name does not touch the time"
    );

    // 原文を書き換えても名前は残る。
    let rewritten = canonical(&changed(&text, "edited sword", "unfinished"));
    store
        .update_record_text(id, &rewritten)
        .expect("the text is rewritten");
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .name,
        "付けた名前"
    );

    // 空にすると名前なしに戻る。
    {
        let mut write = store.write().expect("the write starts");
        write.set_record_name(id, "").expect("the name is cleared");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .name,
        ""
    );

    // 無い記録は断る。
    let mut write = store.write().expect("the write starts");
    let error = write
        .set_record_name(RecordId::new(999), "名前")
        .expect_err("the record does not exist");
    assert!(error.contains("no record 999"), "{error}");
    assert!(write.commit().is_err(), "a broken write did not commit");

    // ごみ箱の記録も断る。
    store.trash_record(id).expect("the record is trashed");
    let mut write = store.write().expect("the write starts");
    let error = write
        .set_record_name(id, "名前")
        .expect_err("the trashed record refuses a name");
    assert!(error.contains("trash"), "{error}");
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}

/// 記録の欄を1つ書き換える手続き。
type Change<'a> = dyn Fn(&mut StoreWrite<'_>) -> Result<(), String> + 'a;

/// どの欄も、値が変われば `updated_at` を直す。
#[test]
fn changing_any_field_touches_the_update_time() {
    let path = temp_store("record-fields-updated");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = deck_version(&mut store, "sword deck", Class::Sword);
    let id = insert(&mut store, &canonical(RECORD));
    let rewind = rusqlite::Connection::open(&path).expect("the database opens");
    let changes: [(&str, &Change<'_>); 7] = [
        ("player", &|write| {
            write.set_record_player(id, Seat::First, Some(PlayerId::SELF))
        }),
        ("deck version", &|write| {
            write.set_record_deck_version(id, Seat::First, Some(sword))
        }),
        ("match kind", &|write| {
            write.set_record_match_kind(id, MatchKind::Room)
        }),
        ("time", &|write| write.set_record_played_at(id, Some(5))),
        ("memo", &|write| write.set_record_memo(id, "memo")),
        ("name", &|write| write.set_record_name(id, "name")),
        ("tags", &|write| {
            write.set_record_tags(id, &["tag".to_string()])
        }),
    ];
    for (field, change) in changes {
        rewind
            .execute("UPDATE records SET updated_at = 1", [])
            .expect("the time is rewound");
        let mut write = store.write().expect("the write starts");
        change(&mut write).expect("the field is written");
        write.commit().expect("the write commits");
        let stored = store.record(id).expect("the record reads").expect("stored");
        assert!(stored.entry.updated_at > 1, "{field}");
    }
    drop(rewind);
    clean(&path);
}

/// 一覧の各記録は、自分のタグだけを持つ。
#[test]
fn the_listed_records_carry_their_own_tags() {
    let path = temp_store("record-tag-list");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &canonical(RECORD));
    let second = insert(&mut store, &canonical(&changed(RECORD, "second", "draw")));
    let third = insert(
        &mut store,
        &canonical(&changed(RECORD, "third", "first-wins")),
    );
    let set_tags = |store: &mut UserStore, id: RecordId, tags: &[&str]| {
        let tags: Vec<String> = tags.iter().map(std::string::ToString::to_string).collect();
        let mut write = store.write().expect("the write starts");
        write
            .set_record_tags(id, &tags)
            .expect("the tags are written");
        write.commit().expect("the write commits");
    };
    set_tags(&mut store, first, &["b", "a"]);
    set_tags(&mut store, third, &["c"]);

    let listed = store.list_records().expect("the records are listed");
    assert_eq!(listed.len(), 3);
    for entry in &listed {
        let expected: &[&str] = match entry.id {
            id if id == first => &["a", "b"],
            id if id == third => &["c"],
            _ => &[],
        };
        let expected: Vec<String> = expected
            .iter()
            .map(std::string::ToString::to_string)
            .collect();
        assert_eq!(entry.tags, expected, "{:?}", entry.id);
    }
    assert_eq!(listed[1].id, second);
    clean(&path);
}

/// 無い記録にはどの欄も書き込めず、その取引は確定しない。
#[test]
fn a_missing_record_refuses_every_field() {
    let path = temp_store("record-fields-missing");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = RecordId::new(999);
    let mut write = store.write().expect("the write starts");
    assert!(write.set_record_player(id, Seat::First, None).is_err());
    assert!(
        write
            .set_record_deck_version(id, Seat::First, None)
            .is_err()
    );
    assert!(write.set_record_match_kind(id, MatchKind::Unknown).is_err());
    assert!(write.set_record_played_at(id, None).is_err());
    assert!(write.set_record_memo(id, "memo").is_err());
    assert!(write.set_record_name(id, "name").is_err());
    assert!(write.set_record_tags(id, &[]).is_err());
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}

/// ごみ箱の記録にはどの欄も書き込めない。戻すと書き込める。
#[test]
fn a_trashed_record_refuses_every_field() {
    let path = temp_store("record-fields-trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &canonical(RECORD));
    store.trash_record(id).expect("the record is trashed");

    let refused = |result: Result<(), String>| {
        let error = result.expect_err("the trashed record refuses a write");
        assert!(error.contains("trash"), "{error}");
    };
    {
        let mut write = store.write().expect("the write starts");
        refused(write.set_record_player(id, Seat::First, None));
        refused(write.set_record_deck_version(id, Seat::First, None));
        refused(write.set_record_match_kind(id, MatchKind::Ranked));
        refused(write.set_record_played_at(id, Some(1)));
        refused(write.set_record_memo(id, "memo"));
        refused(write.set_record_name(id, "name"));
        refused(write.set_record_tags(id, &[]));
        assert!(write.commit().is_err(), "a broken write did not commit");
    }

    store.restore_record(id).expect("the record is restored");
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_memo(id, "戻した後")
            .expect("the restored record takes a memo");
        write.commit().expect("the write commits");
    }
    clean(&path);
}

/// 無いプレイヤーと無い版は断る。
#[test]
fn a_missing_player_or_deck_version_is_refused() {
    let path = temp_store("record-fields-missing-ids");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &canonical(RECORD));
    let mut write = store.write().expect("the write starts");
    let error = write
        .set_record_player(id, Seat::First, Some(PlayerId::new(999)))
        .expect_err("the player does not exist");
    assert!(error.contains("no player 999"), "{error}");
    let error = write
        .set_record_deck_version(id, Seat::First, Some(DeckVersionId::new(999)))
        .expect_err("the deck version does not exist");
    assert!(error.contains("no deck version 999"), "{error}");
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}

/// 原文の席のクラスと違うクラスのデッキの版は結べない。席のクラスが `?`・`!` なら結べる。
#[test]
fn a_deck_version_with_another_class_is_refused() {
    let path = temp_store("record-fields-class");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = deck_version(&mut store, "sword deck", Class::Sword);
    let dragon = deck_version(&mut store, "dragon deck", Class::Dragon);
    let id = insert(&mut store, &canonical(RECORD));
    {
        let mut write = store.write().expect("the write starts");
        let error = write
            .set_record_deck_version(id, Seat::First, Some(dragon))
            .expect_err("the first seat is sword");
        assert!(error.contains("class"), "{error}");
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(id, Seat::First, Some(sword))
            .expect("the first seat is sword");
        write
            .set_record_deck_version(id, Seat::Second, Some(dragon))
            .expect("the second seat is dragon");
        write.commit().expect("the write commits");
    }

    // 観測の記録の、クラスが `?` の席にはどのクラスの版も結べる。
    let observed = insert(&mut store, OBSERVED);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(observed, Seat::Second, Some(dragon))
            .expect("a hidden seat takes any class");
        write.commit().expect("the write commits");
    }
    clean(&path);
}

/// 結んだデッキの版と食い違うクラスへの原文の書き換えは断る。結びを外せば書き換えられる。
#[test]
fn a_text_rewrite_with_another_class_is_refused() {
    let path = temp_store("record-fields-text-class");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = deck_version(&mut store, "sword deck", Class::Sword);
    let id = insert(&mut store, &canonical(RECORD));
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(id, Seat::First, Some(sword))
            .expect("the first deck is bound");
        write.commit().expect("the write commits");
    }
    let conflict = canonical(&RECORD.replace("class:sword", "class:dragon"));
    let error = store
        .update_record_text(id, &conflict)
        .expect_err("the first seat is bound to a sword deck");
    assert!(error.contains("class"), "{error}");
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("the record is stored")
            .text,
        canonical(RECORD),
        "the refused edit leaves the text"
    );

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(id, Seat::First, None)
            .expect("the first deck is unbound");
        write.commit().expect("the write commits");
    }
    store
        .update_record_text(id, &conflict)
        .expect("the unbound record takes the edit");
    clean(&path);
}

/// 一覧は、対戦した時刻（無ければ入れた時刻）の新しい順。時刻が同じなら `id` の大きい順。
#[test]
fn the_list_is_newest_first_and_then_by_the_largest_id() {
    let path = temp_store("record-list-order");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = canonical(RECORD);
    let now: i64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a time after the epoch")
        .as_secs()
        .try_into()
        .expect("a time that fits in i64");
    // 入れた時刻だけを持つ記録（対戦した時刻は分からない）。
    let added = insert(&mut store, &text);
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    // 入れた時刻より新しい対戦した時刻を持つ記録を2つ、古い対戦した時刻を持つ記録を1つ。
    let mixed = insert(&mut store, &text);
    let times = [
        (first, Some(now + 10)),
        (second, Some(now + 10)),
        (mixed, Some(now - 1000)),
    ];
    for (id, played_at) in times {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_played_at(id, played_at)
            .expect("the time is written");
        write.commit().expect("the write commits");
    }

    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(
        listed,
        [second, first, added, mixed],
        "the played time sorts the list, then the added time, then the largest id"
    );

    // 対戦した時刻を消すと、入れた時刻の所に戻る。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_played_at(first, None)
            .expect("the time is cleared");
        write.commit().expect("the write commits");
    }
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(listed, [second, first, added, mixed]);
    clean(&path);
}
