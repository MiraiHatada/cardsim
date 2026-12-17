//! 利用者のDBの記録から、一覧の要約を作る。

use std::path::Path;

use cardsim_app::{
    Cards, Environment, GameSetup, Labels, Locale, MatchKind, PlayerId, PlayerName, RecordCell,
    RecordId, RecordLibrary, RecordOutcome, Seat, Session, UserStore,
};
use cardsim_record::action_count;

mod common;

/// デッキ名・`agent` を持つ対局の記録。行動を少し進めたもの。
fn record(cards: &Cards, seed: u64, actions: usize) -> cardsim_record::Record {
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

/// テストのDB `user/cardsim.db`。`name` ごとに分ける。
fn temp_store(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-record-library-{}-{name}",
        std::process::id()
    ));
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

/// 記録を入れてIDを返す。
fn insert(store: &mut UserStore, text: &str) -> RecordId {
    let mut write = store.write().expect("the write starts");
    let id = write.insert_record(text).expect("the record is inserted");
    write.commit().expect("the write commits");
    id
}

/// 保存した記録を一覧にし、検索の欄を要約にする。同じ時刻の記録は `id` の大きい順。
#[test]
fn the_library_lists_the_records_of_the_store() {
    let cards = common::test_cards();
    let record = record(&cards, 7, 5);
    assert!(action_count(&record) > 0, "the record has actions");

    let path = temp_store("list");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = cardsim_kamo::write_record(&record);
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);

    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    assert_eq!(library.error, None);
    assert_eq!(library.records.len(), 2);
    let ids: Vec<_> = library.records.iter().map(|summary| summary.id).collect();
    assert_eq!(
        ids,
        [second, first],
        "the same time keeps the largest id first"
    );

    let summary = &library.records[0];
    assert_eq!(summary.players[0].agent, "greedy");
    assert_eq!(summary.players[1].agent, "human");
    assert!(
        summary.players[0].deck_name.is_some(),
        "the deck name is kept"
    );
    assert_eq!(
        summary.players[0].deck_class,
        Some(cardsim_app::Class::Sword)
    );
    assert_eq!(summary.outcome, RecordOutcome::Unfinished);
    // seedが7の対局で指し手を5つ進めた記録を書き出し、手で数えた値。
    // マリガン2つ、1ターン目の `end`、2ターン目の `play` で手数は4。2ターン目の有効化は手に数えない。
    // 最後の `turn` の行は2。
    assert_eq!(summary.steps, 4);
    assert_eq!(summary.turns, 2);

    // ごみ箱に入れた記録は一覧に出ない。
    store.trash_record(first).expect("the record is trashed");
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let ids: Vec<_> = library.records.iter().map(|summary| summary.id).collect();
    assert_eq!(ids, [second]);

    clean(&path);
}

/// 記録の無いDBの一覧は空で、読めなかった理由も無い。
#[test]
fn an_empty_store_lists_no_records() {
    let path = temp_store("empty");
    let store = UserStore::open(&path).expect("the store opens");
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    assert!(library.records.is_empty());
    assert_eq!(library.error, None);
    clean(&path);
}

/// ごみ箱の一覧は、入れた新しい順に並ぶ。同じ秒でも、IDの大小ではなく後から入れたものが先。
#[test]
fn the_trash_lists_the_records_that_went_in_last_first() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("trash-order");
    let mut store = UserStore::open(&path).expect("the store opens");
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);

    // IDの大きい記録を先、小さい記録を後で入れる。秒がそろうまで入れ直す。
    // 秒が違えばどちらの並べ方でも同じ順になるので、同じ秒で確かめる。
    let mut same_second = false;
    for _ in 0..64 {
        store.trash_record(second).expect("the record is trashed");
        store.trash_record(first).expect("the record is trashed");
        let trashed = store.trashed_records().expect("the trash is listed");
        same_second = trashed.len() == 2 && trashed[0].deleted_at == trashed[1].deleted_at;
        if same_second {
            break;
        }
        store.restore_record(first).expect("the record is restored");
        store
            .restore_record(second)
            .expect("the record is restored");
    }
    assert!(same_second, "the two moves did not fit in one second");

    let ids: Vec<_> = RecordLibrary::read_trash(&path, &cardsim_app::BuiltinArchetypes::default())
        .records
        .iter()
        .map(|summary| summary.id)
        .collect();
    assert_eq!(
        ids,
        [first, second],
        "the record that went in last is first"
    );
    clean(&path);
}

