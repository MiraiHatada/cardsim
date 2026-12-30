//! 編集中のデッキ：カードの追加条件、編集履歴、未保存の変更、保存と版。

mod common;

use cardsim_app::{
    AddRefusal, CardId, Cards, Class, DeckDraft, DeckJudgment, DeckReason, DeckSaveError, Format,
    FormatWord, NewDeck, UserStore, newest_format, trash_decks,
};
use cardsim_cards::{Limit, card_id_table};
use cardsim_core::CardId as Id;
use cardsim_loadout::{Environment, FormatKind, LimitId};

use common::{
    FIRST_SWORD, FIRST_SWORD_PRINTING, OLD_CARD, cards_with_an_old_card, table_cards, temp_db,
};

const DRAGON: CardId = CardId::new(201);
const TOKEN: CardId = CardId::new(902);
/// カードIDテーブルに無いID。
const UNKNOWN: CardId = CardId::new(777_777);
const SECOND_SWORD: CardId = CardId::new(102);
const THIRD_SWORD: CardId = CardId::new(103);

fn open(name: &str) -> (std::path::PathBuf, UserStore) {
    let db = temp_db(name);
    let store = UserStore::open(&db).expect("the store opens");
    (db, store)
}

fn unlimited(cards: &Cards) -> Cards {
    let format = newest_format(FormatWord::Unlimited, cards.table());
    cards
        .clone()
        .for_format(format)
        .expect("the newest unlimited")
}

fn add_times(draft: &mut DeckDraft, cards: &Cards, card: CardId, times: usize) {
    for _ in 0..times {
        draft.add(cards, card).expect("the card can be added");
    }
}

/// カードIDと枚数の組をカードID順に並べる。
fn contents(draft: &DeckDraft) -> Vec<(u32, u64)> {
    draft
        .list()
        .entries()
        .map(|(card, count)| (card.raw(), count))
        .collect()
}

#[test]
fn a_card_is_refused_for_the_format_the_class_or_the_limit() {
    let cards = cards_with_an_old_card();
    let mut draft = DeckDraft::new(Class::Sword, cards.format());
    for card in [TOKEN, UNKNOWN, OLD_CARD] {
        assert_eq!(
            draft.add(&cards, card),
            Err(AddRefusal::Unavailable),
            "{card}"
        );
    }
    assert_eq!(draft.add(&cards, DRAGON), Err(AddRefusal::WrongClass));
    add_times(&mut draft, &cards, FIRST_SWORD, 3);
    assert_eq!(
        draft.add(&cards, FIRST_SWORD),
        Err(AddRefusal::Limit { limit: 3 })
    );
    // 別の印刷で足しても、同じカードとして数える。
    assert_eq!(
        draft.add(&cards, FIRST_SWORD_PRINTING),
        Err(AddRefusal::Limit { limit: 3 })
    );
    assert_eq!(contents(&draft), [(101, 3)]);
}

static CAPS: &[(Id, u8)] = &[(Id::new(101), 0), (Id::new(102), 1), (Id::new(103), 2)];
static LIMITS: &[Limit] = &[Limit {
    id: LimitId::new(1),
    applied_on: "2000-01-01",
    caps: CAPS,
}];

