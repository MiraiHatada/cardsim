//! デッキのアーキタイプの一覧・管理・記録の席のアーキタイプ・絞り込みの候補。

use std::path::{Path, PathBuf};

use cardsim_app::{
    ArchetypeChoice, ArchetypeRef, BuiltinArchetypes, Class, CoreSlots, DeckArchetypeEdit,
    DeckArchetypeScope, DeckId, DeckList, DeckSave, DeckVersionId, GameSetup, NewDeck, RecordEdit,
    RecordFilter, RecordId, RecordLibrary, Seat, SeatArchetypeEdit, SeatArchetypeSource,
    SelfOutcome, Session, UserStore, VariantChoice, builtin_archetypes, builtin_core_slots,
    bulk_opponent_archetype_choices, deck_archetype_candidates, delete_archetype,
    delete_archetype_variant, edit_record, edit_records, insert_archetype,
    insert_archetype_variant, list_archetypes, merge_archetype_variants, merge_archetypes,
    record_choices, rename_archetype_variant, set_archetype_attributes, set_archetype_name,
    set_deck_archetype,
};
use cardsim_cards::{card_id_table, legal_cards};
use cardsim_core::CardId;
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};

mod common;

const LIST_V1: &str = "\
aggro-abyss | abyss | アグロ\n\
ramp-dragon | dragon | ランプ\n\
mid-sword | sword | ミッド\n\
evolve-sword | sword | 進化ロイヤル | 進化\n\
combo-sword | sword | 連携ロイヤル | 連携\n\
type-a | sword | 型A\n\
type-b | sword | 型B\n\
type-c | sword | 型C\n\
type-d | dragon | 型D\n";

const LIST_V2: &str = "\
aggro-abyss | abyss | 新アグロ\n\
ramp-dragon | dragon | ランプ\n\
mid-sword | sword | ミッド\n\
evolve-sword | sword | 進化ロイヤル | 進化\n\
combo-sword | sword | 連携ロイヤル | 連携\n\
type-a | sword | 型A\n\
type-b | sword | 型B\n\
type-c | sword | 型C\n\
type-d | dragon | 型D\n";

fn list(text: &str) -> BuiltinArchetypes {
    BuiltinArchetypes::parse(text).expect("the test list reads")
}

fn temp_store(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-record-archetypes-{}-{name}",
        std::process::id()
    ));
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

fn record_text(set: u32, first: &str, second: &str) -> String {
    format!(
        "kamo 1 record full\n\
format rotation environment:{set}.0\n\
seat first player:\"Alice\" agent:human class:{first}\n\
seat second player:\"Bob\" agent:human class:{second}\n\
viewpoint none\n\
hand first:visible second:visible\n\
\n\
deck first source:declared\n\
card 101 count:1\n\
end-deck\n\
\n\
deck second source:declared\n\
card 201 count:1\n\
end-deck\n\
\n\
opening\n\
mulligan first return:-\n\
mulligan second return:-\n\
turn 1 first\n\
end\n\
result unfinished\n"
    )
}

fn insert_record(store: &mut UserStore, text: &str) -> RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(text).expect("the record is inserted");
    write.commit().expect("the write commits");
    id
}

fn insert_deck(store: &mut UserStore, name: &str, class: Class) -> DeckId {
    let mut write = store.write().expect("the write starts");
    let id = write
        .insert_deck(&NewDeck {
            name,
            class,
            format: Format::rotation(Environment::new(10, 0)),
            cards: &[],
        })
        .expect("the deck is inserted");
    write.commit().expect("the write commits");
    id
}

fn save_changed(store: &mut UserStore, deck: DeckId, class: Class) -> DeckVersionId {
    let mut write = store.write().expect("the write starts");
    let saved = write
        .save_deck(
            deck,
            &DeckList::from_entries(class, [(CardId::new(9001), 1)]),
            Format::rotation(Environment::new(10, 0)),
        )
        .expect("a version saves");
    write.commit().expect("the write commits");
    match saved {
        DeckSave::Saved(version) => version,
        DeckSave::Unchanged(_) => panic!("the cards differ so a version is made"),
    }
}

fn summary(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
    id: RecordId,
) -> cardsim_app::RecordSummary {
    RecordLibrary::open(store, builtins)
        .records
        .into_iter()
        .find(|summary| summary.id == id)
        .expect("the record is listed")
}

fn archetype_id(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
    target: &ArchetypeRef,
) -> cardsim_app::ArchetypeId {
    list_archetypes(store, builtins)
        .expect("the archetypes list")
        .into_iter()
        .find(|info| match target {
            ArchetypeRef::Id(id) => info.id == Some(*id),
            ArchetypeRef::Builtin(key) => info.key.as_deref() == Some(key.as_str()),
        })
        .and_then(|info| info.id)
        .expect("the archetype has a row")
}

fn choose(builtin: &str) -> SeatArchetypeEdit {
    choose_with_variant(builtin, None)
}

fn choose_with_variant(
    builtin: &str,
    variant: Option<cardsim_app::VariantId>,
) -> SeatArchetypeEdit {
    SeatArchetypeEdit::Chosen {
        archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin(builtin.to_string())),
        variant: variant.map(VariantChoice::Known),
    }
}

/// 組み込みのアーキタイプは一覧を読んだだけでは行を作らず、使ったときに初めて作る。
/// 一覧の名前が変わっても、利用者が付け替えた名前は残る。付け替えていなければ一覧の新しい名前を使う。
#[test]
fn builtin_rows_are_made_only_on_use_and_names_follow_the_list_unless_renamed() {
    let path = temp_store("builtin-names");
    let list_v1 = list(LIST_V1);
    let list_v2 = list(LIST_V2);
    let mut store = UserStore::open(&path).expect("the store opens");
    let infos = list_archetypes(&store, &list_v1).expect("the list reads");
    assert_eq!(infos.len(), 9);
    assert!(
        infos.iter().all(|info| info.id.is_none() && info.builtin),
        "the built-in rows are not made by reading the list"
    );
    assert!(
        store.archetypes().expect("the rows read").is_empty(),
        "opening and listing do not write rows"
    );
    let evolve = infos
        .iter()
        .find(|info| info.key.as_deref() == Some("evolve-sword"))
        .expect("the built-in type is listed");
    assert_eq!(evolve.class, Class::Sword);
    assert_eq!(evolve.name, "進化ロイヤル");
    assert_eq!(
        evolve.attributes,
        [cardsim_app::ArchetypeAttribute {
            name: "進化".to_string(),
            builtin: true,
        }]
    );

    let abyss_record = insert_record(&mut store, &record_text(10, "abyss", "abyss"));
    edit_record(
        &path,
        &list_v1,
        abyss_record,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("aggro-abyss"),
        },
    )
    .expect("the built-in type is used");
    let rows = store.archetypes().expect("the rows read");
    assert_eq!(rows.len(), 1, "only the used built-in type has a row");
    assert_eq!(rows[0].builtin.as_deref(), Some("aggro-abyss"));
    assert_eq!(rows[0].name, None, "the built-in row has no override");

    set_archetype_name(
        &path,
        &list_v1,
        &ArchetypeRef::Builtin("aggro-abyss".to_string()),
        "アグロ改",
    )
    .expect("the built-in type is renamed");
    let infos_v2 = list_archetypes(&store, &list_v2).expect("the list reads");
    let renamed = infos_v2
        .iter()
        .find(|info| info.key.as_deref() == Some("aggro-abyss"))
        .expect("the renamed type is listed");
    assert_eq!(
        renamed.name, "アグロ改",
        "the override survives a list change"
    );
    assert_eq!(
        infos_v2
            .iter()
            .find(|info| info.key.as_deref() == Some("ramp-dragon"))
            .expect("the other built-in")
            .name,
        "ランプ"
    );
    set_archetype_name(
        &path,
        &list_v2,
        &ArchetypeRef::Builtin("aggro-abyss".to_string()),
        "",
    )
    .expect("the override is cleared");
    let restored = list_archetypes(&store, &list_v2).expect("the list reads");
    assert_eq!(
        restored
            .iter()
            .find(|info| info.key.as_deref() == Some("aggro-abyss"))
            .expect("the type is listed")
            .name,
        "新アグロ",
        "clearing the override brings the list's new name"
    );
    // 一覧と同じ名前を書いても付け替えにならず、後の一覧の名前が届く。
    set_archetype_name(
        &path,
        &list_v2,
        &ArchetypeRef::Builtin("aggro-abyss".to_string()),
        "新アグロ",
    )
    .expect("the listed name is written");
    assert_eq!(store.archetypes().expect("the rows read")[0].name, None);

    // 組み込みの属性は一覧から届き、利用者の属性は足せるが、一覧の属性は消せない。
    edit_record(
        &path,
        &list_v1,
        abyss_record,
        &RecordEdit::Archetype {
            seat: Seat::Second,
            edit: choose("evolve-sword"),
        },
    )
    .expect_err("a dragon seat takes no sword type");
    let sword_record = insert_record(&mut store, &record_text(10, "sword", "sword"));
    edit_record(
        &path,
        &list_v1,
        sword_record,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("evolve-sword"),
        },
    )
    .expect("the sword type is used");
    set_archetype_attributes(
        &path,
        &list_v1,
        &ArchetypeRef::Builtin("evolve-sword".to_string()),
        &["利用者属性".to_string()],
    )
    .expect("the user attribute is added");
    let infos = list_archetypes(&store, &list_v1).expect("the list reads");
    let evolve = infos
        .iter()
        .find(|info| info.key.as_deref() == Some("evolve-sword"))
        .expect("the type is listed");
    let names: Vec<(&str, bool)> = evolve
        .attributes
        .iter()
        .map(|attribute| (attribute.name.as_str(), attribute.builtin))
        .collect();
    assert_eq!(names, [("利用者属性", false), ("進化", true)]);
    set_archetype_attributes(
        &path,
        &list_v1,
        &ArchetypeRef::Builtin("evolve-sword".to_string()),
        &[],
    )
    .expect("the user attribute is removed");
    let infos = list_archetypes(&store, &list_v1).expect("the list reads");
    let evolve = infos
        .iter()
        .find(|info| info.key.as_deref() == Some("evolve-sword"))
        .expect("the type is listed");
    assert_eq!(
        evolve.attributes,
        [cardsim_app::ArchetypeAttribute {
            name: "進化".to_string(),
            builtin: true,
        }],
        "a built-in attribute cannot be removed"
    );
    clean(&path);
}

