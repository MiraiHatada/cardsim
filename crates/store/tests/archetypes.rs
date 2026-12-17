//! デッキのアーキタイプと細分の管理、記録の席とデッキの版への付与。

use std::path::{Path, PathBuf};

use cardsim_core::{Class, Seat};
use cardsim_loadout::{DeckList, Environment, Format};
use cardsim_store::{
    ArchetypeId, DeckArchetype, DeckSave, DeckVersionId, NewDeck, SeatArchetype, UserStore,
    VariantId,
};
use rusqlite::Connection;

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

const OBSERVED: &str = r#"kamo 1 record observed
format rotation environment:10.0
seat first player:"Alice" agent:human class:!
seat second player:"Bob" agent:human class:?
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

fn insert_record(store: &mut UserStore, text: &str) -> cardsim_store::RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(text).expect("the record is inserted");
    write.commit().expect("the write commits");
    id
}

fn insert_archetype(store: &mut UserStore, class: Class, name: &str) -> ArchetypeId {
    let mut write = store.write().expect("the write starts");
    let id = write
        .insert_archetype(class, name)
        .expect("the archetype is inserted");
    write.commit().expect("the write commits");
    id
}

fn insert_variant(store: &mut UserStore, archetype: ArchetypeId, name: &str) -> VariantId {
    let mut write = store.write().expect("the write starts");
    let id = write
        .insert_archetype_variant(archetype, name)
        .expect("the variant is inserted");
    write.commit().expect("the write commits");
    id
}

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
    store
        .deck(id)
        .expect("the deck reads")
        .expect("stored")
        .version_id
}

fn save_changed(store: &mut UserStore, version: DeckVersionId) -> DeckVersionId {
    let deck = store
        .deck_version(version)
        .expect("the version reads")
        .expect("stored");
    let class = store
        .deck(deck.deck_id)
        .expect("the deck reads")
        .expect("stored")
        .file
        .class();
    let mut write = store.write().expect("the write starts");
    let saved = write
        .save_deck(
            deck.deck_id,
            &DeckList::from_entries(class, [(cardsim_core::CardId::new(9001), 1)]),
            Format::rotation(Environment::new(10, 0)),
        )
        .expect("a new version saves");
    write.commit().expect("the write commits");
    match saved {
        DeckSave::Saved(version) => version,
        DeckSave::Unchanged(_) => panic!("the cards differ so a version is made"),
    }
}

/// 先攻と後攻に異なる状態を書き、未確認・自動・人の指定と細分を読み戻す。同じ状態を書いても `updated_at` は変わらない。
#[test]
fn the_three_seat_states_and_variants_round_trip() {
    let path = temp_store("seat-states");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = insert_archetype(&mut store, Class::Sword, "剣の型");
    let sword_variant = insert_variant(&mut store, sword, "剣の細分");
    let dragon = insert_archetype(&mut store, Class::Dragon, "竜の型");
    let id = insert_record(&mut store, RECORD);

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: sword,
                        variant: Some(sword_variant),
                    }),
                },
            )
            .expect("the first seat takes a user type and variant");
        write
            .set_record_archetype(id, Seat::Second, SeatArchetype::User { chosen: None })
            .expect("the second seat is unknown");
        write.commit().expect("the write commits");
    }
    let stored = store.record(id).expect("the record reads").expect("stored");
    assert_eq!(
        stored.entry.seat_archetypes,
        [
            SeatArchetype::User {
                chosen: Some(DeckArchetype {
                    archetype: sword,
                    variant: Some(sword_variant),
                }),
            },
            SeatArchetype::User { chosen: None },
        ]
    );

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::Auto {
                    archetype: sword,
                    variant: None,
                },
            )
            .expect("the first seat is auto");
        write
            .set_record_archetype(id, Seat::Second, SeatArchetype::None)
            .expect("the second seat is unconfirmed");
        write.commit().expect("the write commits");
    }
    let stored = store.record(id).expect("the record reads").expect("stored");
    assert_eq!(
        stored.entry.seat_archetypes,
        [
            SeatArchetype::Auto {
                archetype: sword,
                variant: None,
            },
            SeatArchetype::None,
        ]
    );
    let time = stored.entry.updated_at;
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_archetype(id, Seat::Second, SeatArchetype::None)
            .expect("the same state is accepted");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        store
            .record(id)
            .expect("the record reads")
            .expect("stored")
            .entry
            .updated_at,
        time,
        "the same state does not touch the time"
    );

    // アーキタイプは席のクラスと合わなければならない。
    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: dragon,
                        variant: None,
                    }),
                },
            )
            .is_err()
    );
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}

