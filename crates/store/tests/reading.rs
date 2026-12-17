//! 読み取り中に別の接続で書き込んでも、最初に読んだ時点のDBの状態を参照する。

use std::path::{Path, PathBuf};

use cardsim_core::Class;
use cardsim_loadout::{Environment, Format};
use cardsim_store::{NewDeck, RecordId, StoreRead, UserStore};

const RECORD: &str = r#"kamo 1 record full
format rotation environment:10.0
seat first player:"Alice" agent:human class:sword
seat second player:"Bob" agent:greedy class:dragon
viewpoint none
hand first:visible second:hidden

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
play hand:1 id:101
end

result unfinished
"#;

fn temp_store(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cardsim-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root.join("user").join("cardsim.db")
}

fn clean(path: &Path) {
    let root = path
        .parent()
        .and_then(Path::parent)
        .expect("the db is under the temporary root");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_read_transaction_sees_one_snapshot_and_writes_still_go_through() {
    let path = temp_store("reading-snapshot");
    let mut writer = UserStore::open(&path).expect("the writer opens");
    let reader = UserStore::open(&path).expect("the reader opens");

    let deck = {
        let mut write = writer.write().expect("the write starts");
        let deck = write
            .insert_deck(&NewDeck {
                name: "テストデッキ",
                class: Class::Sword,
                format: Format::rotation(Environment::new(10, 0)),
                cards: &[],
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
        deck
    };
    let record = {
        let mut write = writer.write().expect("the write starts");
        let record = write.insert_record(RECORD).expect("the record is inserted");
        write
            .set_record_tags(record, &["前".to_string()])
            .expect("the tag is written");
        write.commit().expect("the write commits");
        record
    };
    let (from, into) = {
        let mut write = writer.write().expect("the write starts");
        let from = write
            .insert_archetype(Class::Sword, "まとめ元")
            .expect("the source type is inserted");
        let into = write
            .insert_archetype(Class::Sword, "まとめ先")
            .expect("the target type is inserted");
        write.commit().expect("the write commits");
        (from, into)
    };
    // 一覧を読んだ後、別の接続から書き込む。
    let read: StoreRead<'_> = reader.read().expect("the read starts");
    let before = read.list_records().expect("the records are listed");
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].tags, ["前"]);

    let mut write = writer.write().expect("the write starts");
    write
        .merge_archetypes(from, into)
        .expect("the archetypes merge");
    write.commit().expect("the write commits");
    writer.trash_deck(deck).expect("the deck is trashed");
    let mut write = writer.write().expect("the write starts");
    write
        .set_record_tags(record, &["後".to_string()])
        .expect("the tag is changed");
    write.commit().expect("the write commits");

    // 同じトランザクションでは、どの表も書き込み前の状態を返す。
    let archetypes = read.archetypes().expect("the archetypes read");
    assert_eq!(archetypes.len(), 2);
    assert!(archetypes.iter().any(|row| row.id == from));
    assert!(archetypes.iter().any(|row| row.id == into));
    assert_eq!(
        read.list_decks().expect("the decks are listed")[0].id,
        deck,
        "the deck is not in the trash in the old snapshot"
    );
    assert_eq!(
        read.record(RecordId::new(before[0].id.raw()))
            .expect("the record reads")
            .expect("stored")
            .entry
            .tags,
        ["前"]
    );
    assert_eq!(before[0].id, record);
    assert_eq!(
        read.record(record)
            .expect("the record reads")
            .expect("stored")
            .entry
            .tags,
        ["前"]
    );

    drop(read);

    // 次のトランザクションでは、書き込み後の状態を参照する。
    let next = reader.read().expect("the next read starts");
    let archetypes = next.archetypes().expect("the archetypes read");
    assert_eq!(archetypes.len(), 1);
    assert_eq!(archetypes[0].id, into);
    assert!(
        next.list_decks().expect("the decks are listed").is_empty(),
        "the trashed deck is gone from the live list"
    );
    assert_eq!(
        next.trashed_decks()
            .expect("the trash lists")
            .iter()
            .map(|deck| deck.id)
            .collect::<Vec<_>>(),
        [deck]
    );
    assert_eq!(
        next.list_records().expect("the records are listed")[0].tags,
        ["後"]
    );
    drop(next);
    drop(reader);
    drop(writer);
    clean(&path);
}
