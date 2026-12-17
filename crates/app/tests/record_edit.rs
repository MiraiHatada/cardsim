//! 記録の欄を直す口と、選ぶ欄の選択肢。

use std::path::{Path, PathBuf};

use cardsim_app::{
    BulkEdit, BulkSummary, BulkTag, CardEntry, CardId, Cards, Class, DeckId, DeckList, DeckSave,
    DeckVersionId, Environment, Format, GameSetup, MatchKind, NewDeck, PlayerId, RecordEdit,
    RecordId, RecordLibrary, Seat, SeatPlayer, Session, UserStore, bulk_deck_choices, bulk_summary,
    delete_record, edit_record, edit_records, empty_trash, record_choices, restore_records,
};

mod common;

/// 自作のカードで数手進めた記録。
fn record(cards: &Cards, seed: u64, actions: usize) -> cardsim_kamo::Record {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let players = [
        cardsim_app::deck_player(&sword, "greedy"),
        cardsim_app::deck_player(&dragon, "human"),
    ];
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    );
    let mut session = Session::start(cards, setup).expect("valid decks");
    let mut agent = cardsim_eumenides::RandomAgent::new(seed ^ 0x77);
    for _ in 0..actions {
        if session.is_over() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    session.to_record(cards).expect("the record writes")
}

/// テストのDB。`name` ごとに分ける。
fn temp_store(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("cardsim-record-edit-{}-{name}", std::process::id()));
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

/// 原文を入れてIDを返す。
fn insert(store: &mut UserStore, text: &str) -> RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(text).expect("the record is inserted");
    write.commit().expect("the write commits");
    id
}

/// デッキを入れて、そのIDと版1のIDを返す。カードの中身は選択肢に影響しないので空にする。
fn add_deck(store: &mut UserStore, name: &str, class: Class) -> (DeckId, DeckVersionId) {
    let cards: [CardEntry; 0] = [];
    let format = Format::rotation(Environment::new(10, 0));
    let id = {
        let mut write = store.write().expect("the write starts");
        let id = write
            .insert_deck(&NewDeck {
                name,
                class,
                format,
                cards: &cards,
            })
            .expect("the deck is inserted");
        write.commit().expect("the write commits");
        id
    };
    let version = store
        .deck(id)
        .expect("the deck reads")
        .expect("the deck is stored")
        .version_id;
    (id, version)
}

/// 記録 `id` の、一覧の要約。
fn summary(store: &UserStore, id: RecordId) -> cardsim_app::RecordSummary {
    RecordLibrary::open(store, &cardsim_app::BuiltinArchetypes::default())
        .records
        .into_iter()
        .find(|summary| summary.id == id)
        .expect("the record is listed")
}

/// 選んだ記録から作る、まとめて直す欄の要約。
fn bulk(store: &UserStore, ids: &[RecordId]) -> BulkSummary {
    let library = RecordLibrary::open(store, &cardsim_app::BuiltinArchetypes::default());
    let chosen: Vec<&cardsim_app::RecordSummary> = library
        .records
        .iter()
        .filter(|summary| ids.contains(&summary.id))
        .collect();
    bulk_summary(&chosen)
}

/// 先攻を「自分」にした記録で、後攻を「自分」にすると、先攻は「決めない」になる。
/// 自分の席から見た勝敗も、後攻から見た結果に変わる。
#[test]
fn the_self_seat_moves_to_the_seat_that_picks_it() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5))
        .replace("result unfinished", "result first-wins");
    let path = temp_store("self-seat");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the first seat is the user");
    let before = summary(&store, id);
    assert_eq!(before.self_seat, Some(Seat::First));
    assert_eq!(before.self_won(), Some(true));

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::Second,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the second seat is the user");
    let after = summary(&store, id);
    assert_eq!(
        after.self_seat,
        Some(Seat::Second),
        "the first seat goes back to no player"
    );
    assert_eq!(
        after.self_won(),
        Some(false),
        "the outcome is read from the second seat"
    );
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.entry.player_ids, [None, Some(PlayerId::SELF)]);
    assert_eq!(stored.text, text, "the original text is unchanged");
    clean(&path);
}