/// 表に合わない席の状態の組は、読むときにエラーにする。
#[test]
fn a_seat_state_that_does_not_fit_the_table_fails_to_read() {
    let path = temp_store("bad-seat-state");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = insert_archetype(&mut store, Class::Sword, "剣の型");
    let dragon = insert_archetype(&mut store, Class::Dragon, "竜の型");
    let dragon_variant = insert_variant(&mut store, dragon, "竜の細分");
    let id = insert_record(&mut store, RECORD);
    let connection = Connection::open(&path).expect("the database opens");
    connection
        .execute_batch("PRAGMA foreign_keys = OFF")
        .expect("foreign keys are off for the corrupt rows");
    let corrupt = |sql: &str| {
        connection.execute(sql, []).expect("the row is corrupted");
    };
    let reset = || {
        connection
            .execute(
                "UPDATE records SET first_archetype_id = NULL, first_variant_id = NULL, \
                 first_archetype_source = 'none' WHERE id = 1",
                [],
            )
            .expect("the row is reset");
    };

    corrupt(&format!(
        "UPDATE records SET first_archetype_source = 'none', first_archetype_id = {} WHERE id = 1",
        sword.raw()
    ));
    assert!(
        store
            .record(id)
            .expect_err("none with a type is an error")
            .contains("unconfirmed")
    );
    reset();

    corrupt(
        "UPDATE records SET first_archetype_source = 'auto', first_archetype_id = NULL WHERE id = 1",
    );
    assert!(
        store
            .record(id)
            .expect_err("auto without a type is an error")
            .contains("auto")
    );
    reset();

    corrupt(&format!(
        "UPDATE records SET first_archetype_source = 'user', first_archetype_id = {}, \
         first_variant_id = {} WHERE id = 1",
        sword.raw(),
        dragon_variant.raw()
    ));
    assert!(
        store
            .record(id)
            .expect_err("a variant of another type is an error")
            .contains("belongs to")
    );
    reset();

    corrupt(
        "UPDATE records SET first_archetype_source = 'user', first_archetype_id = NULL, \
         first_variant_id = 99 WHERE id = 1",
    );
    assert!(
        store
            .record(id)
            .expect_err("a variant without a type is an error")
            .contains("without a type")
    );
    reset();

    corrupt("UPDATE records SET first_archetype_source = 'later' WHERE id = 1");
    assert!(
        store
            .record(id)
            .expect_err("an unknown source is an error")
            .contains("unknown archetype source")
    );
    reset();
    drop(connection);
    clean(&path);
}

/// 無い記録・ごみ箱の記録・無いアーキタイプ・別のアーキタイプの細分は断る。
#[test]
fn setting_a_seat_archetype_refuses_missing_and_mismatched_rows() {
    let path = temp_store("seat-refuses");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = insert_archetype(&mut store, Class::Sword, "剣の型");
    let other = insert_archetype(&mut store, Class::Sword, "別の剣の型");
    let other_variant = insert_variant(&mut store, other, "別の細分");
    let id = insert_record(&mut store, RECORD);

    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .set_record_archetype(
                cardsim_store::RecordId::new(999),
                Seat::First,
                SeatArchetype::None,
            )
            .is_err()
    );
    assert!(
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: ArchetypeId::new(999),
                        variant: None,
                    }),
                },
            )
            .is_err()
    );
    assert!(
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: sword,
                        variant: Some(other_variant),
                    }),
                },
            )
            .is_err()
    );
    assert!(write.commit().is_err(), "a broken write did not commit");

    store.trash_record(id).expect("the record is trashed");
    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .set_record_archetype(id, Seat::First, SeatArchetype::None)
            .expect_err("a trashed record refuses")
            .contains("trash")
    );
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}