/// DBのパスから一覧を読む。DBのファイルが無ければ、作らずに空の一覧を返す。
#[test]
fn a_missing_store_lists_nothing_and_is_not_created() {
    let path = temp_store("missing");
    let library = RecordLibrary::read(&path, &cardsim_app::BuiltinArchetypes::default());
    assert!(library.records.is_empty());
    assert_eq!(library.error, None);
    assert!(!path.exists(), "a missing store is not created by reading");
    clean(&path);
}

/// 対戦した時刻の新しい順に並ぶ。同じ時刻なら `id` の大きい順。
/// 対戦した時刻が無い記録は、入れた時刻の所に置く。
#[test]
fn the_library_sorts_by_the_played_time_then_the_added_time_then_the_largest_id() {
    let cards = common::test_cards();
    let record = record(&cards, 7, 5);
    let path = temp_store("order");
    let mut store = UserStore::open(&path).expect("the store opens");
    let text = cardsim_kamo::write_record(&record);
    let first = insert(&mut store, &text);
    let second = insert(&mut store, &text);
    let now: i64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a time after the epoch")
        .as_secs()
        .try_into()
        .expect("a time that fits in i64");
    {
        let mut write = store.write().expect("the write starts");
        // 1局目と2局目は同じ対戦した時刻を持つので、`id` の大きい方が先。
        write
            .set_record_played_at(first, Some(now + 100))
            .expect("the time is written");
        write
            .set_record_played_at(second, Some(now + 100))
            .expect("the time is written");
        write.commit().expect("the write commits");
    }
    let third = insert(&mut store, &text);
    {
        let mut write = store.write().expect("the write starts");
        // 3局目は対戦した時刻が無いので、入れた時刻で並ぶ。
        write
            .set_record_played_at(third, None)
            .expect("the time is cleared");
        write.commit().expect("the write commits");
    }
    let listed: Vec<RecordId> =
        RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
            .records
            .iter()
            .map(|summary| summary.id)
            .collect();
    assert_eq!(
        listed,
        [second, first, third],
        "the played time sorts first, then the added time and the largest id"
    );

    let summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
        .records
        .into_iter()
        .find(|summary| summary.id == first)
        .expect("the first record is listed");
    assert!(summary.played_at.is_some(), "the played time is read");
    let summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
        .records
        .into_iter()
        .find(|summary| summary.id == third)
        .expect("the third record is listed");
    assert!(summary.played_at.is_none(), "the missing time is kept");
    clean(&path);
}