/// 一覧に無いキーの行も読める。そのキーを含む一覧に戻しても、付け替えた名前と利用者の属性は残る。
#[test]
fn a_row_with_a_key_outside_the_list_stays_editable() {
    const OLD_LIST: &str = "old-key | sword | 古い型 | 古い属性\n";
    const NEW_LIST: &str = "new-key | sword | 新しい型\n";
    let path = temp_store("unknown-key");
    let old_list = list(OLD_LIST);
    let new_list = list(NEW_LIST);
    let mut store = UserStore::open(&path).expect("the store opens");
    let record = insert_record(&mut store, &record_text(10, "sword", "sword"));
    edit_record(
        &path,
        &old_list,
        record,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("old-key"),
        },
    )
    .expect("the old built-in type is used");

    set_archetype_name(
        &path,
        &new_list,
        &ArchetypeRef::Builtin("old-key".to_string()),
        "付け替えた名前",
    )
    .expect("the row outside the list is renamed");
    set_archetype_attributes(
        &path,
        &new_list,
        &ArchetypeRef::Builtin("old-key".to_string()),
        &["残る属性".to_string()],
    )
    .expect("the row outside the list takes an attribute");
    let infos = list_archetypes(&store, &new_list).expect("the list reads");
    let old = infos
        .iter()
        .find(|info| info.key.as_deref() == Some("old-key"))
        .expect("the row outside the list is listed");
    assert_eq!(old.name, "付け替えた名前");
    assert_eq!(old.class, Class::Sword);
    assert!(old.builtin);
    assert_eq!(old.description, None);
    assert_eq!(
        old.attributes,
        [cardsim_app::ArchetypeAttribute {
            name: "残る属性".to_string(),
            builtin: false,
        }]
    );
    let row = summary(&store, &new_list, record);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Human);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.name.as_str()),
        Some("付け替えた名前")
    );
    clean(&path);
}

/// 一覧に同じ名前のアーキタイプが増えたあと、書いた名前では断られ、IDで選べば付く。
/// 絞り込みはIDで比べ、片方だけを残す。
#[test]
fn duplicate_names_refuse_the_written_name_and_ids_choose_one() {
    let path = temp_store("same-name");
    let empty = list("");
    let list_v1 = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let user =
        insert_archetype(&path, &empty, Class::Abyss, "アグロ").expect("the user type is added");
    let first = insert_record(&mut store, &record_text(10, "abyss", "abyss"));
    let second = insert_record(&mut store, &record_text(10, "abyss", "abyss"));
    let infos = list_archetypes(&store, &list_v1).expect("the list reads");
    let same: Vec<&cardsim_app::ArchetypeInfo> = infos
        .iter()
        .filter(|info| info.class == Class::Abyss && info.name == "アグロ")
        .collect();
    assert_eq!(
        same.len(),
        2,
        "both the built-in and the user type are listed"
    );
    assert!(same.iter().any(|info| info.builtin && info.id.is_none()));
    assert!(
        same.iter()
            .any(|info| !info.builtin && info.id == Some(user))
    );

    let error = edit_record(
        &path,
        &list_v1,
        first,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Named("アグロ".to_string()),
                variant: None,
            },
        },
    )
    .expect_err("two names match, so the written name is refused");
    assert!(error.contains("more than one"), "{error}");
    assert_eq!(
        summary(&store, &list_v1, first).players[0].archetype.source,
        SeatArchetypeSource::Unconfirmed,
        "the refused edit changes nothing"
    );

    edit_record(
        &path,
        &list_v1,
        first,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Known(ArchetypeRef::Id(user)),
                variant: None,
            },
        },
    )
    .expect("the user type is chosen by id");
    edit_record(
        &path,
        &list_v1,
        second,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("aggro-abyss"),
        },
    )
    .expect("the built-in type is chosen by key");
    for id in [first, second] {
        edit_record(
            &path,
            &list_v1,
            id,
            &RecordEdit::Player {
                seat: Seat::First,
                player: cardsim_app::SeatPlayer::SelfSeat,
            },
        )
        .expect("the first seat is the user");
    }
    let builtin_id = archetype_id(
        &store,
        &list_v1,
        &ArchetypeRef::Builtin("aggro-abyss".to_string()),
    );

    let mut filter = RecordFilter {
        self_archetypes: vec![user],
        ..RecordFilter::default()
    };
    let library = RecordLibrary::open(&store, &list_v1);
    let matching: Vec<RecordId> = library
        .records
        .iter()
        .filter(|summary| filter.matches(summary, 0))
        .map(|summary| summary.id)
        .collect();
    assert_eq!(matching, [first]);
    filter.self_archetypes = vec![builtin_id];
    let matching: Vec<RecordId> = library
        .records
        .iter()
        .filter(|summary| filter.matches(summary, 0))
        .map(|summary| summary.id)
        .collect();
    assert_eq!(matching, [second]);

    // 名前の付け替えも同じクラスの今の名前と重なれば断る。
    let error = set_archetype_name(&path, &list_v1, &ArchetypeRef::Id(user), "アグロ")
        .expect_err("the user type cannot take the same name as the built-in");
    assert!(error.contains("already exists"), "{error}");
    let error = set_archetype_name(
        &path,
        &list_v1,
        &ArchetypeRef::Builtin("aggro-abyss".to_string()),
        "アグロ",
    )
    .expect_err("the built-in cannot be renamed to the user's name");
    assert!(error.contains("already exists"), "{error}");
    clean(&path);
}

