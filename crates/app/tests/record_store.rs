//! 対局の保存・取り込み・書き出しを、利用者のDBの記録の表につなぐ。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cardsim_app::{
    CardEntry, Cards, DeckVersionId, Environment, Format, GameSetup, ImportError, Imported,
    MatchKind, NewDeck, Notice, PlayerId, RecordId, Seat, Session, UserStore, export_record,
    import_kamo,
};
use cardsim_kamo::{Record, parse_guess, parse_record, write_guess, write_record};

mod common;

/// 少し進めた対局と、その記録。
fn played(cards: &Cards, seed: u64) -> (Session, Record) {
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
    for _ in 0..5 {
        if session.is_over() {
            break;
        }
        session.step_agent(cards, &mut agent);
    }
    let record = session.to_record(cards).expect("the record writes");
    (session, record)
}

/// テストのデータディレクトリ。`name` ごとに分ける。
fn temp_dirs(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "cardsim-record-store-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    root
}

/// DBを開く。
fn open(root: &Path) -> UserStore {
    UserStore::open(&root.join("user").join("cardsim.db")).expect("the store opens")
}

/// テストの2つのデッキをDBに入れ、その最新の版のIDを返す。
fn store_decks(store: &mut UserStore) -> [DeckVersionId; 2] {
    let files = [common::test_sword(), common::test_dragon()];
    let format = Format::rotation(Environment::new(10, 0));
    let mut versions = [DeckVersionId::new(0); 2];
    for (index, file) in files.iter().enumerate() {
        let cards: Vec<CardEntry> = file.deck.cards.iter().map(|card| card.value).collect();
        let name = file.deck.name().unwrap_or_default();
        let id = {
            let mut write = store.write().expect("the write starts");
            let id = write
                .insert_deck(&NewDeck {
                    name,
                    class: file.class(),
                    format,
                    cards: &cards,
                })
                .expect("the deck is inserted");
            write.commit().expect("the write commits");
            id
        };
        versions[index] = store
            .deck(id)
            .expect("the deck reads")
            .expect("the deck is stored")
            .version_id;
    }
    versions
}

/// 操作担当を `agents`、結ぶデッキの版を `versions` にして少し進めた対局。
fn started(
    cards: &Cards,
    seed: u64,
    agents: [&str; 2],
    versions: [Option<DeckVersionId>; 2],
) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let players = [
        cardsim_app::deck_player(&sword, agents[0]),
        cardsim_app::deck_player(&dragon, agents[1]),
    ];
    let setup = GameSetup::new(
        seed,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        players,
    )
    .with_deck_versions(versions);
    let mut session = Session::start(cards, setup).expect("valid decks");
    let mut agent = cardsim_eumenides::RandomAgent::new(seed ^ 0x77);
    for _ in 0..5 {
        if session.is_over() || session.step_agent(cards, &mut agent).is_none() {
            break;
        }
    }
    session
}

/// 今の時刻（UNIXの秒）。
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a time after the epoch")
        .as_secs()
        .try_into()
        .expect("a time that fits in i64")
}

/// 保存した記録の、原文を除いた欄。
fn saved_entry(store: &UserStore, id: RecordId) -> cardsim_app::RecordEntry {
    store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry
}

/// 保存した記録はDBに残り、書き出すと保存した原文がそのまま戻る。
#[test]
fn a_saved_record_is_stored_and_exported_as_the_same_text() {
    let cards = common::test_cards();
    let root = temp_dirs("save-export");
    let mut store = open(&root);
    let (mut session, record) = played(&cards, 7);

    let id = session
        .save_record(&cards, &mut store, None)
        .expect("the record is saved");
    assert_eq!(
        session.notice(),
        Some(&Notice::RecordSaved { id }),
        "the notice names the record id"
    );
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.text, write_record(&record), "the text is canonical");

    let path = root.join("exported.kamo");
    export_record(&store, id, &path).expect("the record exports");
    assert_eq!(
        std::fs::read_to_string(&path).expect("the export is readable"),
        stored.text,
        "the export is the stored text, annotations included"
    );
    assert_eq!(
        parse_record(&stored.text).expect("the export reads"),
        record
    );
    let error = export_record(&store, id, &path).expect_err("the file is not overwritten");
    assert!(error.contains("refusing to overwrite"), "{error}");

    // 無いIDは書き出さない。
    assert!(export_record(&store, RecordId::new(999), &root.join("none.kamo")).is_err());
    let _ = std::fs::remove_dir_all(root);
}