#[test]
fn a_limits_list_lowers_the_cap_and_a_banned_card_is_unusable() {
    let base = cards_with_an_old_card().with_limits(LIMITS);
    let environment = base.data_environment();
    let free = base
        .clone()
        .for_format(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(0),
            },
            environment,
        ))
        .expect("no limits yet");
    let limited = base
        .for_format(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(1),
            },
            environment,
        ))
        .expect("the list is in the data");

    let mut draft = DeckDraft::new(Class::Sword, limited.format());
    assert_eq!(
        draft.add(&limited, FIRST_SWORD),
        Err(AddRefusal::Unavailable),
        "a banned card cannot be used"
    );
    add_times(&mut draft, &limited, SECOND_SWORD, 1);
    assert_eq!(
        draft.add(&limited, SECOND_SWORD),
        Err(AddRefusal::Limit { limit: 1 })
    );
    add_times(&mut draft, &limited, THIRD_SWORD, 2);
    assert_eq!(
        draft.add(&limited, THIRD_SWORD),
        Err(AddRefusal::Limit { limit: 2 })
    );

    // 一覧が出る前に入れたカードは、形式を変えても残り、使えないカードになる。
    let mut old = DeckDraft::new(Class::Sword, free.format());
    add_times(&mut old, &free, FIRST_SWORD, 2);
    add_times(&mut old, &free, SECOND_SWORD, 1);
    old.set_format(&limited);
    let view = old.view(&limited);
    let DeckJudgment::Unusable { reasons, .. } = &view.judgment else {
        panic!("a banned card: {:?}", view.judgment);
    };
    assert_eq!(
        reasons.as_slice(),
        [DeckReason::Unavailable { copies: 2 }],
        "a banned card is not reported twice"
    );
    let unusable: Vec<(CardId, bool)> = view
        .rows
        .iter()
        .map(|row| (row.card, row.unusable))
        .collect();
    assert_eq!(unusable, [(FIRST_SWORD, true), (SECOND_SWORD, false)]);
    assert_eq!(old.remove_unusable(&limited), 2);
    assert_eq!(contents(&old), [(102, 1)]);
}

/// 禁止・制限の一覧に欠番があれば、その連番を指定した形式は選べない。
#[test]
fn a_format_with_a_serial_missing_from_the_limits_list_cannot_be_chosen() {
    static ONLY_THE_SECOND: &[Limit] = &[Limit {
        id: LimitId::new(2),
        applied_on: "2000-01-01",
        caps: CAPS,
    }];
    let cards = cards_with_an_old_card().with_limits(ONLY_THE_SECOND);
    let environment = cards.data_environment();
    let chosen = |serial| {
        cards.clone().for_format(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(serial),
            },
            environment,
        ))
    };
    assert!(chosen(2).is_ok());
    assert!(chosen(1).is_err());
}

#[test]
#[should_panic(expected = "the limits list must hold the serial of the chosen format")]
fn the_limits_list_of_the_chosen_format_cannot_be_taken_away() {
    let cards = cards_with_an_old_card().with_limits(LIMITS);
    let format = Format::new(
        FormatKind::Unlimited {
            limits: LimitId::new(1),
        },
        cards.data_environment(),
    );
    let _ = cards
        .for_format(format)
        .expect("the list is in the data")
        .with_limits(&[]);
}

/// 40枚のロイヤルのデッキに1枚足す。
fn forty_one(cards: &Cards) -> DeckDraft {
    let mut draft = DeckDraft::new(Class::Sword, cards.format());
    let deck = &cardsim_testcards::decks()[0];
    for &(card, count) in &deck.cards {
        add_times(&mut draft, cards, card, count);
    }
    assert_eq!(draft.total(), 40);
    let spare = [
        101, 102, 103, 104, 105, 106, 107, 301, 302, 303, 401, 402, 403, 404,
    ]
    .map(CardId::new)
    .into_iter()
    .find(|&card| draft.clone().add(cards, card).is_ok())
    .expect("some card has a free copy");
    draft.add(cards, spare).expect("the 41st card is allowed");
    draft
}

#[test]
fn the_forty_first_card_can_be_added_but_the_deck_cannot_be_saved() {
    let cards = common::test_cards();
    let mut draft = forty_one(&cards);
    assert_eq!(draft.total(), 41);
    let view = draft.view(&cards);
    assert!(matches!(view.judgment, DeckJudgment::Unusable { .. }));
    assert_eq!(view.judgment.excess(), 1);

    let (_, mut store) = open("draft-41");
    let before = draft.clone();
    let error = draft
        .save(&mut store, &cards)
        .expect_err("41 cards cannot be saved");
    assert_eq!(error, DeckSaveError::Unusable(view.judgment));
    assert_eq!(draft, before);
    assert!(store.list_decks().expect("listed").is_empty());
}