/// 席のアーキタイプは、人・デッキの版・自動・未確認の順に決まる。
/// 人が選んだ状態は、版を結び直したり版のアーキタイプを変えたりしても変わらない。
#[test]
fn the_seat_type_resolves_user_then_deck_then_auto_then_unconfirmed() {
    let path = temp_store("resolution");
    let list_v1 = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let deck = insert_deck(&mut store, "ロイヤル", Class::Sword);
    let v1 = store
        .deck(deck)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    let v2 = save_changed(&mut store, deck, Class::Sword);
    set_deck_archetype(
        &path,
        &list_v1,
        DeckArchetypeScope::All(deck),
        &DeckArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin("type-a".to_string())),
            variant: None,
        },
    )
    .expect("all versions take type A");
    set_deck_archetype(
        &path,
        &list_v1,
        DeckArchetypeScope::From(v2),
        &DeckArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin("type-b".to_string())),
            variant: None,
        },
    )
    .expect("version 2 takes type B");
    assert_eq!(
        store.deck_versions(deck).expect("the versions list").len(),
        2,
        "setting the version types makes no version"
    );
    assert_eq!(
        store
            .deck_version(v1)
            .expect("v1 reads")
            .expect("stored")
            .archetype
            .map(|a| a.archetype),
        Some(archetype_id(
            &store,
            &list_v1,
            &ArchetypeRef::Builtin("type-a".to_string())
        ))
    );
    assert_eq!(
        store
            .deck_version(v2)
            .expect("v2 reads")
            .expect("stored")
            .archetype
            .map(|a| a.archetype),
        Some(archetype_id(
            &store,
            &list_v1,
            &ArchetypeRef::Builtin("type-b".to_string())
        ))
    );

    let type_a = archetype_id(
        &store,
        &list_v1,
        &ArchetypeRef::Builtin("type-a".to_string()),
    );
    let type_b = archetype_id(
        &store,
        &list_v1,
        &ArchetypeRef::Builtin("type-b".to_string()),
    );

    // アーキタイプの無い版で遊んだ記録は、版にアーキタイプを付けるとそのアーキタイプになる。
    let plain_deck = insert_deck(&mut store, "型なし", Class::Sword);
    let plain_version = store
        .deck(plain_deck)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    let id = insert_record(&mut store, &record_text(10, "sword", "sword"));
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(plain_version),
        },
    )
    .expect("the plain version binds");
    let row = summary(&store, &list_v1, id);
    assert_eq!(
        row.players[0].archetype.source,
        SeatArchetypeSource::Unconfirmed
    );
    assert!(row.players[0].archetype.archetype.is_none());
    set_deck_archetype(
        &path,
        &list_v1,
        DeckArchetypeScope::All(plain_deck),
        &DeckArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin("type-a".to_string())),
            variant: None,
        },
    )
    .expect("the plain version takes type A");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Deck);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_a)
    );

    // 版を結び直すとアーキタイプも変わり、後から古い版を結べば古い版のアーキタイプになる。
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(v2),
        },
    )
    .expect("version 2 binds");
    let row = summary(&store, &list_v1, id);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_b)
    );
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(v1),
        },
    )
    .expect("version 1 binds");
    let row = summary(&store, &list_v1, id);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_a),
        "binding version 1 later brings type A"
    );

    // 自動のアーキタイプより版のアーキタイプが先。版を外すと自動のアーキタイプが出る。
    let mut write = store.write().expect("the write starts");
    write
        .set_record_archetype(
            id,
            Seat::First,
            cardsim_store::SeatArchetype::Auto {
                archetype: type_b,
                variant: None,
            },
        )
        .expect("the seat has an auto type");
    write.commit().expect("the write commits");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Deck);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_a)
    );
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: None,
        },
    )
    .expect("the version is unbound");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Auto);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_b)
    );

    // 人のアーキタイプは、版のアーキタイプを変えても結び直しても変わらない。空なら「分からない」。
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(v1),
        },
    )
    .expect("version 1 binds again");
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Known(ArchetypeRef::Id(type_b)),
                variant: None,
            },
        },
    )
    .expect("the user type is written");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Human);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_b)
    );
    set_deck_archetype(
        &path,
        &list_v1,
        DeckArchetypeScope::All(deck),
        &DeckArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin("type-c".to_string())),
            variant: None,
        },
    )
    .expect("all versions take type C");
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(v2),
        },
    )
    .expect("version 2 binds");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Human);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(type_b),
        "the user type stays through deck changes and rebinding"
    );
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Unknown,
        },
    )
    .expect("the user marks the type unknown");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Human);
    assert!(row.players[0].archetype.archetype.is_none());

    // 未確認へ戻すと版のアーキタイプが出る。
    edit_record(
        &path,
        &list_v1,
        id,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Unconfirmed,
        },
    )
    .expect("the seat returns to unconfirmed");
    let row = summary(&store, &list_v1, id);
    assert_eq!(row.players[0].archetype.source, SeatArchetypeSource::Deck);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        Some(archetype_id(
            &store,
            &list_v1,
            &ArchetypeRef::Builtin("type-c".to_string())
        ))
    );
    clean(&path);
}

/// 細分はIDでも入力名でも選べる。同じ名前を指定しても重複して作らない。
/// 席のクラスが分からなければ入力名によるアーキタイプの指定は断る。
#[test]
fn written_names_and_variants_create_once_and_refuse_unknown_classes() {
    let path = temp_store("written-names");
    let builtins = list("mid-sword | sword | ミッド\n");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert_record(&mut store, &record_text(10, "sword", "sword"));
    let edit = RecordEdit::Archetype {
        seat: Seat::First,
        edit: SeatArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Named("書いた型".to_string()),
            variant: Some(VariantChoice::Named("書いた細分".to_string())),
        },
    };
    edit_record(&path, &builtins, id, &edit).expect("the new type and variant are made");
    edit_record(&path, &builtins, id, &edit).expect("the same type and variant are reused");
    let infos = list_archetypes(&store, &builtins).expect("the list reads");
    let created: Vec<_> = infos
        .iter()
        .filter(|info| info.name == "書いた型")
        .collect();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].variants.len(), 1);
    assert_eq!(created[0].variants[0].name, "書いた細分");

    let observed = insert_record(
        &mut store,
        "kamo 1 record observed\n\
format rotation environment:10.0\n\
seat first player:\"\" agent:human class:?\n\
seat second player:\"\" agent:human class:?\n\
viewpoint none\n\
hand first:hidden second:hidden\n\
deck first source:observed\n\
card 101 count:1\n\
end-deck\n\
deck second source:observed\n\
card 201 count:1\n\
end-deck\n\
opening\n\
result unknown\n",
    );
    let error = edit_record(
        &path,
        &builtins,
        observed,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Named("未知のクラスの型".to_string()),
                variant: None,
            },
        },
    )
    .expect_err("a seat without a class refuses a written name");
    assert!(error.contains("no class"), "{error}");
    clean(&path);
}

/// まとめて相手の席のアーキタイプを付ける。新しい名前と細分は1回だけ作り、クラスが混ざれば何も変えない。
#[test]
fn bulk_opponent_archetype_edits_each_opposite_seat_once() {
    let path = temp_store("bulk-archetype");
    let builtins = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert_record(&mut store, &record_text(10, "sword", "sword"));
    let second = insert_record(&mut store, &record_text(10, "sword", "sword"));
    let no_self = insert_record(&mut store, &record_text(10, "sword", "dragon"));
    edit_record(
        &path,
        &builtins,
        first,
        &RecordEdit::Player {
            seat: Seat::First,
            player: cardsim_app::SeatPlayer::SelfSeat,
        },
    )
    .expect("the first record's self seat is first");
    edit_record(
        &path,
        &builtins,
        second,
        &RecordEdit::Player {
            seat: Seat::Second,
            player: cardsim_app::SeatPlayer::SelfSeat,
        },
    )
    .expect("the second record's self seat is second");
    edit_records(
        &path,
        &builtins,
        &[first, second, no_self],
        &cardsim_app::BulkEdit::OpponentArchetype(SeatArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Named("書いた相手の型".to_string()),
            variant: Some(VariantChoice::Named("書いた相手の細分".to_string())),
        }),
    )
    .expect("the opponent seats take the new type");
    let first_summary = summary(&store, &builtins, first);
    let second_summary = summary(&store, &builtins, second);
    assert_eq!(
        first_summary.players[1].archetype.source,
        SeatArchetypeSource::Human
    );
    assert_eq!(
        first_summary.players[1]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.name.as_str()),
        Some("書いた相手の型")
    );
    assert_eq!(
        first_summary.players[1]
            .archetype
            .variant
            .as_ref()
            .map(|variant| variant.name.as_str()),
        Some("書いた相手の細分")
    );
    assert_eq!(
        second_summary.players[0].archetype.source,
        SeatArchetypeSource::Human
    );
    assert_eq!(
        summary(&store, &builtins, no_self).players[1]
            .archetype
            .source,
        SeatArchetypeSource::Unconfirmed,
        "a record without a self seat is untouched"
    );
    let infos = list_archetypes(&store, &builtins).expect("the list reads");
    let created: Vec<_> = infos
        .iter()
        .filter(|info| info.name == "書いた相手の型")
        .collect();
    assert_eq!(created.len(), 1, "the written name is created once");
    assert_eq!(
        created[0].variants.len(),
        1,
        "the written variant is created once"
    );

    let summary_all = {
        let library = RecordLibrary::open(&store, &builtins);
        let chosen: Vec<&cardsim_app::RecordSummary> = library
            .records
            .iter()
            .filter(|summary| [first, second].contains(&summary.id))
            .collect();
        cardsim_app::bulk_summary(&chosen)
    };
    assert_eq!(summary_all.opponent_class, Some(Class::Sword));
    assert_eq!(summary_all.opponent_archetype, created[0].id);
    assert_eq!(
        summary_all.opponent_variant,
        created[0].variants.first().map(|variant| variant.id)
    );

    // クラスの混ざった選択は、何も変えずに断る。
    let dragon = insert_record(&mut store, &record_text(10, "sword", "dragon"));
    edit_record(
        &path,
        &builtins,
        dragon,
        &RecordEdit::Player {
            seat: Seat::First,
            player: cardsim_app::SeatPlayer::SelfSeat,
        },
    )
    .expect("the dragon record's self seat is first, so its opponent is a dragon");
    let before = summary(&store, &builtins, first).players[1]
        .archetype
        .clone();
    let types_before = store.archetypes().expect("the rows read").len();
    let error = edit_records(
        &path,
        &builtins,
        &[first, dragon],
        &cardsim_app::BulkEdit::OpponentArchetype(SeatArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Named("混ざった型".to_string()),
            variant: None,
        }),
    )
    .expect_err("mixed classes are refused");
    assert!(error.contains("different classes"), "{error}");
    assert_eq!(
        summary(&store, &builtins, first).players[1].archetype,
        before,
        "the refused bulk edit changes no record"
    );
    assert_eq!(
        store.archetypes().expect("the rows read").len(),
        types_before,
        "the refused bulk edit makes no type"
    );
    clean(&path);
}