/// 先攻に名前を当てた記録で後攻を「自分」にしても、先攻の名前は消えない。
#[test]
fn naming_the_self_seat_keeps_a_named_player_in_the_other_seat() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("self-keeps-name");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::Named("Alice".to_string()),
        },
    )
    .expect("the name is written");
    let alice = store
        .players()
        .expect("the players read")
        .iter()
        .find(|player| player.name.as_deref() == Some("Alice"))
        .expect("Alice is added")
        .id;

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::Second,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the second seat is the user");
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(
        stored.entry.player_ids,
        [Some(alice), Some(PlayerId::SELF)],
        "the named player stays in the other seat"
    );
    let summary = summary(&store, id);
    assert_eq!(summary.self_seat, Some(Seat::Second));
    clean(&path);
}

/// 名前を書く：新しい名前は作る、前後に空白のある同じ名前は同じ人になる、空は誤りでプレイヤーが増えない。
#[test]
fn a_written_name_reuses_the_player_with_the_same_trimmed_name() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("write-name");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::Named("Alice".to_string()),
        },
    )
    .expect("the name is written");
    let players = store.players().expect("the players read");
    assert_eq!(players.len(), 3, "the user, the unnamed player, and Alice");
    let alice = players
        .iter()
        .find(|player| player.name.as_deref() == Some("Alice"))
        .expect("Alice is added")
        .id;

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::Second,
            player: SeatPlayer::Named("  Alice  ".to_string()),
        },
    )
    .expect("the trimmed name finds Alice");
    let summary = summary(&store, id);
    assert_eq!(
        summary.players.each_ref().map(|player| player.player_id),
        [Some(alice), Some(alice)],
        "both seats are the same player"
    );
    assert_eq!(store.players().expect("the players read").len(), 3);

    // 空の名前は誤りで、プレイヤーも席も増えない。
    let error = edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Player {
            seat: Seat::Second,
            player: SeatPlayer::Named("   ".to_string()),
        },
    )
    .expect_err("an empty name is refused");
    assert!(error.contains("empty"), "{error}");
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.entry.player_ids, [Some(alice), Some(alice)]);
    assert_eq!(store.players().expect("the players read").len(), 3);
    clean(&path);
}

/// 途中で失敗したら何も変わらない：無い記録に新しい名前を書いても、プレイヤーが増えない。
#[test]
fn a_failed_edit_leaves_no_new_player() {
    let path = temp_store("failed-edit");
    let store = UserStore::open(&path).expect("the store opens");
    let error = edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        RecordId::new(999),
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::Named("Ghost".to_string()),
        },
    )
    .expect_err("the record does not exist");
    assert!(error.contains("999"), "{error}");
    assert_eq!(
        store.players().expect("the players read").len(),
        2,
        "only the user and the unnamed player are left"
    );
    clean(&path);
}

/// 選択肢：どの記録にも当たっていない名前は出ない。
/// プレイヤーは「自分」と、当たっている名前の昇順。
#[test]
fn the_choices_leave_out_players_that_are_not_on_any_record() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("player-choices");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let alice = {
        let mut write = store.write().expect("the write starts");
        let player = write.insert_player("Alice").expect("Alice is added");
        write
            .set_record_player(first, Seat::First, Some(player))
            .expect("Alice sits in the first record");
        write.commit().expect("the write commits");
        player
    };
    let unbound = {
        let mut write = store.write().expect("the write starts");
        let player = write.insert_player("Zed").expect("Zed is added");
        write.commit().expect("the write commits");
        player
    };
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let choices = record_choices(
        &store,
        &cardsim_app::BuiltinArchetypes::default(),
        &library,
        Some(second),
    )
    .expect("the choices read");
    let players: Vec<(PlayerId, Option<String>)> = choices
        .players
        .iter()
        .map(|player| (player.id, player.name.clone()))
        .collect();
    assert_eq!(
        players,
        [(PlayerId::SELF, None), (alice, Some("Alice".to_string()))],
        "the user, then the names on a record"
    );
    assert!(
        !choices.players.iter().any(|player| player.id == unbound),
        "a name on no record is not offered"
    );
    clean(&path);
}

