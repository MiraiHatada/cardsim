//! 記録の表：原文・検索の欄・書き換え・ごみ箱・仮定のシート。
//!
//! 原文は自作のカードのIDと名前で書いた正規形の `.kamo` を使う。カードIDテーブルは読まない。

use std::path::{Path, PathBuf};

use cardsim_kamo::{
    Hash, Origin, RecordKind, ResultValue, SeatClass, Viewpoint, parse_record, record_hash,
    write_record,
};
use cardsim_loadout::{FormatKind, LimitId};
use cardsim_store::{RecordId, UserStore};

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

/// 原文を読んで書き直した正規形。
fn canonical(text: &str) -> String {
    write_record(&parse_record(text).expect("the record reads"))
}

/// 記録を1件入れてIDを返す。
fn insert(store: &mut UserStore, text: &str) -> RecordId {
    store.insert_record(text).expect("the record is inserted")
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

/// `from` の行を持つ記録は、分岐元のハッシュと手数を検索の欄に書く。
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
    assert!(store.insert_record("not a record\n").is_err());
    // 旧い形の `format` の行（`environment:<弾> revision:<リビジョン>`）。
    let not_canonical = RECORD.replace(
        "format rotation environment:10.0",
        "format rotation revision:0 environment:10",
    );
    let error = store
        .insert_record(&not_canonical)
        .expect_err("the record is not canonical");
    assert!(
        error.contains("environment:<card set>.<revision>"),
        "{error}"
    );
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
    assert_eq!(listed, [first, second]);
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
    let text = r#"kamo 1 record observed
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
    let id = insert(&mut store, text);
    let entry = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry;
    assert_eq!(entry.seats[0].class, SeatClass::Unread);
    assert_eq!(entry.seats[1].class, SeatClass::Hidden);
    clean(&path);
}
