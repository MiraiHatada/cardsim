//! 画面に出すデッキの検査と、デッキの `format` の行が指す組んだときの環境。
//!
//! 検査そのものは `cardsim-deckcheck` のテストが見る。

use cardsim_app::{
    Annotated, Annotations, CardEntry, CardId, CardSet, Cards, Class, DeckBody, DeckFile,
    DeckProblem, Environment, Format, FormatKind, LimitId, deck_created_card_set,
    deck_created_environment,
};
use cardsim_cards::{CardIdTable, TableCard, TablePrinting};
use cardsim_core::{CardDb, CardDef, CardKind};
use cardsim_data::{CardCatalog, CardText, ImportedCard, ImportedCatalog};

/// 古い環境（第4弾）のカード。
const OLD: u32 = 100;
/// 新しい環境（第10弾）のカード。
const NEW: u32 = 200;

fn card(id: u32, set: u32, name: &str) -> ImportedCard {
    ImportedCard {
        id,
        base_card_id: id,
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        rotation: true,
        card_set_id: set,
        text: CardText::plain_lines("試験の文面"),
        ..Default::default()
    }
}

/// 試験の2枚のレコード。
fn records() -> Vec<ImportedCard> {
    vec![
        card(OLD, 10004, "古いカード"),
        card(NEW, 10010, "新しいカード"),
    ]
}

/// 第4弾と第10弾の1枚ずつの目録。
fn catalog() -> CardCatalog {
    CardCatalog::from_import(ImportedCatalog {
        fetched_at: None,
        cards: records(),
    })
    .expect("the cards load")
}

/// レコードから作ったカードデータベースとカードIDテーブル。印刷は定義に足さない。
fn db_and_table(records: &[ImportedCard]) -> (CardDb, CardIdTable) {
    let mut db = CardDb::new();
    let mut cards = Vec::new();
    for record in records
        .iter()
        .filter(|record| record.id == record.base_card_id)
    {
        let def = CardDef {
            id: CardId::new(record.id),
            name: record.name.clone(),
            class: record.class,
            kind: record.kind,
            cost: record.cost,
            atk: record.atk,
            life: record.life,
            ..CardDef::default()
        };
        db.insert(def.clone());
        cards.push(TableCard {
            def,
            is_token: record.is_token,
        });
    }
    let printings = records.iter().map(|record| TablePrinting {
        id: record.id,
        card: CardId::new(record.base_card_id),
        card_set_id: record.card_set_id,
    });
    let table = CardIdTable::from_parts(cards, printings).expect("the table is valid");
    (db, table)
}

fn format(card_set: u8, revision: u8) -> Annotated<Format> {
    Annotated::new(Format::rotation(Environment::new(card_set, revision)))
}

/// 古いカードと新しいカードを3枚ずつ持つデッキ。枚数は40でないが、形式の検査だけを見る。
fn deck() -> DeckFile {
    DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(Class::Sword),
        deck: DeckBody {
            name: None,
            cards: [OLD, NEW]
                .map(|id| {
                    Annotated::new(CardEntry {
                        id: CardId::new(id),
                        count: 3,
                    })
                })
                .to_vec(),
        },
    }
}

#[test]
fn the_format_row_is_the_created_environment_and_its_card_set() {
    let mut file = deck();
    file.format = Some(format(10, 3));
    assert_eq!(
        deck_created_environment(&file),
        Some(Environment::new(10, 3))
    );
    assert_eq!(deck_created_card_set(&file), Some(CardSet::new(10)));

    let plain = deck();
    assert_eq!(deck_created_card_set(&plain), None);
    assert_eq!(deck_created_environment(&plain), None);
}

/// 画面の検査は、`format` が別の環境を指していても対局の形式（データの環境のローテーション）で行う。
#[test]
fn the_game_screen_checks_the_deck_in_the_format_of_the_game() {
    let catalog = catalog();
    let (db, table) = db_and_table(&records());
    let cards = Cards::from_parts(db, catalog, table);
    let mut file = deck();
    file.format = Some(format(4, 0));
    let problems: Vec<DeckProblem> = cards
        .deck_rejections([(&file, "old-format"), (&file, "second")])
        .into_iter()
        .filter(|rejection| rejection.deck == "old-format")
        .map(|rejection| rejection.problem)
        .collect();
    assert_eq!(
        problems,
        vec![
            DeckProblem::Incomplete { cards: 6 },
            DeckProblem::Unavailable {
                cards: vec![CardId::new(OLD)],
            },
        ]
    );
}

/// アンリミテッドで一覧の連番を持つ `format` の行からも、組んだときの環境を読む。
#[test]
fn the_created_environment_is_read_from_an_unlimited_row_with_a_limits_serial() {
    let mut file = deck();
    file.format = Some(Annotated::new(Format::new(
        FormatKind::Unlimited {
            limits: LimitId::new(3),
        },
        Environment::new(4, 0),
    )));
    assert_eq!(
        deck_created_environment(&file),
        Some(Environment::new(4, 0))
    );
}

#[test]
fn the_deck_list_is_sorted_by_file_name() {
    let decks = cardsim_app::list_decks(std::path::Path::new("fixtures/decks/env10/r1"))
        .or_else(|_| cardsim_app::list_decks(std::path::Path::new("../../fixtures/decks/env10/r1")))
        .expect("the deck files are in the repository");
    assert!(decks.len() >= 2);
    let names: Vec<_> = decks.iter().map(|(path, _)| path.clone()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}