/// DBに行の無い組み込みのアーキタイプへまとめられる。組み込みのアーキタイプはまとめ元にできず、削除もできない。
#[test]
fn merging_into_a_rowless_builtin_creates_its_row_and_builtins_stay() {
    const MERGE_LIST: &str = "builtin-into | sword | 組み込み先 | 進化\n";
    let builtins = list(MERGE_LIST);
    let path = temp_store("merge-app");
    let mut store = UserStore::open(&path).expect("the store opens");
    let from = insert_archetype(&path, &builtins, Class::Sword, "まとめる型")
        .expect("the user type is added");
    let variant = insert_archetype_variant(&path, &builtins, &ArchetypeRef::Id(from), "細分")
        .expect("the variant is added");
    let id = insert_record(&mut store, &record_text(10, "sword", "sword"));
    edit_record(
        &path,
        &builtins,
        id,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Known(ArchetypeRef::Id(from)),
                variant: Some(VariantChoice::Known(variant)),
            },
        },
    )
    .expect("the record takes the user type");
    assert!(
        list_archetypes(&store, &builtins)
            .expect("the list reads")
            .iter()
            .find(|info| info.key.as_deref() == Some("builtin-into"))
            .expect("the builtin is listed")
            .id
            .is_none(),
        "the built-in row does not exist yet"
    );

    merge_archetypes(
        &path,
        &builtins,
        &ArchetypeRef::Id(from),
        &ArchetypeRef::Builtin("builtin-into".to_string()),
    )
    .expect("the user type merges into the rowless builtin");
    let infos = list_archetypes(&store, &builtins).expect("the list reads");
    let into = infos
        .iter()
        .find(|info| info.key.as_deref() == Some("builtin-into"))
        .expect("the builtin is listed");
    assert!(into.id.is_some(), "the built-in row is made by merging");
    assert_eq!(into.name, "組み込み先");
    assert!(infos.iter().all(|info| info.id != Some(from)));
    let row = summary(&store, &builtins, id);
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .map(|tag| tag.id),
        into.id
    );
    assert_eq!(
        row.players[0]
            .archetype
            .variant
            .as_ref()
            .map(|variant| variant.name.as_str()),
        Some("細分")
    );
    assert_eq!(
        row.players[0]
            .archetype
            .archetype
            .as_ref()
            .expect("the type")
            .attributes,
        [cardsim_app::ArchetypeAttribute {
            name: "進化".to_string(),
            builtin: true,
        }]
    );

    let into_id = into.id.expect("the row exists");
    let error = delete_archetype(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("builtin-into".to_string()),
    )
    .expect_err("a built-in type cannot be deleted");
    assert!(error.contains("built-in"), "{error}");
    let error = merge_archetypes(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("builtin-into".to_string()),
        &ArchetypeRef::Id(into_id),
    )
    .expect_err("a built-in type cannot be merged away");
    assert!(error.contains("built-in"), "{error}");
    clean(&path);
}

/// 候補は、同じ弾で使ったアーキタイプ・ほかの弾で使ったアーキタイプ・未使用のアーキタイプの順に並び、別のクラスは出ない。
/// まとめて付ける候補は相手のクラスが揃っているときだけ出る。
#[test]
fn choices_order_types_by_use_in_the_record_set_and_hide_other_classes() {
    let path = temp_store("choices");
    let builtins = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let same_set = insert_record(&mut store, &record_text(10, "sword", "dragon"));
    let other_set = insert_record(&mut store, &record_text(9, "sword", "dragon"));
    edit_record(
        &path,
        &builtins,
        same_set,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("type-a"),
        },
    )
    .expect("the same set uses type A");
    edit_record(
        &path,
        &builtins,
        other_set,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("type-b"),
        },
    )
    .expect("the other set uses type B");
    edit_record(
        &path,
        &builtins,
        other_set,
        &RecordEdit::Player {
            seat: Seat::First,
            player: cardsim_app::SeatPlayer::SelfSeat,
        },
    )
    .expect("the other set has a self seat");

    let library = RecordLibrary::open(&store, &builtins);
    let choices =
        record_choices(&store, &builtins, &library, Some(same_set)).expect("the choices read");
    let names: Vec<&str> = choices.seats[0]
        .archetypes
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "型A",
            "型B",
            "ミッド",
            "型C",
            "連携ロイヤル",
            "進化ロイヤル"
        ],
        "the same set, another set, then unused types in name order"
    );
    assert!(
        choices.seats[0]
            .archetypes
            .iter()
            .all(|candidate| candidate.class == Class::Sword),
        "no dragon type is offered for a sword seat"
    );
    assert!(
        choices.seats[1]
            .archetypes
            .iter()
            .all(|candidate| candidate.class == Class::Dragon),
        "the second seat has dragon types"
    );

    let library = RecordLibrary::open(&store, &builtins);
    let bulk = bulk_opponent_archetype_choices(
        &store,
        &builtins,
        &library,
        &[library
            .records
            .iter()
            .find(|s| s.id == other_set)
            .expect("the record")],
    )
    .expect("the bulk choices read");
    assert!(
        bulk.iter()
            .all(|candidate| candidate.class == Class::Dragon),
        "the opponent is a dragon, so only dragon types are offered"
    );
    let mixed_summary = [
        library
            .records
            .iter()
            .find(|s| s.id == other_set)
            .expect("the record"),
        library
            .records
            .iter()
            .find(|s| s.id == same_set)
            .expect("the record with no self seat"),
    ];
    let bulk = bulk_opponent_archetype_choices(&store, &builtins, &library, &mixed_summary)
        .expect("the bulk choices read");
    assert!(
        bulk.iter()
            .all(|candidate| candidate.class == Class::Dragon),
        "records without a self seat do not break the class"
    );
    let dragon_summary = summary(&store, &builtins, other_set);
    assert_eq!(
        dragon_summary.players[1].archetype.source,
        SeatArchetypeSource::Unconfirmed
    );
    clean(&path);
}