/// デッキの選択肢は席のクラスだけ。ごみ箱のデッキは選択肢に出ないが、結んである版の名前は一覧に出る。
#[test]
fn the_deck_choices_keep_the_seat_class_and_show_bound_versions_of_trashed_decks() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("deck-choices");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    let (dragon, dragon_version) = add_deck(&mut store, "連携", Class::Dragon);
    let (trashed, trashed_version) = add_deck(&mut store, "古いロイヤル", Class::Sword);
    let (sword, _) = add_deck(&mut store, "ランプ", Class::Sword);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_deck_version(id, Seat::First, Some(trashed_version))
            .expect("the first seat binds the sword deck");
        write.commit().expect("the write commits");
    }
    store.trash_deck(trashed).expect("the deck is trashed");
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let row = library
        .records
        .iter()
        .find(|summary| summary.id == id)
        .expect("the record is listed");
    assert_eq!(
        row.players[0].deck_version.as_ref().map(|link| (
            link.deck_name.as_str(),
            link.number,
            link.deleted
        )),
        Some(("古いロイヤル", 1, true)),
        "a trashed deck keeps its name and says it is in the trash"
    );

    let choices = record_choices(
        &store,
        &cardsim_app::BuiltinArchetypes::default(),
        &library,
        Some(id),
    )
    .expect("the choices read");
    let first: Vec<&str> = choices
        .deck_choices(0)
        .iter()
        .map(|deck| deck.name.as_str())
        .collect();
    let second: Vec<&str> = choices
        .deck_choices(1)
        .iter()
        .map(|deck| deck.name.as_str())
        .collect();
    assert_eq!(first, ["ランプ"], "the first seat has the sword class");
    assert_eq!(second, ["連携"], "the second seat has the dragon class");
    assert_eq!(
        choices.deck_choices(0)[0].versions.len(),
        1,
        "the sword decks are separate"
    );
    assert!(
        choices
            .deck_choices(0)
            .iter()
            .all(|deck| deck.id != dragon && deck.id != trashed),
        "other classes and trashed decks are left out"
    );
    let _ = (dragon_version, sword);
    clean(&path);
}

/// デッキの版は番号の新しい順に並び、デッキを選ぶと結ぶのは番号の大きい版。
#[test]
fn the_deck_versions_are_listed_newest_first() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("deck-versions");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    let (sword, first_version) = add_deck(&mut store, "ランプ", Class::Sword);
    let second_version = {
        let mut write = store.write().expect("the write starts");
        let saved = write
            .save_deck(
                sword,
                &DeckList::from_entries(Class::Sword, [(CardId::new(1), 1)]),
                Format::rotation(Environment::new(10, 0)),
            )
            .expect("the second version saves");
        write.commit().expect("the write commits");
        match saved {
            DeckSave::Saved(version) => version,
            DeckSave::Unchanged(_) => panic!("other cards make a new version"),
        }
    };
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let choices = record_choices(
        &store,
        &cardsim_app::BuiltinArchetypes::default(),
        &library,
        Some(id),
    )
    .expect("the choices read");
    let deck = &choices.deck_choices(0)[0];
    let versions: Vec<(DeckVersionId, u32)> = deck
        .versions
        .iter()
        .map(|version| (version.id, version.number))
        .collect();
    assert_eq!(versions, [(second_version, 2), (first_version, 1)]);
    assert_eq!(deck.latest(), Some(second_version));
    clean(&path);
}

