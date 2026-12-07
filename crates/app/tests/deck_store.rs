//! 利用者のDBへのデッキの取り込みと書き出し。カードIDテーブルを知る検査はここで確かめる。
//!
//! 表・版・書き込みの単位は `cardsim-store` のテストが確かめる。
//! ここは `.damo` の検査、形式の確定、注釈と行の順によらないこと、対局を始められることを見る。

mod common;

use std::path::{Path, PathBuf};

use cardsim_app::{
    Annotated, CardEntry, CardId, DataDirs, Format, FormatKind, UserStore, check_deck, export_deck,
    import_deck, load_deck, write_deck,
};

/// テストのデータディレクトリ。`name` ごとに分ける。
fn temp_dirs(name: &str) -> DataDirs {
    let root =
        std::env::temp_dir().join(format!("cardsim-deck-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("a temporary root");
    DataDirs::new(root)
}

/// DBを開く。
fn open(dirs: &DataDirs) -> UserStore {
    UserStore::open(&dirs.user_db()).expect("the store opens")
}

/// テストのデータディレクトリに `.damo` を書く。
fn write_damo(dirs: &DataDirs, name: &str, text: &str) -> PathBuf {
    let path = dirs.root().join(name);
    std::fs::write(&path, text).expect("the deck is written");
    path
}

/// 取り込むデータの最新のアンリミテッド。
fn latest(cards: &cardsim_app::Cards) -> Format {
    let environment = cards.data_environment();
    Format::new(
        FormatKind::Unlimited {
            limits: cardsim_cards::newest_serial(cardsim_cards::LIMITS),
        },
        environment,
    )
}

/// 取り込み、一覧、書き出しで、同じデッキ（カードと枚数・名前・クラス・形式）に戻る。
#[test]
fn a_deck_round_trips_through_the_store() {
    let cards = common::test_cards();
    let dirs = temp_dirs("round-trip");
    let deck = common::test_sword();
    let source = write_damo(&dirs, "test_sword.damo", &write_deck(&deck));
    let mut store = open(&dirs);

    let id = import_deck(&mut store, &source, &cards).expect("the deck imports");
    let listed = store.list_decks().expect("the decks are listed");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, id);
    assert_eq!(listed[0].name(), "test sword");
    assert_eq!(listed[0].file.class(), deck.class());
    assert_eq!(listed[0].file.format(), Some(latest(&cards)));

    let exported = dirs.root().join("exported.damo");
    export_deck(&store, id, &exported, cards.catalog()).expect("the deck exports");
    let written = load_deck(&exported).expect("the exported deck is readable");
    assert_eq!(written.deck.name(), deck.deck.name());
    assert_eq!(written.class(), deck.class());
    assert_eq!(written.format(), Some(latest(&cards)));
    let before: Vec<CardEntry> = deck.deck.cards.iter().map(|card| card.value).collect();
    let after: Vec<CardEntry> = written.deck.cards.iter().map(|card| card.value).collect();
    assert_eq!(after, before, "the cards and their counts come back");
    assert!(
        exported_is_canonical(&exported, &cards),
        "the export is in the canonical form"
    );

    // 書き出した名前・クラス・カード・形式は、表の行と同じ。
    assert_eq!(written.deck.name(), listed[0].file.deck.name());
    assert_eq!(written.class(), listed[0].file.class());
    assert_eq!(written.format(), listed[0].file.format());

    // 既にあるファイルは上書きしない。
    let error = export_deck(&store, id, &exported, cards.catalog())
        .expect_err("the file is not overwritten");
    assert!(error.contains("refusing to overwrite"), "{error}");
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// `path` の `.damo` が、`format` の行から始まりカードIDの昇順の `card` の行を持ち、カード名の生成の注釈が付いているか。
fn exported_is_canonical(path: &Path, cards: &cardsim_app::Cards) -> bool {
    let catalog = cards.catalog();
    let text = std::fs::read_to_string(path).expect("the export is readable");
    let mut ids = Vec::new();
    let mut has_format = false;
    let mut card_lines = Vec::new();
    for line in text.lines() {
        if line.starts_with("format ") {
            has_format = true;
        }
        if let Some(rest) = line.strip_prefix("card ") {
            let id: u32 = rest
                .split_whitespace()
                .next()
                .expect("a card id")
                .parse()
                .expect("a number");
            ids.push(id);
            card_lines.push(line.to_string());
        }
    }
    let ascending = ids.windows(2).all(|pair| pair[0] < pair[1]);
    let named = ids.iter().zip(&card_lines).all(|(&id, line)| {
        catalog
            .get(CardId::new(id))
            .is_some_and(|meta| line.contains(&format!("[{}]", meta.def.name)))
    });
    has_format && ascending && named
}

/// `format` の行の無い `.damo` は、取り込むデータの最新のアンリミテッドを書く。
#[test]
fn a_deck_without_a_format_row_gets_the_latest_unlimited() {
    let cards = common::test_cards();
    let dirs = temp_dirs("format-latest");
    let deck = common::test_sword();
    assert_eq!(deck.format(), None);
    let source = write_damo(&dirs, "latest.damo", &write_deck(&deck));
    let mut store = open(&dirs);
    let id = import_deck(&mut store, &source, &cards).expect("the deck imports");
    let stored = store.deck(id).expect("the deck is readable");
    assert_eq!(
        stored.expect("the deck is stored").file.format(),
        Some(latest(&cards))
    );
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// `format` の行があれば、取り込むデータより古い環境でもその値を確定して書く。
#[test]
fn the_format_row_is_kept_as_it_was_imported() {
    let cards = common::test_cards();
    let dirs = temp_dirs("format-row");
    let mut deck = common::test_sword();
    let environment = cards.data_environment();
    let format = Format::rotation(environment);
    deck.format = Some(Annotated::new(format));
    let source = write_damo(&dirs, "old.damo", &write_deck(&deck));
    let mut store = open(&dirs);
    // 検査は取り込むデータの環境で行う（`format` は使わない）。
    let id = import_deck(&mut store, &source, &cards).expect("the deck imports");
    let stored = store.deck(id).expect("the deck is readable");
    assert_eq!(
        stored.expect("the deck is stored").file.format(),
        Some(format)
    );
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// 注釈と `card` の行の順の違う2つの `.damo` は、同じ表の中身になる。
#[test]
fn annotations_and_row_order_do_not_change_what_is_stored() {
    let cards = common::test_cards();
    let dirs = temp_dirs("same-content");
    let first = common::test_sword();
    let mut second = first.clone();
    second.deck.cards.reverse();
    for (index, card) in second.deck.cards.iter_mut().enumerate() {
        card.annotations.trailing = Some(format!("free note {index}"));
        card.annotations.generated.push(cardsim_app::Generated {
            word: 1,
            text: "別の注釈".to_string(),
        });
    }
    second
        .deck
        .name
        .as_mut()
        .expect("a name")
        .annotations
        .trailing = Some("the same name with a note".to_string());
    second.header.trailing = Some("a note on the damo line".to_string());
    let one = write_damo(&dirs, "first.damo", &write_deck(&first));
    let two = write_damo(&dirs, "second.damo", &write_deck(&second));
    let mut store = open(&dirs);
    import_deck(&mut store, &one, &cards).expect("the first deck imports");
    import_deck(&mut store, &two, &cards).expect("the second deck imports");
    let listed = store.list_decks().expect("the decks are listed");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].file, listed[1].file);
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// 検査に落ちるデッキは表に入らない。
#[test]
fn a_deck_that_fails_the_check_is_not_stored() {
    let cards = common::test_cards();
    let dirs = temp_dirs("invalid");
    let source = write_damo(
        &dirs,
        "broken.damo",
        "damo 1\ndeck-name \"broken\"\nclass sword\ncard 101 count:1\n",
    );
    let mut store = open(&dirs);
    let error = import_deck(&mut store, &source, &cards).expect_err("the deck is too small");
    assert!(error.contains("1 cards"), "{error}");
    assert!(
        store.list_decks().expect("the decks are listed").is_empty(),
        "the rows of the rejected deck are left"
    );
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// 印刷IDを含む `.damo` は取り込まない。対局を始める `Cards::deck_setup` も印刷IDを拒む。
#[test]
fn a_deck_with_a_printing_id_is_refused() {
    let cards = common::table_cards(None);
    let dirs = temp_dirs("printing-id");
    let mut deck = common::require_deck("sword_knights");
    let print = printing_id_that_differs(&cards);
    deck.deck.cards[0].value.id = CardId::new(print);
    let source = write_damo(&dirs, "printing.damo", &write_deck(&deck));
    let mut store = open(&dirs);
    let error = import_deck(&mut store, &source, &cards).expect_err("the deck has a printing id");
    assert!(error.contains(&print.to_string()), "{error}");
    assert!(error.contains("card definition id"), "{error}");
    assert!(store.list_decks().expect("the decks are listed").is_empty());
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// `format` の行の無い `.damo` は、最新のアンリミテッドとして検査して取り込む。
#[test]
fn a_deck_without_a_format_row_is_checked_as_unlimited() {
    let cards = common::table_cards(None);
    let dirs = temp_dirs("no-format-unlimited");
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/decks/env04/r2/abyss_mode.damo");
    let mut deck = load_deck(&source).expect("the fixture deck");
    // 形式の行を消すと、第4弾のカードは最新のローテーションでは使えないが、アンリミテッドでは使える。
    deck.format = None;
    let source = write_damo(&dirs, "abyss_mode.damo", &write_deck(&deck));
    let mut store = open(&dirs);
    let id =
        import_deck(&mut store, &source, &cards).expect("the old cards are usable in unlimited");
    let stored = store
        .deck(id)
        .expect("the deck is readable")
        .expect("stored");
    assert_eq!(stored.file.format(), Some(latest(&cards)));
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// `format` が古い環境を指すデッキも、その形式で検査して取り込む。
#[test]
fn an_old_format_row_is_checked_in_its_own_format() {
    let cards = common::table_cards(None);
    let dirs = temp_dirs("old-format");
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/decks/env04/r2/abyss_mode.damo");
    let deck = load_deck(&source).expect("the fixture deck");
    assert!(
        check_deck(
            &deck.deck_list(),
            deck.format(),
            cards.db(),
            cards.table(),
            cards.card_set()
        )
        .is_ok(),
        "the fixture is valid in the environment its format row names"
    );
    let source = write_damo(&dirs, "abyss_mode.damo", &write_deck(&deck));
    let mut store = open(&dirs);
    let id = import_deck(&mut store, &source, &cards)
        .expect("the deck is checked in the format its row names");
    let stored = store
        .deck(id)
        .expect("the deck is readable")
        .expect("stored");
    assert_eq!(stored.file.format(), deck.format());
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// `.damo` でないファイルは取り込まない。
#[test]
fn a_file_that_is_not_a_damo_deck_is_refused() {
    let cards = common::test_cards();
    let dirs = temp_dirs("extension");
    let source = write_damo(&dirs, "notes.txt", "damo 1\ndeck-name \"x\"\nclass sword\n");
    let mut store = open(&dirs);
    let error = import_deck(&mut store, &source, &cards).expect_err("not a deck");
    assert!(error.contains(".damo"), "{error}");
    assert!(store.list_decks().expect("the decks are listed").is_empty());
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// 取り込んだデッキは、対局を始める `Cards::deck_setup` まで通る。
#[test]
fn an_imported_deck_starts_a_game() {
    let cards = common::test_cards();
    let dirs = temp_dirs("deck-setup");
    let deck = common::test_sword();
    let source = write_damo(&dirs, "test_sword.damo", &write_deck(&deck));
    let mut store = open(&dirs);
    let id = import_deck(&mut store, &source, &cards).expect("the deck imports");
    let stored = store
        .deck(id)
        .expect("the deck is readable")
        .expect("stored");
    let setup = cards
        .deck_setup(
            42,
            [(&stored.file, stored.name()), (&stored.file, stored.name())],
            ["human", "greedy"],
        )
        .expect("the imported deck starts a game");
    assert_eq!(setup.decks[0].len(), 40);
    let _ = std::fs::remove_dir_all(dirs.root());
}

/// このカードIDテーブルで、カード定義のIDと値の違う印刷IDを1つ返す。
fn printing_id_that_differs(cards: &cardsim_app::Cards) -> u32 {
    for card in cards.table().iter() {
        let definition = card.def.id.raw();
        if let Some(&print) = cards
            .table()
            .printings_of(card.def.id)
            .iter()
            .find(|&&print| print != definition)
        {
            return print;
        }
    }
    panic!("the card ID table has no reprint");
}