/// 原文のクラス・結んだデッキの版のクラス・席のアーキタイプのクラスは、分かっているものがすべて一致する。
#[test]
fn class_mismatches_are_refused_from_type_version_and_text() {
    let path = temp_store("class-check");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = insert_archetype(&mut store, Class::Sword, "剣の型");
    let dragon = insert_archetype(&mut store, Class::Dragon, "竜の型");
    let sword_version = deck_version(&mut store, "剣のデッキ", Class::Sword);
    let dragon_version = deck_version(&mut store, "竜のデッキ", Class::Dragon);
    let id = insert_record(&mut store, RECORD);

    // アーキタイプを書くとき：原文がロイヤルなのにドラゴンのアーキタイプ。
    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: dragon,
                        variant: None,
                    }),
                },
            )
            .expect_err("the class differs")
            .contains("class")
    );
    assert!(write.commit().is_err(), "a broken write did not commit");

    // 原文のクラスを書き換えるとき：席にロイヤルのアーキタイプを書いてある。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: sword,
                        variant: None,
                    }),
                },
            )
            .expect("the class matches");
        write.commit().expect("the write commits");
    }
    let conflict = RECORD.replace("class:sword", "class:dragon");
    assert!(
        store
            .update_record_text(id, &conflict)
            .expect_err("the text class differs from the seat type")
            .contains("class")
    );

    // 版を結ぶとき：席のアーキタイプがロイヤルなのにドラゴンの版。
    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .set_record_deck_version(id, Seat::First, Some(dragon_version))
            .expect_err("the deck class differs from the seat type")
            .contains("class")
    );
    assert!(write.commit().is_err(), "a broken write did not commit");

    // 原文のクラスが `?` の席でも、アーキタイプと版のクラスが食い違えば断る。
    let observed = insert_record(&mut store, OBSERVED);
    let mut write = store.write().expect("the write starts");
    write
        .set_record_archetype(
            observed,
            Seat::Second,
            SeatArchetype::User {
                chosen: Some(DeckArchetype {
                    archetype: dragon,
                    variant: None,
                }),
            },
        )
        .expect("a hidden seat takes any single class");
    assert!(
        write
            .set_record_deck_version(observed, Seat::Second, Some(sword_version))
            .expect_err("the hidden seat's type and version differ")
            .contains("class")
    );
    assert!(write.commit().is_err(), "a broken write did not commit");

    let mut write = store.write().expect("the write starts");
    write
        .set_record_deck_version(observed, Seat::Second, Some(dragon_version))
        .expect("the hidden seat's type and version agree");
    write.commit().expect("the write commits");
    let mut write = store.write().expect("the write starts");
    assert!(
        write
            .set_record_archetype(
                observed,
                Seat::Second,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: sword,
                        variant: None,
                    }),
                },
            )
            .expect_err("the new type differs from the bound version")
            .contains("class")
    );
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}