/// タグ：「#大会前」と「大会前」は同じタグになる。ほかから足されたタグを消さない。
#[test]
fn tags_are_shared_between_records_and_come_from_the_store() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("tags");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        first,
        &RecordEdit::TagAdd("#大会前".to_string()),
    )
    .expect("the first record takes the tag");
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let choices = record_choices(
        &store,
        &cardsim_app::BuiltinArchetypes::default(),
        &library,
        Some(second),
    )
    .expect("the choices read");
    assert_eq!(
        choices.tags,
        ["大会前"],
        "the tag of another record is offered once, without the hash"
    );
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        second,
        &RecordEdit::TagAdd("大会前".to_string()),
    )
    .expect("the second record takes the same tag");
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let choices = record_choices(
        &store,
        &cardsim_app::BuiltinArchetypes::default(),
        &library,
        Some(second),
    )
    .expect("the choices read");
    assert!(
        choices.tags.is_empty(),
        "the selected record's tags are left out"
    );
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        first,
        &RecordEdit::TagRemove("#大会前".to_string()),
    )
    .expect("the first record drops the tag");
    let second_row = summary(&store, second);
    assert_eq!(
        second_row.tags,
        ["大会前"],
        "the tag added to the other record survives"
    );
    clean(&path);
}

/// 名前は前後の空白を落とす。空にすると `None` に戻る。
#[test]
fn the_name_is_trimmed_and_an_empty_name_is_cleared() {
    let cards = common::test_cards();
    let path = temp_store("name");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(
        &mut store,
        &cardsim_kamo::write_record(&record(&cards, 7, 5)),
    );
    let key = |name: &str| RecordEdit::Name(Some(name.to_string()));
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &key("  決勝  "),
    )
    .expect("the name is written");
    assert_eq!(summary(&store, id).name.as_deref(), Some("決勝"));
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Name(None),
    )
    .expect("the name is cleared");
    assert_eq!(summary(&store, id).name, None);
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &key(""),
    )
    .expect("an empty name is no name");
    assert_eq!(summary(&store, id).name, None);
    clean(&path);
}

/// 対戦の種類・メモ・デッキの版を直しても、原文は1文字も変わらない。
#[test]
fn an_edit_never_changes_the_original_text() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("original");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    let (_, version) = add_deck(&mut store, "ランプ", Class::Sword);
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::MatchKind(MatchKind::Tournament),
    )
    .expect("the kind changes");
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::Memo("memo\nline".to_string()),
    )
    .expect("the memo changes");
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        id,
        &RecordEdit::DeckVersion {
            seat: Seat::First,
            version: Some(version),
        },
    )
    .expect("the deck version changes");
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.text, text);
    assert_eq!(stored.entry.match_kind, MatchKind::Tournament);
    assert_eq!(stored.entry.memo, "memo\nline");
    assert_eq!(stored.entry.deck_version_ids[0], Some(version));
    clean(&path);
}

/// 一覧のデッキの欄は、結んだ版があればデッキ名と版の番号を出す。
#[test]
fn the_list_shows_the_bound_deck_with_its_version() {
    let cards = common::test_cards();
    let db = temp_store("deck-cell");
    let mut store = UserStore::open(&db).expect("the store opens");
    let (_, version) = add_deck(&mut store, "ランプ", Class::Dragon);
    let record = insert(
        &mut store,
        &cardsim_kamo::write_record(&record(&cards, 7, 3)),
    );
    let mut write = store.write().expect("the write starts");
    write
        .set_record_deck_version(record, Seat::Second, Some(version))
        .expect("the version binds");
    write.commit().expect("the write commits");
    let row = summary(&store, record);
    let cell = cardsim_app::Labels::JA.record_deck_cell(&row.players[1]);
    assert_eq!(cell.text, "ランプ v1");
    assert!(!cell.muted, "the bound deck is known");
    clean(&db);
}