/// 対局を保存すると、付けた名前が記録に入り、付けなければ空になる。
#[test]
fn a_saved_game_keeps_the_name_it_was_saved_with() {
    let cards = common::test_cards();
    let root = temp_dirs("save-name");
    let mut store = open(&root);
    let (mut named, _) = played(&cards, 21);
    let id = named
        .save_record(&cards, &mut store, Some("付けた名前"))
        .expect("the named game is saved");
    assert_eq!(saved_entry(&store, id).name, "付けた名前");
    let (mut unnamed, _) = played(&cards, 22);
    let id = unnamed
        .save_record(&cards, &mut store, None)
        .expect("the unnamed game is saved");
    assert_eq!(saved_entry(&store, id).name, "");
    let _ = std::fs::remove_dir_all(root);
}

/// 記録を開くと、そのときDBにある名前を返す。空の名前は `None`。
#[test]
fn an_opened_record_carries_the_name_the_store_has_now() {
    let cards = common::test_cards();
    let root = temp_dirs("open-name");
    let db = root.join("user").join("cardsim.db");
    let mut store = open(&root);
    let (mut session, _) = played(&cards, 23);
    let id = session
        .save_record(&cards, &mut store, Some("保存した名前"))
        .expect("the record is saved");
    {
        let mut write = store.write().expect("the write starts");
        write
            .set_record_name(id, "直した名前")
            .expect("the name is rewritten");
        write.commit().expect("the write commits");
    }
    drop(store);

    let (opened, name) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    assert_eq!(name.as_deref(), Some("直した名前"));
    assert!(opened.session().is_read_only(), "the record is only shown");

    // 名前を消すと `None` になる。
    let mut store = open(&root);
    {
        let mut write = store.write().expect("the write starts");
        write.set_record_name(id, "").expect("the name is cleared");
        write.commit().expect("the write commits");
    }
    drop(store);
    let (_, name) = cardsim_app::open_record(&cards, &db, id).expect("the record opens");
    assert_eq!(name, None);
    let _ = std::fs::remove_dir_all(root);
}

