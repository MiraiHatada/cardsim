//! デッキを最後に使った時刻。記録の各席に紐づくデッキの版を基に集計する。

use std::path::{Path, PathBuf};

use cardsim_core::{CardId, Class, Seat};
use cardsim_loadout::{DeckList, Environment, Format};
use cardsim_store::{DeckId, DeckSave, DeckVersionId, NewDeck, RecordId, UserStore};

const RECORD: &str = r#"kamo 1 record full
format rotation environment:10.0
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

fn format() -> Format {
    Format::rotation(Environment::new(10, 0))
}

/// デッキを登録し、デッキIDと初版のIDを返す。
fn insert_deck(store: &mut UserStore, name: &str, class: Class) -> (DeckId, DeckVersionId) {
    let mut write = store.write().expect("the write starts");
    let id = write
        .insert_deck(&NewDeck {
            name,
            class,
            format: format(),
            cards: &[],
        })
        .expect("the deck is inserted");
    write.commit().expect("the write commits");
    let version = store
        .deck(id)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    (id, version)
}

/// カードを足して、デッキの新しい版を作る。
fn new_version(store: &mut UserStore, deck: DeckId, class: Class) -> DeckVersionId {
    let mut write = store.write().expect("the write starts");
    let saved = write
        .save_deck(
            deck,
            &DeckList::from_entries(class, [(CardId::new(9001), 1)]),
            format(),
        )
        .expect("a new version saves");
    write.commit().expect("the write commits");
    match saved {
        DeckSave::Saved(version) => version,
        DeckSave::Unchanged(_) => panic!("the cards differ so a version is made"),
    }
}

/// `played_at` に対戦し、`seat` の席に `version` を使った記録を足す。
fn insert_record(
    store: &mut UserStore,
    seat: Seat,
    version: DeckVersionId,
    played_at: i64,
) -> RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(RECORD).expect("the record is inserted");
    write
        .set_record_deck_version(id, seat, Some(version))
        .expect("the deck is linked");
    write
        .set_record_played_at(id, Some(played_at))
        .expect("the time is set");
    write.commit().expect("the write commits");
    id
}

/// 同じデッキの異なる版をまとめ、最も新しい対戦日時を返す。
/// ごみ箱の記録は数えず、記録の無いデッキは表に入らない。
#[test]
fn the_last_use_merges_versions_and_skips_trashed_records() {
    let path = temp_store("last-played");
    let mut store = UserStore::open(&path).expect("the store opens");
    let (sword, sword_first) = insert_deck(&mut store, "sword", Class::Sword);
    let sword_second = new_version(&mut store, sword, Class::Sword);
    let (dragon, dragon_first) = insert_deck(&mut store, "dragon", Class::Dragon);
    let _unused = insert_deck(&mut store, "unused", Class::Sword);

    insert_record(&mut store, Seat::First, sword_second, 300);
    insert_record(&mut store, Seat::First, sword_first, 100);
    insert_record(&mut store, Seat::Second, dragon_first, 200);
    let trashed = insert_record(&mut store, Seat::Second, dragon_first, 500);
    let mut write = store.write().expect("the write starts");
    write.trash_record(trashed).expect("the record is trashed");
    write.commit().expect("the write commits");

    let last = store.deck_last_played().expect("the uses read");
    assert_eq!(
        last.into_iter().collect::<Vec<_>>(),
        [(sword, 300), (dragon, 200)]
    );
    clean(&path);
}