/// 原文のクラスが `?` なら、候補と一括編集の要約には結んだデッキのクラスを使う。
#[test]
fn hidden_seats_use_the_linked_deck_class_for_choices_and_bulk_summary() {
    let path = temp_store("hidden-class-choices");
    let builtins = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert_record(
        &mut store,
        "kamo 1 record observed\n\
format rotation environment:10.0\n\
seat first player:\"Alice\" agent:human class:?\n\
seat second player:\"Bob\" agent:human class:?\n\
viewpoint none\n\
hand first:hidden second:hidden\n\
deck first source:observed\n\
card 101 count:1\n\
end-deck\n\
deck second source:observed\n\
card 201 count:1\n\
end-deck\n\
opening\n\
result unknown\n",
    );
    let sword = insert_deck(&mut store, "剣のデッキ", Class::Sword);
    let sword_version = store
        .deck(sword)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    let dragon = insert_deck(&mut store, "竜のデッキ", Class::Dragon);
    let dragon_version = store
        .deck(dragon)
        .expect("the deck reads")
        .expect("stored")
        .version_id;
    edit_record(
        &path,
        &builtins,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(sword_version),
        },
    )
    .expect("the hidden first seat binds a sword deck");
    edit_record(
        &path,
        &builtins,
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::Second,
            version: Some(dragon_version),
        },
    )
    .expect("the hidden second seat binds a dragon deck");
    edit_record(
        &path,
        &builtins,
        id,
        &RecordEdit::Player {
            seat: Seat::First,
            player: cardsim_app::SeatPlayer::SelfSeat,
        },
    )
    .expect("the first seat is the user");

    let library = RecordLibrary::open(&store, &builtins);
    let choices = record_choices(&store, &builtins, &library, Some(id)).expect("the choices read");
    assert!(
        !choices.seats[0].archetypes.is_empty()
            && choices.seats[0]
                .archetypes
                .iter()
                .all(|candidate| candidate.class == Class::Sword),
        "the hidden first seat offers the linked sword deck's types"
    );
    assert!(
        !choices.seats[1].archetypes.is_empty()
            && choices.seats[1]
                .archetypes
                .iter()
                .all(|candidate| candidate.class == Class::Dragon),
        "the hidden second seat offers the linked dragon deck's types"
    );
    let summary = library
        .records
        .iter()
        .find(|summary| summary.id == id)
        .expect("the record is listed");
    assert_eq!(summary.players[1].deck_class, None);
    let bulk = cardsim_app::bulk_summary(&[summary]);
    assert_eq!(bulk.opponent_class, Some(Class::Dragon));
    let bulk_choices = bulk_opponent_archetype_choices(&store, &builtins, &library, &[summary])
        .expect("the bulk choices read");
    assert!(
        !bulk_choices.is_empty()
            && bulk_choices
                .iter()
                .all(|candidate| candidate.class == Class::Dragon),
        "the bulk opponent choices use the linked dragon deck's class"
    );
    clean(&path);
}

/// 勝敗で絞ると「自分」の席が無い記録と勝敗が分からない記録は残らない。弾で絞るときはリビジョンを問わない。
#[test]
fn the_filter_combines_outcomes_card_sets_and_archetype_attributes() {
    let path = temp_store("filter");
    let builtins = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let record = insert_record(
        &mut store,
        &record_text(10, "sword", "sword").replace("result unfinished", "result first-wins"),
    );
    edit_record(
        &path,
        &builtins,
        record,
        &RecordEdit::Player {
            seat: Seat::First,
            player: cardsim_app::SeatPlayer::SelfSeat,
        },
    )
    .expect("the first seat is the user");
    edit_record(
        &path,
        &builtins,
        record,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("evolve-sword"),
        },
    )
    .expect("the self type is evolve sword");
    edit_record(
        &path,
        &builtins,
        record,
        &RecordEdit::Archetype {
            seat: Seat::Second,
            edit: choose("combo-sword"),
        },
    )
    .expect("the opponent type is combo sword");
    let mut summary = summary(&store, &builtins, record);
    assert_eq!(summary.card_set, 10);
    assert_eq!(summary.revision, 0);
    assert_eq!(summary.self_seat, Some(Seat::First));

    let filters = RecordFilter {
        self_attributes: vec!["進化".to_string()],
        ..RecordFilter::default()
    };
    assert!(filters.matches(&summary, 0));
    let filters = RecordFilter {
        self_attributes: vec!["連携".to_string(), "進化".to_string()],
        ..RecordFilter::default()
    };
    assert!(filters.matches(&summary, 0), "either attribute matches");
    let filters = RecordFilter {
        opponent_attributes: vec!["進化".to_string()],
        ..RecordFilter::default()
    };
    assert!(
        !filters.matches(&summary, 0),
        "the opponent is combo, not evolve"
    );

    let filters = RecordFilter {
        card_sets: vec![10],
        self_outcomes: vec![SelfOutcome::Win],
        opponent_attributes: vec!["連携".to_string()],
        ..RecordFilter::default()
    };
    assert!(filters.matches(&summary, 0));
    let another_revision = {
        let mut other = summary.clone();
        other.revision = 1;
        other
    };
    assert!(
        filters.matches(&another_revision, 0),
        "another revision of the same set stays"
    );
    let another_set = {
        let mut other = summary.clone();
        other.card_set = 9;
        other
    };
    assert!(!filters.matches(&another_set, 0), "another set drops");
    let filters = RecordFilter {
        self_outcomes: vec![SelfOutcome::Loss],
        ..RecordFilter::default()
    };
    assert!(!filters.matches(&summary, 0));
    let choices = cardsim_app::RecordFilterChoices::of(std::slice::from_ref(&summary));
    assert_eq!(choices.card_sets.len(), 1);
    assert_eq!(choices.card_sets[0].card_set, 10);
    assert_eq!(choices.card_sets[0].count, 1);
    let names = |side: &cardsim_app::FilterSeatArchetypes| -> Vec<String> {
        side.attributes
            .iter()
            .map(|attribute| attribute.name.clone())
            .collect()
    };
    assert_eq!(names(&choices.self_archetypes), ["進化"]);
    assert_eq!(names(&choices.opponent_archetypes), ["連携"]);
    let mut no_self = summary.clone();
    no_self.self_seat = None;
    let filters = RecordFilter {
        self_outcomes: vec![SelfOutcome::Win],
        ..RecordFilter::default()
    };
    assert!(!filters.matches(&no_self, 0));
    let mut unfinished = summary.clone();
    unfinished.outcome = cardsim_app::RecordOutcome::Unfinished;
    let filters = RecordFilter {
        self_outcomes: vec![SelfOutcome::Win, SelfOutcome::Loss, SelfOutcome::Draw],
        ..RecordFilter::default()
    };
    assert!(!filters.matches(&unfinished, 0));

    // 「相手の型が未確認」で絞ると、人が「分からない」とした記録は残らない。
    let filters = RecordFilter {
        opponent_archetype_unconfirmed: true,
        ..RecordFilter::default()
    };
    assert!(!filters.matches(&summary, 0));
    summary.players[1].archetype.source = SeatArchetypeSource::Auto;
    assert!(
        summary.players[1].archetype.archetype.is_some() && filters.matches(&summary, 0),
        "a type set by auto is treated as unconfirmed too"
    );
    summary.players[1].archetype = cardsim_app::SeatArchetypeView::unconfirmed();
    assert!(filters.matches(&summary, 0));
    summary.players[1].archetype.source = SeatArchetypeSource::Human;
    summary.players[1].archetype.archetype = None;
    summary.players[1].archetype.variant = None;
    assert!(
        !filters.matches(&summary, 0),
        "a person's unknown answer is not unconfirmed"
    );

    clean(&path);
}