#[test]
fn a_refused_save_changes_neither_the_store_nor_the_draft() {
    let cards = cards_with_an_old_card();
    let (db, mut store) = open("draft-refused");
    let mut draft = DeckDraft::new(Class::Sword, cards.format());
    add_times(&mut draft, &cards, FIRST_SWORD, 2);
    draft
        .save(&mut store, &cards)
        .expect("a short deck is saved");
    let id = draft.id().expect("saved");

    // 古いカードは、形式を変えると使えなくなる。
    let unlimited = unlimited(&cards);
    draft.set_format(&unlimited);
    add_times(&mut draft, &unlimited, OLD_CARD, 1);
    draft.set_format(&cards);
    let before = draft.clone();
    let error = draft
        .save(&mut store, &cards)
        .expect_err("an unusable card cannot be saved");
    assert!(matches!(error, DeckSaveError::Unusable(_)), "{error:?}");
    assert_eq!(draft, before);
    assert_eq!(store.deck_versions(id).expect("versions").len(), 1);

    // DBの誤りは、判定と分けて返す。
    trash_decks(&db, &[id]).expect("trashed");
    let mut usable = DeckDraft::open(
        &store.deck(id).expect("read").expect("the deck"),
        cards.table(),
    );
    add_times(&mut usable, &cards, FIRST_SWORD, 1);
    let before = usable.clone();
    let error = usable
        .save(&mut store, &cards)
        .expect_err("a trashed deck cannot be saved");
    assert!(matches!(error, DeckSaveError::Store(_)), "{error:?}");
    assert_eq!(usable, before);
    assert_eq!(store.deck_versions(id).expect("versions").len(), 1);
}

#[test]
fn saving_and_undoing_tell_whether_there_are_unsaved_changes() {
    let cards = cards_with_an_old_card();
    let (_, mut store) = open("draft-unsaved");
    let mut draft = DeckDraft::new(Class::Sword, cards.format());
    assert!(!draft.is_unsaved(), "an empty new deck");
    add_times(&mut draft, &cards, FIRST_SWORD, 1);
    assert!(draft.is_unsaved());
    draft.set_name("  my deck ");
    draft.save(&mut store, &cards).expect("saved");
    assert!(!draft.is_unsaved());
    assert_eq!(draft.name(), "my deck");
    let id = draft.id().expect("saved");
    assert_eq!(
        store.deck(id).expect("read").expect("the deck").name(),
        "my deck"
    );

    add_times(&mut draft, &cards, SECOND_SWORD, 1);
    assert!(draft.is_unsaved());
    assert!(draft.undo());
    assert!(!draft.is_unsaved(), "the contents are the saved ones again");

    // 保存しても編集履歴は残る。直前の追加を取り消すと未保存の変更が生じる。
    assert!(draft.redo());
    draft.save(&mut store, &cards).expect("saved");
    assert_eq!(store.deck_versions(id).expect("versions").len(), 2);
    assert!(draft.can_undo());
    assert!(draft.undo());
    assert!(draft.is_unsaved());
}

#[test]
fn a_deck_with_no_cards_is_saved_without_a_name() {
    let cards = cards_with_an_old_card();
    let (_, mut store) = open("draft-empty");
    let mut draft = DeckDraft::new(Class::Sword, cards.format());
    draft
        .save(&mut store, &cards)
        .expect("an empty deck is saved");
    let stored = store
        .deck(draft.id().expect("saved"))
        .expect("read")
        .expect("the deck");
    assert_eq!(stored.name(), "");
    assert!(stored.file.deck.cards.is_empty());
    assert!(!draft.is_unsaved());
}