/// 「不明」は、両方の席に当ててよい。
#[test]
fn the_unnamed_player_can_be_bound_to_both_seats() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("unnamed-both");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);

    for seat in [Seat::First, Seat::Second] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::Player {
                seat,
                player: SeatPlayer::Player(PlayerId::UNKNOWN),
            },
        )
        .expect("the unnamed player is bound");
    }
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(
        stored.entry.player_ids,
        [Some(PlayerId::UNKNOWN), Some(PlayerId::UNKNOWN)],
        "both seats are the unnamed player"
    );
    clean(&path);
}

/// 新しい名前に決まった行の呼び名を書くと、別のプレイヤーを作らずにその行を当てる。
#[test]
fn writing_the_unnamed_label_binds_the_unnamed_player() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("unnamed-label");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    let before = store.players().expect("the players read").len();

    for (seat, name) in [(Seat::First, " 不明 "), (Seat::Second, "Unknown")] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::Player {
                seat,
                player: SeatPlayer::Named(name.to_string()),
            },
        )
        .expect("the label is accepted");
    }
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(
        stored.entry.player_ids,
        [Some(PlayerId::UNKNOWN), Some(PlayerId::UNKNOWN)],
        "both labels bind the fixed row"
    );
    assert_eq!(
        store.players().expect("the players read").len(),
        before,
        "no player named after the label is made"
    );
    clean(&path);
}

/// まとめて直すと、選んだ記録すべての種類が変わり、原文は1文字も変わらない。
#[test]
fn a_bulk_kind_edit_reaches_every_chosen_record() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-kind");
    let mut store = UserStore::open(&path).expect("the store opens");
    let ids: Vec<RecordId> = (0..3).map(|_| insert(&mut store, &text)).collect();

    edit_records(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        &ids,
        &BulkEdit::MatchKind(MatchKind::Tournament),
    )
    .expect("the kind changes on every record");
    for id in &ids {
        let stored = store
            .record(*id)
            .expect("the record reads")
            .expect("the record is stored");
        assert_eq!(stored.entry.match_kind, MatchKind::Tournament);
        assert_eq!(stored.text, text, "the original text is unchanged");
    }
    clean(&path);
}

/// タグはまとめて足しても重ならず、まとめて外すと選んだ記録だけから消える。
#[test]
fn the_bulk_tags_are_added_once_and_removed_from_every_chosen_record() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-tags");
    let mut store = UserStore::open(&path).expect("the store opens");
    let ids: Vec<RecordId> = (0..3).map(|_| insert(&mut store, &text)).collect();

    for _ in 0..2 {
        edit_records(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            &ids,
            &BulkEdit::TagAdd("#大会前".to_string()),
        )
        .expect("the tag is added");
    }
    for id in &ids {
        assert_eq!(
            summary(&store, *id).tags,
            ["大会前"],
            "the tag is not added twice"
        );
    }

    edit_records(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        &ids[..2],
        &BulkEdit::TagRemove("大会前".to_string()),
    )
    .expect("the tag is removed from the chosen records");
    assert!(summary(&store, ids[0]).tags.is_empty());
    assert!(summary(&store, ids[1]).tags.is_empty());
    assert_eq!(
        summary(&store, ids[2]).tags,
        ["大会前"],
        "the record left out keeps the tag"
    );
    clean(&path);
}