/// プレイヤーが「自分」の席がちょうど1つなら、その席と、そこから見た勝敗を出す。
/// 先攻が勝った記録で、自分が先攻なら自分の勝ち、後攻なら自分の負け。
/// 「自分」の席が0か2つのときは自分の席が無く、自分の勝ち負けも無い。
#[test]
fn the_summary_names_the_self_seat_and_whether_it_won() {
    let cards = common::test_cards();
    let record = record(&cards, 7, 5);
    let text =
        cardsim_kamo::write_record(&record).replace("result unfinished", "result first-wins");
    let path = temp_store("self-seat");
    let mut store = UserStore::open(&path).expect("the store opens");
    /// 席の当て方と、そこから読む勝敗。
    struct SeatCase {
        first_is_self: bool,
        second_is_self: bool,
        self_seat: Option<Seat>,
        self_won: Option<bool>,
    }
    let cases = [
        SeatCase {
            first_is_self: true,
            second_is_self: false,
            self_seat: Some(Seat::First),
            self_won: Some(true),
        },
        SeatCase {
            first_is_self: false,
            second_is_self: true,
            self_seat: Some(Seat::Second),
            self_won: Some(false),
        },
        SeatCase {
            first_is_self: true,
            second_is_self: true,
            self_seat: None,
            self_won: None,
        },
        SeatCase {
            first_is_self: false,
            second_is_self: false,
            self_seat: None,
            self_won: None,
        },
    ];
    let mut inserted: Vec<(RecordId, Option<Seat>, Option<bool>)> = Vec::new();
    for case in cases {
        let id = insert(&mut store, &text);
        let mut write = store.write().expect("the write starts");
        if case.first_is_self {
            write
                .set_record_player(id, Seat::First, Some(PlayerId::SELF))
                .expect("the first seat is the user");
        }
        if case.second_is_self {
            write
                .set_record_player(id, Seat::Second, Some(PlayerId::SELF))
                .expect("the second seat is the user");
        }
        write.commit().expect("the write commits");
        inserted.push((id, case.self_seat, case.self_won));
    }
    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    for (id, self_seat, self_won) in inserted {
        let summary = library
            .records
            .iter()
            .find(|summary| summary.id == id)
            .expect("the record is listed");
        assert_eq!(summary.self_seat, self_seat, "{id}");
        assert_eq!(summary.outcome, RecordOutcome::FirstWins, "{id}");
        assert_eq!(summary.self_won(), self_won, "{id}");
        assert_eq!(summary.match_kind, MatchKind::Unknown, "{id}");
    }
    // 途中・引き分け・不明は、席が分かっても同じ言い方。
    for (result, expected) in [
        ("unfinished", RecordOutcome::Unfinished),
        ("draw", RecordOutcome::Draw),
        ("unknown", RecordOutcome::Unknown),
    ] {
        let text = cardsim_kamo::write_record(&record)
            .replace("result unfinished", &format!("result {result}"));
        let id = insert(&mut store, &text);
        let mut write = store.write().expect("the write starts");
        write
            .set_record_player(id, Seat::First, Some(PlayerId::SELF))
            .expect("the first seat is the user");
        write.commit().expect("the write commits");
        let summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
            .records
            .into_iter()
            .find(|summary| summary.id == id)
            .expect("the record is listed");
        assert_eq!(summary.outcome, expected, "{result}");
        assert_eq!(summary.self_won(), None, "{result}");
    }
    clean(&path);
}

/// 席ごとのプレイヤーの名前は、当てていない席と、名前の無い「自分」を見分けられる。
/// タグ・メモ・分岐も一覧に出す。
#[test]
fn the_summary_keeps_the_names_tags_and_memo_and_the_branch() {
    let cards = common::test_cards();
    let record = record(&cards, 7, 5);
    let text = cardsim_kamo::write_record(&record);
    let path = temp_store("names");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    let named = {
        let mut write = store.write().expect("the write starts");
        let player = write.insert_player("Alice").expect("the player is added");
        write
            .set_record_player(id, Seat::First, Some(player))
            .expect("the first seat is bound");
        write
            .set_record_player(id, Seat::Second, Some(PlayerId::SELF))
            .expect("the second seat is the user");
        write
            .set_record_tags(id, &["大会前".to_string()])
            .expect("the tags are written");
        write
            .set_record_memo(id, "memo")
            .expect("the memo is written");
        write.commit().expect("the write commits");
        player
    };
    assert_ne!(named, PlayerId::SELF);
    let summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
        .records
        .into_iter()
        .find(|summary| summary.id == id)
        .expect("the record is listed");
    assert_eq!(
        summary.players[0].name,
        PlayerName::Named("Alice".to_string())
    );
    assert_eq!(
        summary.players[1].name,
        PlayerName::Own,
        "the user's seat needs no name"
    );
    assert_eq!(summary.self_seat, Some(Seat::Second));
    assert_eq!(summary.tags, ["大会前".to_string()]);
    assert_eq!(summary.memo, "memo");
    assert!(!summary.branch, "a record without from is not a branch");

    // 別の記録は誰も当てていない。
    let other = insert(&mut store, &text);
    let summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
        .records
        .into_iter()
        .find(|summary| summary.id == other)
        .expect("the record is listed");
    assert_eq!(summary.players[0].name, PlayerName::Computer);
    assert_eq!(summary.players[1].name, PlayerName::Blank);
    assert_eq!(summary.self_seat, None);
    clean(&path);
}