/// 保存・復元・複製で作る版は、元の版のアーキタイプを引き継ぐ。アーキタイプだけを変えても版は増えない。別のクラスのアーキタイプは断る。
#[test]
fn saved_restored_and_duplicated_versions_inherit_the_type() {
    let path = temp_store("inherit");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword_a = insert_archetype(&mut store, Class::Sword, "型A");
    let sword_b = insert_archetype(&mut store, Class::Sword, "型B");
    let dragon = insert_archetype(&mut store, Class::Dragon, "竜の型");
    let variant_a = insert_variant(&mut store, sword_a, "細分A");
    let v1 = deck_version(&mut store, "デッキ", Class::Sword);

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_versions_archetype(
                &[v1],
                Some(DeckArchetype {
                    archetype: sword_a,
                    variant: Some(variant_a),
                }),
            )
            .expect("the type is set");
        write.commit().expect("the write commits");
    }
    {
        let mut write = store.write().expect("the write starts");
        assert!(
            write
                .set_deck_versions_archetype(
                    &[v1],
                    Some(DeckArchetype {
                        archetype: dragon,
                        variant: None,
                    }),
                )
                .expect_err("another class is refused")
                .contains("class")
        );
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    let v2 = save_changed(&mut store, v1);
    assert_eq!(
        store
            .deck_version(v2)
            .expect("the version reads")
            .expect("stored")
            .archetype,
        Some(DeckArchetype {
            archetype: sword_a,
            variant: Some(variant_a),
        }),
        "saving inherits the latest version's type"
    );

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_versions_archetype(
                &[v2],
                Some(DeckArchetype {
                    archetype: sword_b,
                    variant: None,
                }),
            )
            .expect("the type is replaced");
        write.commit().expect("the write commits");
    }
    let deck_id = store
        .deck_version(v1)
        .expect("the version reads")
        .expect("stored")
        .deck_id;
    assert_eq!(
        store
            .deck_versions(deck_id)
            .expect("the versions are listed")
            .len(),
        2,
        "changing only the type makes no version"
    );

    let restored = {
        let mut write = store.write().expect("the write starts");
        let saved = write
            .restore_deck_version(v1)
            .expect("the old version restores");
        write.commit().expect("the write commits");
        match saved {
            DeckSave::Saved(version) => version,
            DeckSave::Unchanged(_) => panic!("the cards differ so a version is made"),
        }
    };
    assert_eq!(
        store
            .deck_version(restored)
            .expect("the version reads")
            .expect("stored")
            .archetype,
        Some(DeckArchetype {
            archetype: sword_a,
            variant: Some(variant_a),
        }),
        "restoring inherits the source version's type"
    );

    let copy = {
        let mut write = store.write().expect("the write starts");
        let copy = write
            .duplicate_deck(deck_id, "写し")
            .expect("the deck duplicates");
        write.commit().expect("the write commits");
        copy
    };
    let copied = store.deck(copy).expect("the copy reads").expect("stored");
    assert_eq!(
        copied.archetype,
        Some(DeckArchetype {
            archetype: sword_a,
            variant: Some(variant_a),
        }),
        "duplicating copies the latest version's type"
    );
    // 外すと版のアーキタイプは空になる。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_versions_archetype(&[v1, v2, restored], None)
            .expect("the types are removed");
        write.commit().expect("the write commits");
    }
    for version in [v1, v2, restored] {
        assert_eq!(
            store
                .deck_version(version)
                .expect("the version reads")
                .expect("stored")
                .archetype,
            None
        );
    }
    // 戻す版と最新の版でカードと形式が同じなら、版を作らず最新の版のアーキタイプも変えない。
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_deck_versions_archetype(
                &[v1],
                Some(DeckArchetype {
                    archetype: sword_b,
                    variant: None,
                }),
            )
            .expect("the type is set");
        assert_eq!(
            write
                .restore_deck_version(v1)
                .expect("the version restores"),
            DeckSave::Unchanged(restored)
        );
        write.commit().expect("the write commits");
    }
    assert_eq!(
        store
            .deck_version(restored)
            .expect("the version reads")
            .expect("stored")
            .archetype,
        None,
        "the latest version keeps its own type"
    );
    clean(&path);
}