/// 「自分」の席のデッキは、自分の席がある記録のその席だけに書かれる。ほかの席と、自分の席が無い記録は変わらない。
#[test]
fn the_bulk_deck_version_goes_only_to_the_self_seat() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-deck");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let other = insert(&mut store, &text);
    for id in [first, second] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::Player {
                seat: Seat::First,
                player: SeatPlayer::SelfSeat,
            },
        )
        .expect("the first seat is the user");
    }
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        other,
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::Named("Alice".to_string()),
        },
    )
    .expect("the other record has a named player");
    let (_, version) = add_deck(&mut store, "ランプ", Class::Sword);

    edit_records(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        &[first, second, other],
        &BulkEdit::SelfDeckVersion(Some(version)),
    )
    .expect("the version is written to the self seats");
    for id in [first, second] {
        assert_eq!(
            summary(&store, id)
                .players
                .each_ref()
                .map(|player| player.deck_version.as_ref().map(|link| link.version_id)),
            [Some(version), None],
            "the self seat changes and the other seat does not"
        );
    }
    assert_eq!(
        summary(&store, other)
            .players
            .each_ref()
            .map(|player| player.deck_version.as_ref().map(|link| link.version_id)),
        [None, None],
        "a record without a self seat is untouched"
    );
    for id in [first, second, other] {
        assert_eq!(
            store
                .record(id)
                .expect("the record reads")
                .expect("the record is stored")
                .text,
            text,
            "the original text is unchanged"
        );
    }
    clean(&path);
}

/// ごみ箱の記録を混ぜてまとめて直すと、何も変わらない。
#[test]
fn a_bulk_edit_with_a_trashed_record_changes_nothing() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let live = insert(&mut store, &text);
    let trashed = insert(&mut store, &text);
    store.trash_record(trashed).expect("the record is trashed");

    let error = edit_records(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        &[live, trashed],
        &BulkEdit::MatchKind(MatchKind::Tournament),
    )
    .expect_err("a trashed record is refused");
    assert!(error.contains("trash"), "{error}");
    assert_eq!(
        summary(&store, live).match_kind,
        MatchKind::Unknown,
        "the live record is unchanged"
    );
    assert_eq!(
        store
            .record(trashed)
            .expect("the record reads")
            .expect("the record is stored")
            .entry
            .match_kind,
        MatchKind::Unknown,
        "the trashed record is unchanged"
    );
    clean(&path);
}

/// まとめて直す欄の数は、選んだ記録から手で数えた値と一致する。
#[test]
fn the_bulk_summary_counts_the_self_seats_and_the_tags() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-summary");
    let mut store = UserStore::open(&path).expect("the store opens");
    let ids: Vec<RecordId> = (0..3).map(|_| insert(&mut store, &text)).collect();
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[0],
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the first record has a self seat");
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[1],
        &RecordEdit::Player {
            seat: Seat::Second,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the second record has a self seat");
    for (id, tag) in [
        (ids[0], "大会前"),
        (ids[0], "配信"),
        (ids[1], "大会前"),
        (ids[1], "あと"),
    ] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::TagAdd(tag.to_string()),
        )
        .expect("the tag is added");
    }

    assert_eq!(
        bulk(&store, &ids),
        BulkSummary {
            records: 3,
            self_seats: 2,
            kind: Some(MatchKind::Unknown),
            self_deck: None,
            self_version: None,
            opponent_class: None,
            opponent_archetype: None,
            opponent_variant: None,
            tags: vec![
                BulkTag {
                    tag: "大会前".to_string(),
                    records: 2,
                },
                BulkTag {
                    tag: "あと".to_string(),
                    records: 1,
                },
                BulkTag {
                    tag: "配信".to_string(),
                    records: 1,
                },
            ],
        }
    );
    clean(&path);
}

/// まとめて直す欄の種類は、選んだ記録の種類が全部同じならその種類。
#[test]
fn the_bulk_summary_kind_is_the_kind_they_share() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-kind-summary");
    let mut store = UserStore::open(&path).expect("the store opens");
    let ids: Vec<RecordId> = (0..3).map(|_| insert(&mut store, &text)).collect();
    assert_eq!(
        bulk(&store, &ids).kind,
        Some(MatchKind::Unknown),
        "the three records have the same kind"
    );

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[0],
        &RecordEdit::MatchKind(MatchKind::Tournament),
    )
    .expect("the kind changes");
    assert_eq!(bulk(&store, &ids).kind, None, "one record differs");

    for id in [ids[1], ids[2]] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::MatchKind(MatchKind::Tournament),
        )
        .expect("the kind changes");
    }
    assert_eq!(bulk(&store, &ids).kind, Some(MatchKind::Tournament));
    clean(&path);
}

