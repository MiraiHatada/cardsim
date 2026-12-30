//! デッキ一覧の要約と絞り込み。

mod common;

use std::time::Duration;

use cardsim_app::{
    ArchetypeChoice, CardEntry, CardId, Class, DeckArchetypeEdit, DeckArchetypeScope, DeckFilter,
    DeckId, DeckJudgment, DeckList, DeckSummary, DeckTagCount, Format, FormatWord, NewDeck,
    UserStore, add_deck_tag, builtin_archetypes, deck_summaries, deck_tag_choices, newest_format,
    set_deck_archetype, trash_decks,
};
use cardsim_loadout::Environment;

use common::{FIRST_SWORD, OLD_CARD, cards_with_an_old_card, table_cards, temp_db};

fn insert(
    store: &mut UserStore,
    name: &str,
    class: Class,
    format: Format,
    cards: &[(CardId, u32)],
) -> DeckId {
    let rows: Vec<CardEntry> = cards
        .iter()
        .map(|&(id, count)| CardEntry { id, count })
        .collect();
    let mut write = store.write().expect("a transaction");
    let id = write
        .insert_deck(&NewDeck {
            name,
            class,
            format,
            cards: &rows,
        })
        .expect("inserted");
    write.commit().expect("committed");
    id
}

fn ids(summaries: &[DeckSummary]) -> Vec<DeckId> {
    summaries.iter().map(|deck| deck.id).collect()
}

#[test]
fn the_summaries_hold_the_list_columns_in_the_order_of_the_last_save() {
    let cards = cards_with_an_old_card();
    let rotation = cards.format();
    let unlimited = newest_format(FormatWord::Unlimited, cards.table());
    let db = temp_db("deck-list");
    let mut store = UserStore::open(&db).expect("the store opens");
    let first = insert(
        &mut store,
        "first",
        Class::Sword,
        rotation,
        &[(FIRST_SWORD, 3), (OLD_CARD, 1)],
    );
    let second = insert(
        &mut store,
        "second",
        Class::Sword,
        unlimited,
        &[(FIRST_SWORD, 3), (OLD_CARD, 1)],
    );
    let third = insert(&mut store, "", Class::Dragon, rotation, &[]);
    let trashed = insert(&mut store, "gone", Class::Sword, rotation, &[]);
    trash_decks(&db, &[trashed]).expect("trashed");
    add_deck_tag(&db, &[second], "#試す").expect("tagged");
    let builtins = builtin_archetypes();
    set_deck_archetype(
        &db,
        &builtins,
        DeckArchetypeScope::All(second),
        &DeckArchetypeEdit::Chosen {
            archetype: ArchetypeChoice::Named("my type".to_string()),
            variant: None,
        },
    )
    .expect("the type is set");

    // 保存し直した版が新しいので、先頭に来る。
    std::thread::sleep(Duration::from_millis(1100));
    let mut write = store.write().expect("a transaction");
    let list = DeckList::from_entries(Class::Sword, [(FIRST_SWORD, 2)]);
    write.save_deck(first, &list, rotation).expect("saved");
    write.commit().expect("committed");

    let summaries = deck_summaries(&store, &builtins, &cards).expect("the summaries");
    // 残りの2件は保存時刻が同じでもIDの大きい順。
    assert_eq!(ids(&summaries), [first, third, second]);

    let by_id = |id| summaries.iter().find(|deck| deck.id == id).expect("listed");
    let second_summary = by_id(second);
    assert_eq!(second_summary.name, "second");
    assert_eq!(second_summary.class, Class::Sword);
    assert_eq!(second_summary.format, unlimited);
    assert_eq!(second_summary.cards, 4);
    // アンリミテッドでは古いカードも使える。
    assert_eq!(second_summary.judgment, DeckJudgment::Short { missing: 36 });
    assert_eq!(
        second_summary
            .archetype
            .as_ref()
            .map(|tag| tag.name.as_str()),
        Some("my type")
    );
    assert_eq!(second_summary.tags, ["試す"]);
    let third_summary = by_id(third);
    assert_eq!(third_summary.name, "");
    assert_eq!(third_summary.cards, 0);
    assert_eq!(third_summary.archetype, None);

    let first_summary = by_id(first);
    assert!(first_summary.saved_at_seconds > second_summary.saved_at_seconds);
    assert_eq!(
        first_summary.saved_at,
        store
            .local_time(first_summary.saved_at_seconds)
            .expect("local time")
    );
}