/// アーキタイプをまとめると、記録とデッキの版の参照先が移り、同名の細分は統合される。ごみ箱の記録と版も対象。
/// 席のアーキタイプの出どころは変わらず、まとめ先の属性だけが残る。
#[test]
fn merging_archetypes_moves_references_and_merges_variants() {
    let path = temp_store("merge");
    let mut store = UserStore::open(&path).expect("the store opens");
    let from = insert_archetype(&mut store, Class::Abyss, "古い型");
    let into = insert_archetype(&mut store, Class::Abyss, "新しい型");
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_archetype_attributes(from, &["古い属性".to_string()])
            .expect("the from attributes are set");
        write
            .set_archetype_attributes(into, &["残る属性".to_string()])
            .expect("the into attributes are set");
        write.commit().expect("the write commits");
    }
    let shared_from = insert_variant(&mut store, from, "共通の細分");
    let only_from = insert_variant(&mut store, from, "移る細分");
    let shared_into = insert_variant(&mut store, into, "共通の細分");

    let abyss_record = RECORD
        .replace("class:sword", "class:abyss")
        .replace("class:dragon", "class:abyss");
    let live = insert_record(&mut store, &abyss_record);
    let trashed = insert_record(&mut store, &abyss_record);
    let deck = {
        let mut write = store.write().expect("the write starts");
        let deck = write
            .insert_deck(&NewDeck {
                name: "アビスのデッキ",
                class: Class::Abyss,
                format: Format::rotation(Environment::new(10, 0)),
                cards: &[],
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
        deck
    };
    let version = store
        .deck(deck)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_archetype(
                live,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: from,
                        variant: Some(only_from),
                    }),
                },
            )
            .expect("the live record takes from");
        write
            .set_record_archetype(
                trashed,
                Seat::Second,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: from,
                        variant: Some(shared_from),
                    }),
                },
            )
            .expect("the trashed record takes from");
        write
            .set_deck_versions_archetype(
                &[version],
                Some(DeckArchetype {
                    archetype: from,
                    variant: Some(only_from),
                }),
            )
            .expect("the deck version takes from");
        write.commit().expect("the write commits");
    }
    store.trash_record(trashed).expect("the record is trashed");

    {
        let mut write = store.write().expect("the write starts");
        write.merge_archetypes(from, into).expect("the types merge");
        write.commit().expect("the write commits");
    }

    let rows = store.archetypes().expect("the archetypes read");
    assert!(
        rows.iter().all(|row| row.id != from),
        "the from row is gone"
    );
    let merged = rows
        .iter()
        .find(|row| row.id == into)
        .expect("the into row stays");
    assert_eq!(merged.attributes, ["残る属性".to_string()]);
    let variant_names: Vec<&str> = merged
        .variants
        .iter()
        .map(|variant| variant.name.as_str())
        .collect();
    assert_eq!(
        variant_names.len(),
        2,
        "the shared variant is collapsed and the other is moved: {variant_names:?}"
    );
    assert!(variant_names.contains(&"共通の細分"));
    assert!(variant_names.contains(&"移る細分"));
    assert_eq!(
        variant_names
            .iter()
            .filter(|name| **name == "共通の細分")
            .count(),
        1,
        "only one shared variant remains"
    );

    let live_entry = store
        .record(live)
        .expect("the record reads")
        .expect("stored")
        .entry;
    let SeatArchetype::User {
        chosen:
            Some(DeckArchetype {
                archetype,
                variant: moved_variant,
            }),
    } = live_entry.seat_archetypes[0]
    else {
        panic!("the live record stays a user type");
    };
    assert_eq!(archetype, into);
    let moved_variant = moved_variant.expect("the variant moved");
    assert!(
        merged
            .variants
            .iter()
            .any(|v| v.id == moved_variant && v.name == "移る細分")
    );

    let trashed_entry = store
        .record(trashed)
        .expect("the trashed record reads")
        .expect("stored")
        .entry;
    let SeatArchetype::User {
        chosen: Some(DeckArchetype { archetype, variant }),
    } = trashed_entry.seat_archetypes[1]
    else {
        panic!("the trashed record stays a user type");
    };
    assert_eq!(archetype, into);
    assert_eq!(
        variant,
        Some(shared_into),
        "the trashed record's variant joins the existing same-name variant"
    );
    let version_archetype = store
        .deck_version(version)
        .expect("the version reads")
        .expect("stored")
        .archetype
        .expect("the version has a type");
    assert_eq!(version_archetype.archetype, into);
    assert_eq!(version_archetype.variant, Some(moved_variant));

    // 組み込みのアーキタイプはまとめ元にできない。別のクラスのアーキタイプへまとめることもできない。
    let builtin = {
        let mut write = store.write().expect("the write starts");
        let id = write
            .ensure_builtin_archetype("aggro-abyss", Class::Abyss)
            .expect("the builtin row is made");
        write.commit().expect("the write commits");
        id
    };
    let sword = insert_archetype(&mut store, Class::Sword, "剣の型");
    {
        let mut write = store.write().expect("the write starts");
        assert!(write.merge_archetypes(builtin, into).is_err());
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        assert!(write.merge_archetypes(into, sword).is_err());
        assert!(write.commit().is_err(), "a broken write did not commit");
    }

    // 同じアーキタイプの細分どうしだけをまとめられる。
    let other_variant = insert_variant(&mut store, sword, "別の細分");
    {
        let mut write = store.write().expect("the write starts");
        assert!(
            write
                .merge_archetype_variants(other_variant, moved_variant)
                .is_err()
        );
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        write
            .merge_archetype_variants(moved_variant, shared_into)
            .expect("variants of the same type merge");
        write.commit().expect("the write commits");
    }
    let live_entry = store
        .record(live)
        .expect("the record reads")
        .expect("stored")
        .entry;
    assert_eq!(
        live_entry.seat_archetypes[0],
        SeatArchetype::User {
            chosen: Some(DeckArchetype {
                archetype: into,
                variant: Some(shared_into),
            }),
        }
    );
    clean(&path);
}