/// まとめて直す欄の自分のデッキと版は、自分の席がある記録のそれが全部同じならその値。
/// デッキが揃って版が揃わなければ、デッキだけを持つ。自分の席が無い記録は数えない。
#[test]
fn the_bulk_summary_self_deck_and_version_are_the_ones_they_share() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-self-deck-summary");
    let mut store = UserStore::open(&path).expect("the store opens");
    let ids: Vec<RecordId> = (0..3).map(|_| insert(&mut store, &text)).collect();
    for id in [ids[0], ids[1]] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::Player {
                seat: Seat::Second,
                player: SeatPlayer::SelfSeat,
            },
        )
        .expect("the second seat is the user");
    }
    let (deck, first) = add_deck(&mut store, "連携", Class::Dragon);
    let second = {
        let mut write = store.write().expect("the write starts");
        let saved = write
            .save_deck(
                deck,
                &DeckList::from_entries(Class::Dragon, [(CardId::new(1), 1)]),
                Format::rotation(Environment::new(10, 0)),
            )
            .expect("the second version saves");
        write.commit().expect("the write commits");
        match saved {
            DeckSave::Saved(version) => version,
            DeckSave::Unchanged(_) => panic!("other cards make a new version"),
        }
    };
    let summary = bulk(&store, &ids);
    assert_eq!(summary.self_deck, None, "no self seat binds a deck yet");
    assert_eq!(summary.self_version, None);

    for id in [ids[0], ids[1]] {
        edit_record(
            &path,
            &cardsim_app::BuiltinArchetypes::default(),
            id,
            &RecordEdit::DeckVersion {
                seat: Seat::Second,
                version: Some(first),
            },
        )
        .expect("the version binds");
    }
    let summary = bulk(&store, &ids);
    assert_eq!(summary.self_deck, Some(deck));
    assert_eq!(summary.self_version, Some(first));

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[1],
        &RecordEdit::DeckVersion {
            seat: Seat::Second,
            version: Some(second),
        },
    )
    .expect("the version binds");
    let summary = bulk(&store, &ids);
    assert_eq!(summary.self_deck, Some(deck), "the deck still agrees");
    assert_eq!(summary.self_version, None, "two versions do not agree");

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[1],
        &RecordEdit::DeckVersion {
            seat: Seat::Second,
            version: Some(first),
        },
    )
    .expect("the version binds");
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[2],
        &RecordEdit::DeckVersion {
            seat: Seat::Second,
            version: Some(second),
        },
    )
    .expect("the version binds");
    assert_eq!(
        bulk(&store, &ids).self_version,
        Some(first),
        "a record without a self seat is not counted"
    );

    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        ids[1],
        &RecordEdit::DeckVersion {
            seat: Seat::Second,
            version: None,
        },
    )
    .expect("the version is removed");
    let summary = bulk(&store, &ids);
    assert_eq!(
        summary.self_deck, None,
        "an unset deck is a value that differs from a bound one"
    );
    assert_eq!(summary.self_version, None);
    clean(&path);
}