/// 絞り込みではアーキタイプと細分をID、属性を名前で比べる。相手のアーキタイプ・弾・負けを重ねると1件だけ残る。
/// 同じ弾の別のリビジョンの記録は残り、別の弾の記録は落ちる。
#[test]
fn filters_compare_type_ids_and_combine_opponent_type_set_and_loss_across_records() {
    const FILTER_LIST: &str = "\
hybrid-sword | sword | 両軸ロイヤル | 進化, 連携\n\
evolve-sword | sword | 進化ロイヤル | 進化\n\
combo-sword | sword | 連携ロイヤル | 連携\n";
    let path = temp_store("filters-multiple-records");
    let builtins = list(FILTER_LIST);
    let mut store = UserStore::open(&path).expect("the store opens");
    let self_variant = insert_archetype_variant(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("hybrid-sword".to_string()),
        "自分の細分",
    )
    .expect("the self variant is added");
    let opponent_variant = insert_archetype_variant(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("combo-sword".to_string()),
        "相手の細分",
    )
    .expect("the opponent variant is added");
    let combo = archetype_id(
        &store,
        &builtins,
        &ArchetypeRef::Builtin("combo-sword".to_string()),
    );

    let shaped = |set: u32, revision: u32, result: &str| {
        record_text(set, "sword", "sword")
            .replace(
                &format!("environment:{set}.0"),
                &format!("environment:{set}.{revision}"),
            )
            .replace("result unfinished", &format!("result {result}"))
    };
    let target = insert_record(&mut store, &shaped(10, 0, "second-wins"));
    let same_set_other_revision = insert_record(&mut store, &shaped(10, 1, "second-wins"));
    let other_set = insert_record(&mut store, &shaped(9, 0, "second-wins"));
    let wrong_outcome = insert_record(&mut store, &shaped(10, 0, "first-wins"));
    for id in [target, same_set_other_revision, other_set, wrong_outcome] {
        edit_record(
            &path,
            &builtins,
            id,
            &RecordEdit::Player {
                seat: Seat::First,
                player: cardsim_app::SeatPlayer::SelfSeat,
            },
        )
        .expect("the first seat is the user");
    }

    let edit_type = |id: RecordId, seat: Seat, edit: SeatArchetypeEdit| {
        edit_record(&path, &builtins, id, &RecordEdit::Archetype { seat, edit })
            .expect("the seat type is written");
    };
    edit_type(
        target,
        Seat::First,
        choose_with_variant("hybrid-sword", Some(self_variant)),
    );
    edit_type(
        target,
        Seat::Second,
        choose_with_variant("combo-sword", Some(opponent_variant)),
    );
    edit_type(same_set_other_revision, Seat::First, choose("evolve-sword"));
    edit_type(
        same_set_other_revision,
        Seat::Second,
        choose("evolve-sword"),
    );
    edit_type(other_set, Seat::First, choose("evolve-sword"));
    edit_type(other_set, Seat::Second, choose("combo-sword"));
    edit_type(
        wrong_outcome,
        Seat::First,
        choose_with_variant("hybrid-sword", None),
    );
    edit_type(
        wrong_outcome,
        Seat::Second,
        choose_with_variant("combo-sword", Some(opponent_variant)),
    );

    let matching = |filter: &RecordFilter| -> Vec<RecordId> {
        let library = RecordLibrary::open(&store, &builtins);
        let mut ids: Vec<RecordId> = library
            .records
            .iter()
            .filter(|summary| filter.matches(summary, 0))
            .map(|summary| summary.id)
            .collect();
        ids.sort();
        ids
    };
    let sorted = |mut ids: Vec<RecordId>| {
        ids.sort();
        ids
    };

    // 進化と連携の両方を持つアーキタイプは、どちらの属性の条件にも合う。
    let evolve = RecordFilter {
        self_attributes: vec!["進化".to_string()],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&evolve),
        sorted(vec![
            target,
            same_set_other_revision,
            other_set,
            wrong_outcome
        ])
    );
    let combo_attribute = RecordFilter {
        self_attributes: vec!["連携".to_string()],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&combo_attribute),
        sorted(vec![target, wrong_outcome]),
        "the hybrid type matches either attribute; a single-attribute type does not"
    );

    let self_variants = RecordFilter {
        self_variants: vec![self_variant],
        ..RecordFilter::default()
    };
    assert_eq!(matching(&self_variants), [target]);
    let opponent_variants = RecordFilter {
        opponent_variants: vec![opponent_variant],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&opponent_variants),
        sorted(vec![target, wrong_outcome])
    );

    let opponent_types = RecordFilter {
        opponent_archetypes: vec![combo],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&opponent_types),
        sorted(vec![target, other_set, wrong_outcome])
    );

    let card_sets = RecordFilter {
        card_sets: vec![10],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&card_sets),
        sorted(vec![target, same_set_other_revision, wrong_outcome]),
        "another revision of the same set stays and another set drops"
    );
    let losses = RecordFilter {
        self_outcomes: vec![SelfOutcome::Loss],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&losses),
        sorted(vec![target, same_set_other_revision, other_set])
    );

    let combined = RecordFilter {
        opponent_archetypes: vec![combo],
        card_sets: vec![10],
        self_outcomes: vec![SelfOutcome::Loss],
        ..RecordFilter::default()
    };
    assert_eq!(
        matching(&combined),
        [target],
        "only the matching record stays"
    );

    // 選択肢の件数は側ごとに数え、1つを選んだときに残る記録の数と同じになる。
    let library = RecordLibrary::open(&store, &builtins);
    let choices = cardsim_app::RecordFilterChoices::of(&library.records);
    let counted = |side: &cardsim_app::FilterSeatArchetypes| -> Vec<(String, usize)> {
        side.types
            .iter()
            .map(|choice| (choice.name.clone(), choice.count))
            .collect()
    };
    let pair = |name: &str, count: usize| (name.to_string(), count);
    assert_eq!(
        counted(&choices.self_archetypes),
        [pair("両軸ロイヤル", 2), pair("進化ロイヤル", 2)]
    );
    assert_eq!(
        counted(&choices.opponent_archetypes),
        [pair("連携ロイヤル", 3), pair("進化ロイヤル", 1)]
    );
    assert_eq!(choices.opponent_archetypes.types[0].class, Class::Sword);
    let variants: Vec<_> = choices
        .opponent_archetypes
        .variants
        .iter()
        .map(|choice| (choice.id, choice.archetype, choice.count))
        .collect();
    assert_eq!(variants, [(opponent_variant, combo, 2)]);
    clean(&path);
}

/// 一括編集の候補は対象記録の弾が揃っていれば、その弾で使ったアーキタイプを先に出す。
/// 弾が混ざっていれば全体の件数で並べる。
#[test]
fn bulk_choices_prefer_the_shared_card_set_and_count_every_set_when_mixed() {
    let path = temp_store("bulk-choices");
    let builtins = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    // 第10弾の記録1件に型A、第9弾の記録2件に型Bを付ける。
    let set_ten = insert_record(&mut store, &record_text(10, "dragon", "sword"));
    let set_nine = insert_record(&mut store, &record_text(9, "dragon", "sword"));
    let set_nine_again = insert_record(
        &mut store,
        &record_text(9, "dragon", "sword").replace("result unfinished", "result first-wins"),
    );
    for (id, builtin) in [
        (set_ten, "type-a"),
        (set_nine, "type-b"),
        (set_nine_again, "type-b"),
    ] {
        for edit in [
            RecordEdit::Player {
                seat: Seat::First,
                player: cardsim_app::SeatPlayer::SelfSeat,
            },
            RecordEdit::Archetype {
                seat: Seat::Second,
                edit: choose(builtin),
            },
        ] {
            edit_record(&path, &builtins, id, &edit).expect("the record is edited");
        }
    }
    let library = RecordLibrary::open(&store, &builtins);
    let first_two = |ids: &[RecordId]| -> Vec<String> {
        let chosen: Vec<_> = ids
            .iter()
            .map(|id| {
                library
                    .records
                    .iter()
                    .find(|summary| summary.id == *id)
                    .expect("the record")
            })
            .collect();
        bulk_opponent_archetype_choices(&store, &builtins, &library, &chosen)
            .expect("the bulk choices read")
            .into_iter()
            .take(2)
            .map(|candidate| candidate.name)
            .collect()
    };
    assert_eq!(first_two(&[set_ten]), ["型A", "型B"]);
    assert_eq!(first_two(&[set_nine, set_nine_again]), ["型B", "型A"]);
    assert_eq!(first_two(&[set_ten, set_nine]), ["型B", "型A"]);
    clean(&path);
}

/// 画面に出す「分からない」「未確認」と自分の勝敗の語。
#[test]
fn the_labels_have_the_archetype_words() {
    let labels = cardsim_app::Labels::JA;
    assert_eq!(labels.archetype_unknown(), "分からない");
    assert_eq!(labels.archetype_unconfirmed(), "未確認");
    assert_eq!(labels.self_outcome(SelfOutcome::Win), "勝ち");
    assert_eq!(labels.self_outcome(SelfOutcome::Loss), "負け");
    assert_eq!(labels.self_outcome(SelfOutcome::Draw), "引き分け");
    assert_eq!(labels.record_filter_self_archetype(), "自分の型");
    assert_eq!(labels.record_filter_opponent_archetype(), "相手の型");
    assert_eq!(
        labels.record_filter_opponent_unconfirmed(),
        "相手の型が未確認"
    );
    assert_eq!(labels.record_filter_self_outcome(), "自分の勝敗");
    assert_eq!(labels.record_filter_card_set(), "弾");
}