#[test]
fn changing_only_the_environment_is_not_an_unsaved_change() {
    let newest = table_cards(None);
    let older = newest
        .clone()
        .for_format(Format::rotation(Environment::new(10, 1)))
        .expect("an older environment");
    // 第10弾と最新のローテーションで使える第7弾のウィッチ・フォロワー。
    let card = CardId::new(10_734_110);
    let (_, mut store) = open("draft-environment");
    let mut draft = DeckDraft::new(Class::Rune, newest.format());
    add_times(&mut draft, &newest, card, 1);
    draft.save(&mut store, &newest).expect("saved");

    draft.set_format(&older);
    assert_eq!(draft.format(), older.format());
    assert!(!draft.is_unsaved());
    draft.save(&mut store, &older).expect("saved");
    let id = draft.id().expect("saved");
    assert_eq!(store.deck_versions(id).expect("versions").len(), 1);
    // 版が増えないので、組んだときの環境は最新の版のまま。
    assert_eq!(draft.built_environment(), Some(newest.data_environment()));
}

#[test]
fn opening_a_stored_deck_uses_the_newest_format_and_reports_the_changes_since_built() {
    let cards = table_cards(None);
    let table = card_id_table();
    let card = CardId::new(10_734_110);
    let (_, mut store) = open("draft-open");
    let built = Environment::new(10, 0);
    let mut write = store.write().expect("a transaction");
    let id = write
        .insert_deck(&NewDeck {
            name: "old deck",
            class: Class::Rune,
            format: Format::rotation(built),
            cards: &[cardsim_app::CardEntry { id: card, count: 2 }],
        })
        .expect("inserted");
    write.commit().expect("committed");

    let stored = store.deck(id).expect("read").expect("the deck");
    let draft = DeckDraft::open(&stored, &table);
    assert_eq!(draft.id(), Some(id));
    assert_eq!(draft.name(), "old deck");
    assert_eq!(draft.class(), Class::Rune);
    assert_eq!(draft.format(), newest_format(FormatWord::Rotation, &table));
    assert_eq!(draft.built_environment(), Some(built));
    assert!(!draft.is_unsaved());
    assert!(!draft.can_undo());
    draft.view(&cards);
    // 第10弾のリビジョン1で、コストが7から6になった。
    let changes = draft.changes_since_built(&table);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(changes[0].id, card);
    assert_eq!(changes[0].cost, Some((7, 6)));

    assert!(
        DeckDraft::new(Class::Rune, cards.format())
            .changes_since_built(&table)
            .is_empty()
    );
}

#[test]
fn opening_a_deck_gathers_printing_ids_and_keeps_unknown_ids_as_unusable_cards() {
    let cards = cards_with_an_old_card();
    let (_, mut store) = open("draft-printings");
    let mut write = store.write().expect("a transaction");
    let entry = |id: CardId, count| cardsim_app::CardEntry { id, count };
    let id = write
        .insert_deck(&NewDeck {
            name: "from the past",
            class: Class::Sword,
            format: cards.format(),
            cards: &[
                entry(FIRST_SWORD, 1),
                entry(FIRST_SWORD_PRINTING, 2),
                entry(UNKNOWN, 1),
            ],
        })
        .expect("inserted");
    write.commit().expect("committed");

    let stored = store.deck(id).expect("read").expect("the deck");
    let mut draft = DeckDraft::open(&stored, cards.table());
    assert_eq!(contents(&draft), [(101, 3), (777_777, 1)]);
    assert!(!draft.is_unsaved());
    let unusable: Vec<(CardId, bool)> = draft
        .view(&cards)
        .rows
        .iter()
        .map(|row| (row.card, row.unusable))
        .collect();
    assert_eq!(unusable, [(UNKNOWN, true), (FIRST_SWORD, false)]);
    assert_eq!(draft.remove_unusable(&cards), 1);
    assert_eq!(contents(&draft), [(101, 3)]);
}