/// 記録やデッキの版が指すアーキタイプと細分は削除できない。ごみ箱の参照も含む。組み込みのアーキタイプは未使用でも削除できない。
#[test]
fn deleting_archetypes_and_variants_counts_live_trashed_and_deck_references() {
    let path = temp_store("delete");
    let mut store = UserStore::open(&path).expect("the store opens");
    let builtin = {
        let mut write = store.write().expect("the write starts");
        let id = write
            .ensure_builtin_archetype("aggro-abyss", Class::Abyss)
            .expect("the builtin row is made");
        write.commit().expect("the write commits");
        id
    };
    let unused = insert_archetype(&mut store, Class::Sword, "使わない型");
    let unused_variant = insert_variant(&mut store, unused, "使わない細分");
    {
        let mut write = store.write().expect("the write starts");
        assert!(write.delete_archetype(builtin).is_err());
        assert!(write.commit().is_err(), "a broken write did not commit");
    }
    {
        let mut write = store.write().expect("the write starts");
        write
            .delete_archetype_variant(unused_variant)
            .expect("an unreferenced variant is deleted");
        write
            .delete_archetype(unused)
            .expect("an unreferenced type is deleted");
        write.commit().expect("the write commits");
    }

    let from = insert_archetype(&mut store, Class::Sword, "参照される型");
    let variant = insert_variant(&mut store, from, "参照される細分");
    let id = insert_record(&mut store, RECORD);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_archetype(
                id,
                Seat::First,
                SeatArchetype::User {
                    chosen: Some(DeckArchetype {
                        archetype: from,
                        variant: Some(variant),
                    }),
                },
            )
            .expect("the record takes the type");
        write.commit().expect("the write commits");
    }
    let mut write = store.write().expect("the write starts");
    assert!(write.delete_archetype(from).is_err());
    assert!(write.delete_archetype_variant(variant).is_err());
    assert!(write.commit().is_err(), "a broken write did not commit");

    store.trash_record(id).expect("the record is trashed");
    let mut write = store.write().expect("the write starts");
    assert!(
        write.delete_archetype(from).is_err(),
        "a trashed record still references the type"
    );
    assert!(
        write.delete_archetype_variant(variant).is_err(),
        "a trashed record still references the variant"
    );
    assert!(write.commit().is_err(), "a broken write did not commit");

    // デッキの版の参照も数える。
    let version = deck_version(&mut store, "剣のデッキ", Class::Sword);
    let second = insert_archetype(&mut store, Class::Sword, "版に付く型");
    let mut write = store.write().expect("the write starts");
    write
        .set_deck_versions_archetype(
            &[version],
            Some(DeckArchetype {
                archetype: second,
                variant: None,
            }),
        )
        .expect("the version takes the type");
    assert!(write.delete_archetype(second).is_err());
    assert!(write.commit().is_err(), "a broken write did not commit");
    clean(&path);
}