/// `.kamo` のファイルを取り込むと、その正規形がDBの原文になる。
#[test]
fn a_record_file_is_imported_as_the_canonical_text() {
    let cards = common::test_cards();
    let root = temp_dirs("import");
    let (_, record) = played(&cards, 9);
    let source = root.join("game.kamo");
    cardsim_app::write_file(&source, &record).expect("the record writes");

    let mut store = open(&root);
    let Imported::Record(id) = import_kamo(&mut store, &source).expect("the record imports") else {
        panic!("a record file is imported as a record");
    };
    let stored = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored");
    assert_eq!(stored.text, write_record(&record));
    assert_eq!(
        store.list_records().expect("the records are listed")[0].id,
        id
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 仮定のシートは、結ぶ記録があればその記録に結んで入り、無ければ入らない。
#[test]
fn a_guess_file_is_imported_only_when_its_record_exists() {
    let cards = common::test_cards();
    let root = temp_dirs("guess");
    let (_, record) = played(&cards, 13);
    let source = root.join("game.kamo");
    cardsim_app::write_file(&source, &record).expect("the record writes");
    let mut store = open(&root);
    let Imported::Record(id) = import_kamo(&mut store, &source).expect("the record imports") else {
        panic!("a record file is imported as a record");
    };
    let entry = store
        .record(id)
        .expect("the record reads")
        .expect("the record is stored")
        .entry;
    let guess_text = format!(
        "kamo 1 guess\nformat rotation environment:{}.{}\nrecord {}\n\n\
         deck second source:assumed\ncard 201 count:1\nend-deck\n",
        entry.card_set, entry.revision, entry.hash
    );
    let canonical = write_guess(&parse_guess(&guess_text).expect("the guess reads"));
    let guess_path = root.join("guess.kamo");
    std::fs::write(&guess_path, &guess_text).expect("the guess writes");

    let Imported::Guess { guess, record } =
        import_kamo(&mut store, &guess_path).expect("the guess imports")
    else {
        panic!("a guess file is imported as a guess");
    };
    assert_eq!(record, id, "the guess is bound to its record");
    let guesses = store.guesses(id).expect("the guesses are listed");
    assert_eq!(guesses.len(), 1);
    assert_eq!(guesses[0].id, guess);
    assert_eq!(guesses[0].text, canonical);

    // 結ぶ記録の無い仮定のシートは入らず、行も増えない。
    let missing = format!(
        "kamo 1 guess\nformat rotation environment:{}.{}\nrecord 0000000000000000\n\n\
         deck second source:assumed\ncard 201 count:1\nend-deck\n",
        entry.card_set, entry.revision
    );
    let missing_path = root.join("missing.kamo");
    std::fs::write(&missing_path, missing).expect("the guess writes");
    let error = import_kamo(&mut store, &missing_path).expect_err("the record does not exist");
    let ImportError::Save(detail) = error else {
        panic!("a missing record is a save failure, got {error:?}");
    };
    assert!(detail.contains("0000000000000000"), "{detail}");
    assert_eq!(
        store.guesses(id).expect("the guesses are listed").len(),
        1,
        "the refused guess leaves no row"
    );

    let _ = std::fs::remove_dir_all(root);
}

/// 無いファイル、`.kamo` でないファイル、読めないファイル、正しくない原文は取り込まず、それぞれの理由を返す。
#[test]
fn a_bad_record_file_reports_why_it_is_not_imported() {
    let root = temp_dirs("refused");
    let mut store = open(&root);
    let (_, record) = played(&common::test_cards(), 11);

    let missing = root.join("missing.kamo");
    assert_eq!(
        import_kamo(&mut store, &missing).expect_err("the file does not exist"),
        ImportError::NotFound
    );
    let folder = root.join("folder.kamo");
    std::fs::create_dir(&folder).expect("the directory makes");
    assert_eq!(
        import_kamo(&mut store, &folder).expect_err("a directory is not a file"),
        ImportError::NotFound
    );

    let wrong_extension = root.join("game.txt");
    cardsim_app::write_file(&root.join("game.kamo"), &record).expect("the record writes");
    std::fs::write(&wrong_extension, "kamo 1 record full\n").expect("the file writes");
    assert_eq!(
        import_kamo(&mut store, &wrong_extension).expect_err("not a .kamo file"),
        ImportError::NotKamo
    );

    let unreadable = root.join("unreadable.kamo");
    std::fs::write(&unreadable, [0xffu8, 0xfe]).expect("the bytes write");
    assert!(matches!(
        import_kamo(&mut store, &unreadable).expect_err("the bytes are not UTF-8"),
        ImportError::Unreadable(_)
    ));

    let broken = root.join("broken.kamo");
    std::fs::write(&broken, "not a record\n").expect("the file writes");
    assert!(matches!(
        import_kamo(&mut store, &broken).expect_err("the text is not a record"),
        ImportError::Invalid(_)
    ));

    let not_canonical = root.join("not-canonical.kamo");
    let text = write_record(&record).replace(
        "format rotation environment:",
        "format rotation revision:0 environment:",
    );
    std::fs::write(&not_canonical, text).expect("the file writes");
    assert!(matches!(
        import_kamo(&mut store, &not_canonical).expect_err("the text is not canonical"),
        ImportError::Invalid(_)
    ));

    assert!(
        store
            .list_records()
            .expect("the records are listed")
            .is_empty(),
        "the refused records are not stored"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 取り込めなかった理由の英語の文は、ファイルのパスを含まない。
#[test]
fn an_import_error_is_displayed_in_english_without_a_path() {
    assert_eq!(ImportError::NotFound.to_string(), "not a file");
    assert_eq!(ImportError::NotKamo.to_string(), "not a .kamo file");
    assert_eq!(
        ImportError::Unreadable("stream did not contain valid UTF-8".to_string()).to_string(),
        "cannot read the file: stream did not contain valid UTF-8"
    );
    assert_eq!(
        ImportError::Invalid("line 12: unknown action".to_string()).to_string(),
        "not a valid .kamo file: line 12: unknown action"
    );
    assert_eq!(
        ImportError::Save("database is locked".to_string()).to_string(),
        "cannot save: database is locked"
    );
}

/// 人間の席がちょうど1つなら、その席に「自分」を当て、対戦の種類を `cpu` にする。
/// 席ごとのデッキの版と、対局を始めた時刻も入る。
#[test]
fn a_human_game_saves_self_the_kind_the_deck_versions_and_the_time() {
    let cards = common::test_cards();
    let root = temp_dirs("human-game");
    let mut store = open(&root);
    let versions = store_decks(&mut store);
    for (agents, human) in [
        (["human", "greedy"], Seat::First),
        (["greedy", "human"], Seat::Second),
    ] {
        let before = now();
        let mut session = started(&cards, 7, agents, [Some(versions[0]), Some(versions[1])]);
        let id = session
            .save_record(&cards, &mut store, None)
            .expect("the record is saved");
        let after = now();
        let entry = saved_entry(&store, id);
        let mut expected = [None, None];
        expected[human.index()] = Some(PlayerId::SELF);
        assert_eq!(entry.player_ids, expected, "{agents:?}");
        assert_eq!(entry.match_kind, MatchKind::Cpu, "{agents:?}");
        assert_eq!(
            entry.deck_version_ids,
            [Some(versions[0]), Some(versions[1])],
            "{agents:?}"
        );
        let played_at = entry.played_at.expect("the time is recorded");
        assert!(before <= played_at && played_at <= after, "{played_at}");
    }

    // 両方の席を人間が指した局は、誰も当てず、種類を `unknown` にする。版は入る。
    let mut session = started(
        &cards,
        8,
        ["human", "human"],
        [Some(versions[0]), Some(versions[1])],
    );
    let id = session
        .save_record(&cards, &mut store, None)
        .expect("the record is saved");
    let entry = saved_entry(&store, id);
    assert_eq!(entry.player_ids, [None, None]);
    assert_eq!(entry.match_kind, MatchKind::Unknown);
    assert_eq!(
        entry.deck_version_ids,
        [Some(versions[0]), Some(versions[1])]
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 記録の途中から始めた対局は、元の記録の席のデッキの版を写す。
/// 元の記録がDBに無ければ空。
#[test]
fn a_resumed_game_copies_the_deck_versions_of_its_source() {
    let cards = common::test_cards();
    let root = temp_dirs("resume");
    let mut store = open(&root);
    let versions = store_decks(&mut store);

    let mut source = started(
        &cards,
        9,
        ["greedy", "human"],
        [Some(versions[0]), Some(versions[1])],
    );
    let record = source.to_record(&cards).expect("the record writes");
    let original = source
        .save_record(&cards, &mut store, None)
        .expect("the record is saved");
    let original_entry = saved_entry(&store, original);
    assert_eq!(
        original_entry.deck_version_ids,
        [Some(versions[0]), Some(versions[1])]
    );

    let before = now();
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
    assert!(resumed.resume(123), "the branch takes a new seed");
    let action = *resumed
        .game()
        .legal_actions(cards.db())
        .first()
        .expect("the board has a legal action");
    assert!(resumed.apply(&cards, action), "the branch continues");
    let id = resumed
        .save_record(&cards, &mut store, None)
        .expect("the branch is saved");
    let entry = saved_entry(&store, id);
    assert_eq!(
        entry.from.map(|origin| origin.record),
        Some(cardsim_kamo::record_hash(&record)),
        "the branch names its source"
    );
    assert_eq!(
        entry.deck_version_ids, original_entry.deck_version_ids,
        "the branch copies the source's deck versions"
    );
    // 途中から始めた対局の時刻は、再開したとき。
    let played_at = entry.played_at.expect("the resumed game has a time");
    assert!(before <= played_at && played_at <= now(), "{played_at}");

    // 元の記録がDBに無ければ、版は空。
    let other = started(&cards, 31, ["greedy", "human"], [None; 2]);
    let other_record = other.to_record(&cards).expect("the record writes");
    let mut branched = Session::default();
    branched
        .resume_record(
            &cards,
            &other_record,
            "test",
            Some(1),
            Some([true, false]),
            "random",
        )
        .expect("the record resumes");
    assert!(branched.resume(321));
    let action = *branched
        .game()
        .legal_actions(cards.db())
        .first()
        .expect("the board has a legal action");
    assert!(branched.apply(&cards, action));
    let id = branched
        .save_record(&cards, &mut store, None)
        .expect("the branch is saved");
    let entry = saved_entry(&store, id);
    assert_eq!(
        entry.deck_version_ids,
        [None, None],
        "the source is not in the DB"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// 取り込んだ `.kamo` は、原文の名前が「自分」と同じでも誰にも当てない。
#[test]
fn importing_a_record_does_not_bind_a_player_of_the_same_name() {
    let root = temp_dirs("import-names");
    let mut store = open(&root);
    {
        let mut write = store.write().expect("the write starts");
        write
            .rename_player(PlayerId::SELF, "Alice")
            .expect("the user takes a name");
        write.commit().expect("the write commits");
    }
    let (_, mut record) = played(&common::test_cards(), 13);
    record.seats[0].value.player = "Alice".to_string();
    let source = root.join("named.kamo");
    cardsim_app::write_file(&source, &record).expect("the record writes");

    let Imported::Record(id) = import_kamo(&mut store, &source).expect("the record imports") else {
        panic!("a record file is imported as a record");
    };
    let entry = saved_entry(&store, id);
    assert_eq!(entry.player_ids, [None, None], "nobody is bound");
    assert_eq!(entry.match_kind, MatchKind::Unknown);
    assert_eq!(entry.deck_version_ids, [None, None]);
    assert_eq!(entry.played_at, None);
    assert!(entry.tags.is_empty(), "{:?}", entry.tags);
    assert_eq!(entry.memo, "");
    let _ = std::fs::remove_dir_all(root);
}

/// 開いた記録を見るだけの対局は保存できず、DBに何も残らない。
#[test]
fn an_opened_record_is_not_saved_as_a_game_of_the_user() {
    let cards = common::test_cards();
    let root = temp_dirs("opened");
    let mut store = open(&root);
    let (_, record) = played(&cards, 17);
    let mut session = Session::default();
    session
        .open(&cards, &record, "test")
        .expect("the record opens");
    assert!(session.save_record(&cards, &mut store, None).is_err());
    assert!(store.list_records().expect("the records list").is_empty());
    let _ = std::fs::remove_dir_all(root);
}

/// いくつもの `.kamo` を取り込む。1つが失敗しても残りを続け、もうある記録は入れない。
/// ごみ箱の中にだけ同じ記録があるときは入る。
#[test]
fn importing_several_files_continues_past_a_failure_and_keeps_out_to_live_copies() {
    let cards = common::test_cards();
    let root = temp_dirs("many");
    let (_, first) = played(&cards, 9);
    let (_, second) = played(&cards, 13);
    let good = root.join("good.kamo");
    cardsim_app::write_file(&good, &first).expect("the record writes");
    let other = root.join("other.kamo");
    cardsim_app::write_file(&other, &second).expect("the record writes");
    let broken = root.join("broken.kamo");
    std::fs::write(&broken, "not a record\n").expect("the file writes");

    let mut store = open(&root);
    // 1つ目を取り込み、ごみ箱に入れる。ごみ箱の中だけにある記録は、もう一度取り込める。
    let Imported::Record(id) = import_kamo(&mut store, &good).expect("the record imports") else {
        panic!("a record file is imported as a record");
    };
    store.trash_record(id).expect("the record is trashed");

    let report =
        cardsim_app::import_kamo_files(&mut store, &[good.clone(), broken.clone(), other.clone()]);
    assert_eq!(
        report.records, 2,
        "the trash-only copy and the other record"
    );
    assert_eq!(report.existing, 0, "the trashed copy does not count");
    assert_eq!(report.failures.len(), 1, "the broken file is reported");
    assert_eq!(report.failures[0].path, broken);
    assert!(
        matches!(report.failures[0].error, ImportError::Invalid(_)),
        "the failure has the reason of a broken file"
    );
    assert_eq!(
        store.list_records().expect("the records list").len(),
        2,
        "the broken file leaves no row and the other files are kept"
    );

    // ごみ箱の外にある記録と同じハッシュの取り込みは、入れずに「もうある」。
    let report = cardsim_app::import_kamo_files(&mut store, &[good, other]);
    assert_eq!(report.records, 0);
    assert_eq!(report.existing, 2);
    assert!(report.failures.is_empty());
    assert_eq!(
        store.list_records().expect("the records list").len(),
        2,
        "no duplicate row is added"
    );

    // 1つだけ取り込む口も、もうある記録には `Imported::Existing` を返す。
    let path = root.join("again.kamo");
    cardsim_app::write_file(&path, &first).expect("the record writes");
    let Imported::Existing(_) =
        import_kamo(&mut store, &path).expect("the record imports as an existing record")
    else {
        panic!("a live copy is reported as existing");
    };
    let _ = std::fs::remove_dir_all(root);
}