/// カードの追加、形式の変更、版の復元、一括削除を順に行い、1操作ずつすべて取り消してからやり直す。
#[test]
fn undo_and_redo_walk_every_stage() {
    let rotation = cards_with_an_old_card();
    let unlimited = unlimited(&rotation);
    let (_, mut store) = open("draft-undo");
    // ローテーションで使えない古いカードを含む版を作るため、検査を通さずDBに直接保存する。
    let mut write = store.write().expect("a transaction");
    let entry = |id: CardId, count| cardsim_app::CardEntry { id, count };
    let id = write
        .insert_deck(&NewDeck {
            name: "stages",
            class: Class::Sword,
            format: rotation.format(),
            cards: &[entry(FIRST_SWORD, 3), entry(OLD_CARD, 2)],
        })
        .expect("inserted");
    write.commit().expect("committed");
    let stored = store.deck(id).expect("read").expect("the deck");
    let version = store
        .deck_version(stored.version_id)
        .expect("read")
        .expect("version 1");
    let mut draft = DeckDraft::open(&stored, rotation.table());

    let rotation_format = rotation.format();
    let unlimited_format = unlimited.format();
    let stages: [(Format, &[(u32, u64)]); 5] = [
        (rotation_format, &[(101, 3), (304, 2)]),
        (rotation_format, &[(101, 3), (102, 1), (304, 2)]),
        (unlimited_format, &[(101, 3), (102, 1), (304, 2)]),
        (rotation_format, &[(101, 3), (304, 2)]),
        (rotation_format, &[(101, 3)]),
    ];
    let check = |draft: &DeckDraft, stage: usize| {
        let (format, cards) = stages[stage];
        assert_eq!(draft.format(), format, "stage {stage}");
        assert_eq!(contents(draft), cards, "stage {stage}");
    };

    check(&draft, 0);
    draft.add(&rotation, SECOND_SWORD).expect("added");
    check(&draft, 1);
    draft.set_format(&unlimited);
    check(&draft, 2);
    draft.restore_version(&version, unlimited.table());
    // アンリミテッドからローテーションの版に戻すと、最新のローテーションになる。
    check(&draft, 3);
    assert_eq!(draft.remove_unusable(&rotation), 2);
    check(&draft, 4);

    for stage in (0..4).rev() {
        assert!(draft.undo());
        check(&draft, stage);
    }
    assert!(!draft.undo());
    for stage in 1..5 {
        assert!(draft.redo());
        check(&draft, stage);
    }
    assert!(!draft.redo());
}

#[test]
fn restoring_a_version_of_the_same_word_keeps_the_current_format() {
    let newest = table_cards(None);
    let older = newest
        .clone()
        .for_format(Format::rotation(Environment::new(10, 1)))
        .expect("an older environment");
    let card = CardId::new(10_734_110);
    let (_, mut store) = open("draft-restore-format");
    let mut draft = DeckDraft::new(Class::Rune, older.format());
    add_times(&mut draft, &older, card, 1);
    draft.save(&mut store, &older).expect("saved");
    let id = draft.id().expect("saved");
    let version = store.deck_versions(id).expect("versions")[0].clone();

    draft.set_format(&newest);
    draft.restore_version(&version, newest.table());
    assert_eq!(draft.format(), newest.format());
    assert_eq!(draft.copies(card), 1);
    assert!(draft.undo(), "only the format change made a stage");
    assert_eq!(draft.format(), older.format());
}

#[test]
fn an_operation_that_changes_nothing_makes_no_stage_and_a_new_one_drops_the_redo() {
    let cards = cards_with_an_old_card();
    let mut draft = DeckDraft::new(Class::Sword, cards.format());
    assert!(!draft.remove(FIRST_SWORD));
    draft.set_format(&cards);
    assert_eq!(draft.remove_unusable(&cards), 0);
    assert!(draft.add(&cards, DRAGON).is_err());
    assert!(!draft.can_undo());

    add_times(&mut draft, &cards, FIRST_SWORD, 2);
    assert!(draft.undo());
    assert!(draft.can_redo());
    add_times(&mut draft, &cards, SECOND_SWORD, 1);
    assert!(!draft.can_redo());

    // 1枚抜くと1段。0枚になったカードは中身から消える。
    assert!(draft.remove(SECOND_SWORD));
    assert_eq!(contents(&draft), [(101, 1)]);
}

#[test]
#[should_panic(expected = "the card data must be built for the format of the deck")]
fn card_data_of_another_format_is_a_mistake_of_the_caller() {
    let cards = cards_with_an_old_card();
    let other = unlimited(&cards);
    let draft = DeckDraft::new(Class::Sword, cards.format());
    draft.view(&other);
}