/// まとめて直すときのデッキは、自分の席がある記録の全部で、その席のクラスに適合するものだけ。
#[test]
fn the_bulk_deck_choices_fit_every_self_seat() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-deck-choices");
    let mut store = UserStore::open(&path).expect("the store opens");
    let sword = insert(&mut store, &text);
    let dragon = insert(&mut store, &text);
    let unset = insert(&mut store, &text);
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        sword,
        &RecordEdit::Player {
            seat: Seat::First,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the sword record has a self seat");
    edit_record(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        dragon,
        &RecordEdit::Player {
            seat: Seat::Second,
            player: SeatPlayer::SelfSeat,
        },
    )
    .expect("the dragon record has a self seat");
    add_deck(&mut store, "sword-b", Class::Sword);
    add_deck(&mut store, "dragon-a", Class::Dragon);
    add_deck(&mut store, "sword-a", Class::Sword);

    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let choices = record_choices(
        &store,
        &cardsim_app::BuiltinArchetypes::default(),
        &library,
        None,
    )
    .expect("the choices read");
    let summary = |id| {
        library
            .records
            .iter()
            .find(|summary| summary.id == id)
            .expect("the record is listed")
    };
    let names = |records: &[&cardsim_app::RecordSummary]| {
        bulk_deck_choices(&choices, records)
            .into_iter()
            .map(|deck| deck.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&[summary(sword), summary(unset)]),
        ["sword-a", "sword-b"],
        "the decks of the self seat's class"
    );
    assert!(
        names(&[summary(sword), summary(dragon)]).is_empty(),
        "no deck fits a self seat of one class and a self seat of another"
    );
    assert!(
        names(&[summary(unset)]).is_empty(),
        "no deck is offered when no chosen record has a self seat"
    );
    clean(&path);
}

/// 選んだ記録がまとめてごみ箱へ入り、戻すと全部が帰る。ごみ箱の記録が混ざると何も変わらない。
#[test]
fn the_chosen_records_go_to_the_trash_and_come_back_together() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("bulk-trash-write");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let third = insert(&mut store, &text);

    edit_records(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        &[first, second],
        &BulkEdit::Trash,
    )
    .expect("the records are trashed");
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(listed, [third], "only the chosen records leave the list");
    let trashed: Vec<RecordId> = store
        .trashed_records()
        .expect("the trash is listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(trashed.len(), 2, "the chosen records are in the trash");

    let error = edit_records(
        &path,
        &cardsim_app::BuiltinArchetypes::default(),
        &[third, first],
        &BulkEdit::Trash,
    )
    .expect_err("a trashed record is refused");
    assert!(error.contains("trash"), "{error}");
    assert!(
        store.record(third).expect("the record reads").is_some(),
        "the live record stays"
    );

    restore_records(&path, &[first, second]).expect("the records are restored");
    assert!(
        store
            .trashed_records()
            .expect("the trash is listed")
            .is_empty(),
        "the trash is empty"
    );
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(listed.len(), 3, "both records come back");
    assert!(listed.contains(&first) && listed.contains(&second));

    let error = restore_records(&path, &[third]).expect_err("a live record is not restored");
    assert!(error.contains("not in the trash"), "{error}");
    clean(&path);
}

/// ごみ箱の記録は完全に消せて、空にするとごみ箱の外の記録は残る。
#[test]
fn a_trashed_record_is_deleted_for_good_and_the_trash_can_be_emptied() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("delete-trash");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let live = insert(&mut store, &text);
    store.trash_record(first).expect("the record is trashed");
    store.trash_record(second).expect("the record is trashed");

    delete_record(&path, first).expect("the trashed record is deleted");
    let trashed: Vec<RecordId> = store
        .trashed_records()
        .expect("the trash is listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(trashed, [second], "only the chosen record is gone");

    assert_eq!(
        empty_trash(&path).expect("the trash is emptied"),
        1,
        "one trashed record is deleted"
    );
    let listed: Vec<RecordId> = store
        .list_records()
        .expect("the records are listed")
        .iter()
        .map(|entry| entry.id)
        .collect();
    assert_eq!(listed, [live], "the record outside the trash stays");
    assert_eq!(empty_trash(&path).expect("the empty trash"), 0);
    assert!(
        delete_record(&path, live).is_err(),
        "a live record is refused"
    );
    clean(&path);
}