/// 記録に付けた名前を読む。付けていない記録と、空に戻した記録は名前を持たない。
#[test]
fn the_summary_reads_the_name_of_a_record() {
    let cards = common::test_cards();
    let record = record(&cards, 7, 5);
    let text = cardsim_kamo::write_record(&record);
    let path = temp_store("record-name");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    let name_of = |store: &UserStore| {
        RecordLibrary::open(store, &cardsim_app::BuiltinArchetypes::default())
            .records
            .into_iter()
            .find(|summary| summary.id == id)
            .expect("the record is listed")
            .name
    };
    assert_eq!(name_of(&store), None, "a record without a name has none");

    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(id, "決勝 第3ゲーム")
            .expect("the name is written");
        write.commit().expect("the write commits");
    }
    assert_eq!(
        name_of(&store).as_deref(),
        Some("決勝 第3ゲーム"),
        "the name is read"
    );

    {
        let mut write = store.write().expect("the write starts");
        write.set_record_name(id, "").expect("the name is cleared");
        write.commit().expect("the write commits");
    }
    assert_eq!(name_of(&store), None, "an empty name is none");
    clean(&path);
}

/// 席の名前は、自分・当てたプレイヤー・原文の `player` の順に選ぶ。
/// どれも無い席は、コンピュータが指したかだけを言う。
#[test]
fn the_name_of_a_seat_prefers_the_user_then_the_bound_player_then_the_file() {
    let cards = common::test_cards();
    // 先攻は `greedy`、後攻は `human` が指した、名前の無い記録。
    let unnamed = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let named = unnamed
        .replace("seat first player:\"\"", "seat first player:\"mokou\"")
        .replace("seat second player:\"\"", "seat second player:\"apollo\"");
    assert_ne!(named, unnamed);
    let path = temp_store("seat-names");
    let mut store = UserStore::open(&path).expect("the store opens");
    let mut write = store.write().expect("the write starts");
    let alice = write.insert_player("Alice").expect("the player is added");
    write.commit().expect("the write commits");
    let labels = Labels::new(Locale::Ja);
    for (text, bound, names, shown, own) in [
        (
            &unnamed,
            [None, None],
            [PlayerName::Computer, PlayerName::Blank],
            ["CPU", "—"],
            "×",
        ),
        (
            &named,
            [None, None],
            [
                PlayerName::Named("mokou".to_string()),
                PlayerName::Named("apollo".to_string()),
            ],
            ["mokou", "apollo"],
            "×",
        ),
        (
            &named,
            [Some(alice), Some(PlayerId::SELF)],
            [PlayerName::Named("Alice".to_string()), PlayerName::Own],
            ["Alice", "自分"],
            "後",
        ),
    ] {
        let id = insert(&mut store, text);
        let mut write = store.write().expect("the write starts");
        for (seat, player) in [Seat::First, Seat::Second].into_iter().zip(bound) {
            write
                .set_record_player(id, seat, player)
                .expect("the player is bound");
        }
        write.commit().expect("the write commits");
        let summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
            .records
            .into_iter()
            .find(|summary| summary.id == id)
            .expect("the record is listed");
        assert_eq!(
            summary.players.each_ref().map(|player| player.name.clone()),
            names
        );
        let cells = summary
            .players
            .each_ref()
            .map(|player| labels.record_player_cell(player).text);
        assert_eq!(cells, shown);
        assert_eq!(labels.record_self_cell(&summary).text, own);
    }
    clean(&path);
}