/// アーキタイプは組み込みのキーでもDBの行のIDでも指定できる。細分の名前の変更・統合・削除は細分IDで指定する。
#[test]
fn archetype_management_wrappers_rename_merge_and_delete() {
    let path = temp_store("manage");
    let builtins = list(LIST_V1);
    let mut store = UserStore::open(&path).expect("the store opens");
    let variant = insert_archetype_variant(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("type-a".to_string()),
        "古い細分",
    )
    .expect("the builtin variant is added");
    rename_archetype_variant(&path, variant, "新しい細分").expect("the variant is renamed");
    let other = insert_archetype_variant(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("type-a".to_string()),
        "まとめる細分",
    )
    .expect("the second variant is added");
    let id = insert_record(&mut store, &record_text(10, "sword", "sword"));
    edit_record(
        &path,
        &builtins,
        id,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: SeatArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin("type-a".to_string())),
                variant: Some(VariantChoice::Known(other)),
            },
        },
    )
    .expect("the record takes the second variant");
    merge_archetype_variants(&path, other, variant).expect("the variants merge");
    let row = summary(&store, &builtins, id);
    assert_eq!(
        row.players[0]
            .archetype
            .variant
            .as_ref()
            .map(|variant| variant.name.as_str()),
        Some("新しい細分")
    );

    let user = insert_archetype(&path, &builtins, Class::Sword, "消す型").expect("the user type");
    let user_variant =
        insert_archetype_variant(&path, &builtins, &ArchetypeRef::Id(user), "消す細分")
            .expect("the user variant");
    delete_archetype_variant(&path, user_variant).expect("the unused variant is deleted");
    let infos = list_archetypes(&store, &builtins).expect("the list reads");
    let user_info = infos
        .iter()
        .find(|info| info.id == Some(user))
        .expect("the user type");
    assert!(user_info.variants.is_empty());
    delete_archetype(&path, &builtins, &ArchetypeRef::Id(user))
        .expect("the unused type is deleted");
    assert!(
        list_archetypes(&store, &builtins)
            .expect("the list reads")
            .iter()
            .all(|info| info.id != Some(user))
    );
    clean(&path);
}

/// 記録の途中から始めた対局は、同じハッシュの記録がごみ箱と外にあるとき、外の記録のアーキタイプと版を写す。
#[test]
fn a_resumed_game_copies_types_and_versions_from_the_live_record() {
    let cards = common::test_cards();
    let builtins = list(LIST_V1);
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let players = [
        cardsim_app::deck_player(&sword, "greedy"),
        cardsim_app::deck_player(&dragon, "human"),
    ];
    let setup = GameSetup::new(
        7,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    );
    let mut session = Session::start(&cards, setup).expect("valid decks");
    let mut agent = cardsim_eumenides::RandomAgent::new(7 ^ 0x77);
    for _ in 0..5 {
        if session.is_over() || session.step_agent(&cards, &mut agent).is_none() {
            break;
        }
    }
    let record = session.to_record(&cards).expect("the record writes");
    let text = cardsim_kamo::write_record(&record);

    let path = temp_store("resume-live");
    let mut store = UserStore::open(&path).expect("the store opens");
    let old_deck = insert_deck(&mut store, "古いロイヤル", Class::Sword);
    let old_version = store
        .deck(old_deck)
        .expect("the deck")
        .expect("stored")
        .version_id;
    let new_deck = insert_deck(&mut store, "新しいロイヤル", Class::Sword);
    let new_version = store
        .deck(new_deck)
        .expect("the deck")
        .expect("stored")
        .version_id;
    let dragon_deck = insert_deck(&mut store, "ランプ", Class::Dragon);
    let dragon_version = store
        .deck(dragon_deck)
        .expect("the deck")
        .expect("stored")
        .version_id;
    for (deck, key) in [
        (old_deck, "type-a"),
        (new_deck, "type-b"),
        (dragon_deck, "type-d"),
    ] {
        set_deck_archetype(
            &path,
            &builtins,
            DeckArchetypeScope::All(deck),
            &DeckArchetypeEdit::Chosen {
                archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin(key.to_string())),
                variant: None,
            },
        )
        .expect("the deck takes its type");
    }
    let type_b = archetype_id(
        &store,
        &builtins,
        &ArchetypeRef::Builtin("type-b".to_string()),
    );

    // IDの小さい記録をごみ箱へ入れ、大きい記録をごみ箱の外に残す。
    let trashed = insert_record(&mut store, &text);
    let live = insert_record(&mut store, &text);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(trashed, Seat::First, Some(old_version))
            .expect("the trashed record takes the old version");
        write.commit().expect("the write commits");
    }
    edit_record(
        &path,
        &builtins,
        trashed,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("type-c"),
        },
    )
    .expect("the trashed record takes type C before it is trashed");
    store
        .trash_record(trashed)
        .expect("the old copy is trashed");
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(live, Seat::First, Some(new_version))
            .expect("the live record takes the new version");
        write
            .set_record_deck_version(live, Seat::Second, Some(dragon_version))
            .expect("the live record takes the dragon version");
        write
            .set_record_archetype(
                live,
                Seat::First,
                cardsim_store::SeatArchetype::User {
                    chosen: Some(cardsim_store::DeckArchetype {
                        archetype: type_b,
                        variant: None,
                    }),
                },
            )
            .expect("the live record takes type B");
        write.commit().expect("the write commits");
    }

    let mut resumed = Session::default();
    resumed
        .resume_record(
            &cards,
            &record,
            "test",
            Some(1),
            Some([true, false]),
            "random",
        )
        .expect("the record resumes");
    assert!(resumed.resume(123));
    let action = *resumed
        .game()
        .legal_actions(cards.db())
        .first()
        .expect("the board has a legal action");
    assert!(resumed.apply(&cards, action));
    let branch = resumed
        .save_record(&cards, &mut store, None)
        .expect("the branch saves");
    let entry = store
        .record(branch)
        .expect("the branch reads")
        .expect("stored")
        .entry;
    assert_eq!(
        entry.deck_version_ids[0],
        Some(new_version),
        "the branch copies the live record's deck version"
    );
    assert_eq!(
        entry.seat_archetypes[0],
        cardsim_store::SeatArchetype::User {
            chosen: Some(cardsim_store::DeckArchetype {
                archetype: type_b,
                variant: None,
            }),
        },
        "the branch copies the live record's seat type"
    );
    clean(&path);
}

/// 記録の原文・ハッシュ・書き出すファイル名と中身は、アーキタイプを付けても変わらない。
#[test]
fn kamo_and_damo_outputs_do_not_change_when_types_are_set() {
    let builtins = list(LIST_V1);
    let cards = common::test_cards();
    let path = temp_store("unchanged-files");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = record_text(10, "sword", "sword");
    let id = insert_record(&mut store, &text);
    let before = store.record(id).expect("the record reads").expect("stored");
    let name_before = cardsim_app::export_file_name(&store, id).expect("the name is made");
    let record_file = path.parent().expect("a directory").join("before.kamo");
    cardsim_app::export_record(&store, id, &record_file).expect("the record exports");
    let content_before = std::fs::read(&record_file).expect("the export reads");

    let deck = insert_deck(&mut store, "ロイヤル", Class::Sword);
    let deck_file = path.parent().expect("a directory").join("deck-before.damo");
    cardsim_app::export_deck(&store, deck, &deck_file, cards.catalog()).expect("the deck exports");
    let deck_before = std::fs::read(&deck_file).expect("the deck export reads");

    edit_record(
        &path,
        &builtins,
        id,
        &RecordEdit::Archetype {
            seat: Seat::First,
            edit: choose("evolve-sword"),
        },
    )
    .expect("the record takes a type");
    set_deck_archetype(
        &path,
        &builtins,
        DeckArchetypeScope::All(deck),
        &DeckArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Known(ArchetypeRef::Builtin("type-a".to_string())),
            variant: None,
        },
    )
    .expect("the deck takes a type");
    let after = store.record(id).expect("the record reads").expect("stored");
    assert_eq!(after.text, before.text, "the .kamo text is unchanged");
    assert_eq!(
        after.entry.hash, before.entry.hash,
        "the record hash is unchanged"
    );
    assert_eq!(
        cardsim_app::export_file_name(&store, id).expect("the name is made"),
        name_before,
        "the exported record name is unchanged"
    );
    let record_file_after = path.parent().expect("a directory").join("after.kamo");
    cardsim_app::export_record(&store, id, &record_file_after).expect("the record exports");
    assert_eq!(
        std::fs::read(&record_file_after).expect("the export reads"),
        content_before,
        "the exported .kamo is unchanged"
    );

    let deck_file_after = path.parent().expect("a directory").join("deck-after.damo");
    cardsim_app::export_deck(&store, deck, &deck_file_after, cards.catalog())
        .expect("the deck exports");
    assert_eq!(
        std::fs::read(&deck_file_after).expect("the deck export reads"),
        deck_before,
        "the exported .damo is unchanged"
    );
    clean(&path);
}