#[test]
fn a_summary_is_judged_in_the_newest_format_of_the_word_of_the_deck() {
    let cards = cards_with_an_old_card();
    let db = temp_db("deck-list-judge");
    let mut store = UserStore::open(&db).expect("the store opens");
    let id = insert(
        &mut store,
        "old card",
        Class::Sword,
        Format::rotation(Environment::new(5, 0)),
        &[(OLD_CARD, 1)],
    );
    let summaries = deck_summaries(&store, &builtin_archetypes(), &cards).expect("the summaries");
    assert_eq!(ids(&summaries), [id]);
    assert_eq!(summaries[0].format, cards.format());
    assert!(
        matches!(summaries[0].judgment, DeckJudgment::Unusable { .. }),
        "{:?}",
        summaries[0].judgment
    );
}

#[test]
fn the_newest_judgment_works_with_card_data_rolled_back_to_an_older_environment() {
    let newest = table_cards(None);
    let older = newest
        .clone()
        .for_format(Format::rotation(Environment::new(10, 0)))
        .expect("an older environment");
    let db = temp_db("deck-list-older");
    let mut store = UserStore::open(&db).expect("the store opens");
    insert(
        &mut store,
        "rune",
        Class::Rune,
        newest.format(),
        &[(CardId::new(10_734_110), 3)],
    );
    let summaries = deck_summaries(&store, &builtin_archetypes(), &older).expect("the summaries");
    assert_eq!(summaries[0].format, newest.format());
    assert_eq!(summaries[0].judgment, DeckJudgment::Short { missing: 37 });
}

fn summary(name: &str, class: Class, word: FormatWord, tags: &[&str]) -> DeckSummary {
    let cards = cards_with_an_old_card();
    let db = temp_db(&format!("deck-filter-{name}"));
    let mut store = UserStore::open(&db).expect("the store opens");
    let format = newest_format(word, cards.table());
    let id = insert(&mut store, name, class, format, &[]);
    for tag in tags {
        add_deck_tag(&db, &[id], tag).expect("tagged");
    }
    deck_summaries(&store, &builtin_archetypes(), &cards)
        .expect("the summaries")
        .remove(0)
}

#[test]
fn the_conditions_of_the_list_are_combined_and_the_tags_are_counted() {
    let decks = [
        summary(
            "Ramp dragon",
            Class::Dragon,
            FormatWord::Rotation,
            &["強い", "試す"],
        ),
        summary("剣のデッキ", Class::Sword, FormatWord::Unlimited, &["試す"]),
        summary("おまけ", Class::Sword, FormatWord::Rotation, &[]),
    ];
    let names = |filter: &DeckFilter| -> Vec<&str> {
        decks
            .iter()
            .filter(|deck| filter.matches(deck))
            .map(|deck| deck.name.as_str())
            .collect()
    };
    assert_eq!(names(&DeckFilter::default()).len(), 3);
    let by_word = |word: &str| DeckFilter {
        word: word.to_string(),
        ..DeckFilter::default()
    };
    // 名前かタグに検索語が含まれていればよい。英字の大文字と小文字は区別しない。
    assert_eq!(names(&by_word("RAMP")), ["Ramp dragon"]);
    assert_eq!(names(&by_word("試")), ["Ramp dragon", "剣のデッキ"]);
    let filter = DeckFilter {
        formats: vec![FormatWord::Rotation],
        ..DeckFilter::default()
    };
    assert_eq!(names(&filter), ["Ramp dragon", "おまけ"]);
    let filter = DeckFilter {
        formats: vec![FormatWord::Rotation, FormatWord::Unlimited],
        classes: vec![Class::Sword],
        ..DeckFilter::default()
    };
    assert_eq!(names(&filter), ["剣のデッキ", "おまけ"]);
    let filter = DeckFilter {
        tag: Some("試す".to_string()),
        classes: vec![Class::Sword],
        ..DeckFilter::default()
    };
    assert_eq!(names(&filter), ["剣のデッキ"]);

    assert_eq!(
        deck_tag_choices(&decks),
        [
            DeckTagCount {
                tag: "試す".to_string(),
                decks: 2
            },
            DeckTagCount {
                tag: "強い".to_string(),
                decks: 1
            },
        ]
    );
}