/// クラスとデッキ名は別の欄に出し、分からない方だけを薄い横線にする。
#[test]
fn the_class_and_the_deck_of_a_seat_are_separate_cells() {
    let cards = common::test_cards();
    let path = temp_store("deck-cell");
    let mut store = UserStore::open(&path).expect("the store opens");
    insert(
        &mut store,
        &cardsim_kamo::write_record(&record(&cards, 7, 5)),
    );
    let mut summary = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default())
        .records
        .remove(0);
    let player = &mut summary.players[0];
    let labels = Labels::new(Locale::Ja);
    let cell = |text: &str, muted| RecordCell {
        text: text.to_string(),
        muted,
    };
    player.deck_name = Some("連携".to_string());
    assert_eq!(labels.record_class_cell(player), cell("ロイヤル", false));
    assert_eq!(labels.record_deck_cell(player), cell("連携", false));
    player.deck_name = None;
    assert_eq!(labels.record_class_cell(player), cell("ロイヤル", false));
    assert_eq!(labels.record_deck_cell(player), cell("—", true));
    player.deck_class = None;
    assert_eq!(labels.record_class_cell(player), cell("—", true));
    clean(&path);
}
/// 記録の環境に合わせたカードデータを選んで、見るだけの対局として先頭の盤面から開く。
/// 無いIDは理由を返す。
#[test]
fn opening_a_stored_record_selects_the_card_data_of_its_environment() {
    let path = temp_store("open-record");
    // 古い環境のデッキ（追跡している見本）で、古い環境のカードデータの対局をする。
    let deck = |name: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../fixtures/decks/env06/r2/{name}.damo"));
        cardsim_app::load_deck(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    let (sword, dragon) = (deck("sword_aggro"), deck("dragon_ramp"));
    let old =
        Cards::from_table(Some(Environment::new(6, 2))).expect("the card data of environment 6.2");
    let players = [
        cardsim_app::deck_player(&sword, "greedy"),
        cardsim_app::deck_player(&dragon, "human"),
    ];
    let setup = GameSetup::new(
        7,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    );
    let mut session = Session::start(&old, setup).expect("valid decks");
    let mut agent = cardsim_eumenides::RandomAgent::new(11);
    for _ in 0..5 {
        if session.is_over() || session.step_agent(&old, &mut agent).is_none() {
            break;
        }
    }
    let record = session.to_record(&old).expect("the record writes");
    assert_eq!(
        record.format.value.environment,
        Environment::new(6, 2),
        "the record is played in the old environment"
    );
    let text = cardsim_kamo::write_record(&record);
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    drop(store);

    // 最新のカードデータから、記録の環境へ巻き戻して開く。
    let newest = Cards::from_table(None).expect("the newest card data");
    let (opened, name) = cardsim_app::open_record(&newest, &path, id).expect("the record opens");
    assert_eq!(name, None, "the record has no name");
    assert_eq!(
        opened.cards().data_environment(),
        Environment::new(6, 2),
        "the card data is rolled back to the recorded environment"
    );
    assert!(opened.session().is_read_only(), "the record is only shown");

    let error = cardsim_app::open_record(&newest, &path, RecordId::new(999))
        .err()
        .expect("the record does not exist");
    assert!(error.contains("999"), "{error}");
    clean(&path);
}

/// 「不明」を当てた席は、一覧でその呼び名になる。
#[test]
fn the_unnamed_player_is_shown_in_the_list() {
    let cards = common::test_cards();
    let text = cardsim_kamo::write_record(&record(&cards, 7, 5));
    let path = temp_store("unnamed-player");
    let mut store = UserStore::open(&path).expect("the store opens");
    let id = insert(&mut store, &text);
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_player(id, Seat::First, Some(PlayerId::UNKNOWN))
            .expect("the unnamed player is bound");
        write.commit().expect("the write commits");
    }

    let library = RecordLibrary::open(&store, &cardsim_app::BuiltinArchetypes::default());
    let summary = &library.records[0];
    assert_eq!(summary.players[0].name, PlayerName::Unknown);
    let cell = Labels::JA.record_player_cell(&summary.players[0]);
    assert_eq!(cell.text, "不明");
    assert!(!cell.muted, "the unnamed player is not a blank seat");
    clean(&path);
}