/// 確定枠のカードは原書のIDで記載され、型のクラスかニュートラルに属し、区切りが示す形式の語と弾で使える。
/// 組み込みの22型すべてに確定枠の行がある。
#[test]
fn the_embedded_core_slots_use_original_cards_of_the_class_legal_in_each_environment() {
    let builtins = builtin_archetypes();
    let slots = builtin_core_slots();
    let table = card_id_table();
    assert_eq!(builtins.entries().len(), 22);
    let mut listed = Vec::new();
    for section in slots.sections() {
        let format = Format::new(
            FormatKind::new(section.word, LimitId::new(0)),
            section.environment,
        );
        let legal = legal_cards(format, &table);
        for slot in &section.slots {
            let archetype = builtins
                .get(&slot.key)
                .unwrap_or_else(|| panic!("{} is not in the archetype list", slot.key));
            listed.push(slot.key.clone());
            for card in &slot.cards {
                let def = table.get(card.card).unwrap_or_else(|| {
                    panic!(
                        "{}: card {} is not an original card in the card ID table",
                        slot.key,
                        card.card.raw()
                    )
                });
                assert_eq!(
                    table.card_of(card.card.raw()),
                    Some(card.card),
                    "{}: card {} is a printing ID, not an original card ID",
                    slot.key,
                    card.card.raw()
                );
                assert!(
                    def.class == archetype.class || def.class == Class::Neutral,
                    "{}: card {} has class {:?}, not {:?} or neutral",
                    slot.key,
                    card.card.raw(),
                    def.class,
                    archetype.class
                );
                assert!(
                    legal.contains(&card.card),
                    "{}: card {} is not usable in {} from {}",
                    slot.key,
                    card.card.raw(),
                    section.word.as_str(),
                    section.environment
                );
            }
        }
    }
    listed.sort();
    listed.dedup();
    let mut keys: Vec<String> = builtins
        .entries()
        .iter()
        .map(|builtin| builtin.key.clone())
        .collect();
    keys.sort();
    assert_eq!(listed, keys, "every built-in archetype has a row");
}

/// 第10弾リビジョン1の見本24デッキは、候補の先頭が期待どおりの型になる。
/// 見本ディレクトリのファイルと期待値の表が過不足なく対応することも確かめる。
#[test]
fn the_env10_fixture_decks_rank_their_expected_archetype_first() {
    const EXPECTED: [(&str, &str); 24] = [
        ("abyss_aggro", "abyss-aggro"),
        ("abyss_midrange", "abyss-midrange"),
        ("abyss_shakdoh", "abyss-shakdoh"),
        ("dragon_clue", "dragon-ramp"),
        ("dragon_face", "dragon-face"),
        ("dragon_ramp", "dragon-ramp"),
        ("forest_hyphae", "forest-hyphae"),
        ("forest_tempo", "forest-tempo"),
        ("forest_thestae", "forest-thestae"),
        ("haven_amulet", "haven-amulet"),
        ("haven_azvaldt", "haven-amulet"),
        ("haven_kukishiro", "haven-kukishiro"),
        ("haven_rabbit", "haven-rabbit"),
        ("portal_artifact", "portal-artifact"),
        ("portal_cutthroat", "portal-cutthroat"),
        ("portal_fusion", "portal-fusion"),
        ("rune_earth_rite", "rune-earth-rite"),
        ("rune_hand", "rune-hand"),
        ("rune_sephie", "rune-sephie"),
        ("rune_spell_earth_rite", "rune-spell-earth-rite"),
        ("rune_spellboost", "rune-spellboost"),
        ("sword_clue", "sword-clue"),
        ("sword_pirate", "sword-pirate"),
        ("sword_rally", "sword-rally"),
    ];
    let directory = common::root().join("fixtures/decks/env10/r1");
    let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(&directory)
        .expect("the fixture deck directory reads")
        .map(|entry| entry.expect("a directory entry"))
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .map(|path| {
            let file_name = path
                .file_name()
                .expect("a deck file has a name")
                .to_string_lossy()
                .into_owned();
            let name = file_name
                .strip_suffix(".damo")
                .map(str::to_string)
                .unwrap_or(file_name);
            (name, path)
        })
        .collect();
    files.sort_by(|left, right| left.0.cmp(&right.0));
    let mut expected: Vec<(&str, &str)> = EXPECTED.to_vec();
    expected.sort_by(|left, right| left.0.cmp(right.0));
    let actual_names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    let expected_names: Vec<&str> = expected.iter().map(|(name, _)| *name).collect();
    assert_eq!(actual_names, expected_names);

    let builtins = builtin_archetypes();
    let slots = builtin_core_slots();
    let path = temp_store("fixture-decks");
    let store = UserStore::open(&path).expect("the store opens");
    for ((expected_name, expected_key), (_, file_path)) in expected.iter().zip(&files) {
        let file = cardsim_app::load_deck(file_path)
            .unwrap_or_else(|error| panic!("{}: {error}", file_path.display()));
        let format = file.format().expect("the fixture deck has a format");
        let candidates =
            deck_archetype_candidates(&store, &builtins, &slots, &file.deck_list(), format)
                .expect("the candidates read");
        assert_eq!(
            candidates
                .first()
                .and_then(|candidate| candidate.info.key.as_deref()),
            Some(*expected_key),
            "{expected_name}"
        );
    }
    drop(store);
    clean(&path);
}

/// 候補の名前には利用者の変更が反映され、利用者が作った型は候補に含まれない。
/// 候補を求めてもDBの型の行は増えない。
#[test]
fn candidates_use_the_renamed_name_and_write_no_archetype_rows() {
    const LIST: &str = "type-a | sword | 型A | 進化 | 型Aの説明\n\
         type-b | sword | 型B\n";
    let builtins = list(LIST);
    let slots = CoreSlots::parse("[rotation 10.0]\ntype-a 300:3\ntype-b 400:3\n", &builtins)
        .expect("the core slot table reads");
    let path = temp_store("candidates-no-write");
    let store = UserStore::open(&path).expect("the store opens");
    let deck = DeckList::from_entries(Class::Sword, [(CardId::new(300), 3)]);
    let format = Format::rotation(Environment::new(10, 0));
    let candidates = deck_archetype_candidates(&store, &builtins, &slots, &deck, format)
        .expect("the candidates read");
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].info.key.as_deref(), Some("type-a"));
    assert_eq!(candidates[0].info.description.as_deref(), Some("型Aの説明"));
    assert_eq!((candidates[0].matched, candidates[0].total), (3, 3));
    assert!(
        store.archetypes().expect("the rows read").is_empty(),
        "reading candidates writes no archetype rows"
    );

    set_archetype_name(
        &path,
        &builtins,
        &ArchetypeRef::Builtin("type-a".to_string()),
        "付け替えた型",
    )
    .expect("the built-in type is renamed");
    let rows_before = store.archetypes().expect("the rows read").len();
    assert_eq!(rows_before, 1);
    let candidates = deck_archetype_candidates(&store, &builtins, &slots, &deck, format)
        .expect("the candidates read");
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].info.name, "付け替えた型");
    assert_eq!(candidates[0].info.description.as_deref(), Some("型Aの説明"));
    assert_eq!(
        store.archetypes().expect("the rows read").len(),
        rows_before,
        "reading candidates writes no archetype rows"
    );

    let user = insert_archetype(&path, &builtins, Class::Sword, "利用者の型")
        .expect("the user type is added");
    let rows_before = store.archetypes().expect("the rows read").len();
    let candidates = deck_archetype_candidates(&store, &builtins, &slots, &deck, format)
        .expect("the candidates read");
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].info.key.as_deref(), Some("type-a"));
    assert_eq!(
        store.archetypes().expect("the rows read").len(),
        rows_before,
        "reading candidates writes no archetype rows"
    );
    let infos = list_archetypes(&store, &builtins).expect("the list reads");
    assert_eq!(
        infos
            .iter()
            .find(|info| info.id == Some(user))
            .expect("the user type is listed")
            .description,
        None
    );
    drop(store);
    clean(&path);
}
