//! 版を増やさない編集、デッキの複製とごみ箱への出し入れ。

mod common;

use std::path::Path;

use cardsim_app::{
    CardEntry, CardId, Class, DeckId, NewDeck, StoredDeck, UserStore, add_deck_tag, duplicate_deck,
    remove_deck_tag, rename_deck, restore_decks, set_deck_memo, trash_decks,
};

use common::{FIRST_SWORD, temp_db};

/// `names` の名前ごとに、カード1枚だけのロイヤルのデッキを保存する。
fn store_with(name: &str, names: &[&str]) -> (std::path::PathBuf, Vec<DeckId>) {
    let db = temp_db(name);
    let cards = common::test_cards();
    let mut store = UserStore::open(&db).expect("the store opens");
    let mut write = store.write().expect("a transaction");
    let ids = names
        .iter()
        .map(|name| {
            write
                .insert_deck(&NewDeck {
                    name,
                    class: Class::Sword,
                    format: cards.format(),
                    cards: &[CardEntry {
                        id: FIRST_SWORD,
                        count: 1,
                    }],
                })
                .expect("inserted")
        })
        .collect();
    write.commit().expect("committed");
    (db, ids)
}

fn deck(db: &Path, id: DeckId) -> StoredDeck {
    UserStore::open(db)
        .expect("the store opens")
        .deck(id)
        .expect("read")
        .expect("the deck")
}

fn tags(db: &Path, id: DeckId) -> Vec<String> {
    deck(db, id).tags
}

#[test]
fn the_name_and_the_memo_are_written_without_a_new_version() {
    let (db, ids) = store_with("deck-edit-name", &["before"]);
    let version = deck(&db, ids[0]).version_id;
    rename_deck(&db, ids[0], " after ").expect("renamed");
    set_deck_memo(&db, ids[0], "line 1\nline 2").expect("the memo");
    let stored = deck(&db, ids[0]);
    assert_eq!(stored.name(), "after");
    assert_eq!(stored.memo, "line 1\nline 2");
    assert_eq!(stored.version_id, version);
    assert!(rename_deck(&db, ids[0], "  ").is_err());
    assert_eq!(deck(&db, ids[0]).name(), "after");
}

#[test]
fn a_tag_is_added_and_removed_for_one_or_many_decks() {
    let (db, ids) = store_with("deck-edit-tags", &["a", "b"]);
    add_deck_tag(&db, &ids[..1], "#試す").expect("tagged");
    add_deck_tag(&db, &ids, "試す").expect("tagged");
    add_deck_tag(&db, &ids, "強い").expect("tagged");
    assert_eq!(tags(&db, ids[0]), ["強い", "試す"]);
    assert_eq!(tags(&db, ids[1]), ["強い", "試す"]);
    remove_deck_tag(&db, &ids, " #試す ").expect("removed");
    assert_eq!(tags(&db, ids[0]), ["強い"]);
    assert_eq!(tags(&db, ids[1]), ["強い"]);
    remove_deck_tag(&db, &ids[1..], "強い").expect("removed");
    assert_eq!(tags(&db, ids[0]), ["強い"]);
    assert!(tags(&db, ids[1]).is_empty());
    assert!(add_deck_tag(&db, &ids, "#").is_err());
}

#[test]
fn a_failure_in_the_middle_changes_no_deck() {
    let (db, ids) = store_with("deck-edit-atomic", &["a", "b"]);
    add_deck_tag(&db, &ids, "元").expect("tagged");
    trash_decks(&db, &ids[1..]).expect("trashed");
    let missing = DeckId::new(999);
    for targets in [[ids[0], ids[1]], [ids[0], missing]] {
        assert!(add_deck_tag(&db, &targets, "新").is_err(), "{targets:?}");
        assert!(remove_deck_tag(&db, &targets, "元").is_err(), "{targets:?}");
        assert_eq!(tags(&db, ids[0]), ["元"], "{targets:?}");
        assert_eq!(tags(&db, ids[1]), ["元"], "{targets:?}");
    }
    // ごみ箱の内外のデッキを一緒に指定すると、入れる操作も戻す操作も全件取り消す。
    assert!(trash_decks(&db, &ids).is_err());
    assert!(restore_decks(&db, &[ids[1], ids[0]]).is_err());
    let store = UserStore::open(&db).expect("the store opens");
    assert_eq!(store.list_decks().expect("listed")[0].id, ids[0]);
    assert_eq!(store.trashed_decks().expect("listed")[0].id, ids[1]);
}

#[test]
fn a_deck_is_duplicated_trashed_and_restored() {
    let (db, ids) = store_with("deck-edit-trash", &["a", "b"]);
    add_deck_tag(&db, &ids[..1], "試す").expect("tagged");
    set_deck_memo(&db, ids[0], "memo").expect("the memo");
    let copy = duplicate_deck(&db, ids[0], "a のコピー").expect("duplicated");
    let stored = deck(&db, copy);
    assert_eq!(stored.name(), "a のコピー");
    assert_eq!(stored.tags, ["試す"]);
    assert_eq!(stored.memo, "memo");
    assert_eq!(
        stored.file.deck.cards[0].value,
        CardEntry {
            id: CardId::new(101),
            count: 1
        }
    );
    trash_decks(&db, &[ids[0], copy]).expect("trashed");
    let store = UserStore::open(&db).expect("the store opens");
    assert_eq!(store.list_decks().expect("listed").len(), 1);
    assert_eq!(store.trashed_decks().expect("listed").len(), 2);
    restore_decks(&db, &[ids[0], copy]).expect("restored");
    assert_eq!(store.list_decks().expect("listed").len(), 3);
}

#[test]
fn a_missing_database_is_not_created() {
    let db = temp_db("deck-edit-missing");
    assert!(rename_deck(&db, DeckId::new(1), "x").is_err());
    assert!(!db.exists());
}
