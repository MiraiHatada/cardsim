//! 対局の保存・取り込み・書き出しを、利用者のDBの記録の表につなぐ。

use std::path::{Path, PathBuf};

use cardsim_app::{
    Cards, GameSetup, Imported, Notice, RecordId, Session, UserStore, export_record, import_kamo,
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

/// 保存した記録はDBに残り、書き出すと保存した原文がそのまま戻る。
#[test]
fn a_saved_record_is_stored_and_exported_as_the_same_text() {
    let cards = common::test_cards();
    let root = temp_dirs("save-export");
    let mut store = open(&root);
    let (mut session, record) = played(&cards, 7);

    let id = session
        .save_record(&cards, &mut store)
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
    assert!(error.contains("0000000000000000"), "{error}");
    assert_eq!(
        store.guesses(id).expect("the guesses are listed").len(),
        1,
        "the refused guess leaves no row"
    );

    let _ = std::fs::remove_dir_all(root);
}

/// `.kamo` でないファイル、読めない原文、正規形でない原文は取り込まない。
#[test]
fn a_bad_record_file_is_not_imported() {
    let root = temp_dirs("refused");
    let mut store = open(&root);
    let (_, record) = played(&common::test_cards(), 11);

    let wrong_extension = root.join("game.txt");
    cardsim_app::write_file(&root.join("game.kamo"), &record).expect("the record writes");
    std::fs::write(&wrong_extension, "kamo 1 record full\n").expect("the file writes");
    let error = import_kamo(&mut store, &wrong_extension).expect_err("not a .kamo file");
    assert!(error.contains(".kamo"), "{error}");

    let broken = root.join("broken.kamo");
    std::fs::write(&broken, "not a record\n").expect("the file writes");
    assert!(import_kamo(&mut store, &broken).is_err());

    let not_canonical = root.join("not-canonical.kamo");
    let text = write_record(&record).replace(
        "format rotation environment:",
        "format rotation revision:0 environment:",
    );
    std::fs::write(&not_canonical, text).expect("the file writes");
    assert!(import_kamo(&mut store, &not_canonical).is_err());

    assert!(
        store
            .list_records()
            .expect("the records are listed")
            .is_empty(),
        "the refused records are not stored"
    );
    let _ = std::fs::remove_dir_all(root);
}
