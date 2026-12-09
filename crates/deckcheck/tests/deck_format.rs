//! デッキの `format` の行が指す形式で検査すること [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
//!
//! 小さな自作のカードで確かめる。取得したカードデータは読まない。

use cardsim_cards::{CardIdTable, Limit, TableCard, TablePrinting};
use cardsim_core::{CardDb, CardDef, CardId, CardKind, CardSet, Class};
use cardsim_deckcheck::{DeckProblem, check_deck, check_deck_in};
use cardsim_loadout::{DeckList, Environment, Format, FormatKind, LimitId};

/// 古い環境（第4弾）のカード。
const OLD: u32 = 100;
/// 新しい環境（第10弾）のカード。
const NEW: u32 = 200;
/// 古いカードの別の印刷（印刷IDは定義IDと違う）。
const OLD_PRINT: u32 = 101;

/// 印刷：印刷ID・定義ID・弾の番号。
struct Printing {
    id: u32,
    card: u32,
    card_set: u32,
}

/// 試験のカード定義。`id` は定義ID。
fn card(id: u32, name: &str) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: name.to_string(),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost: 1,
        atk: 1,
        life: 1,
        ..Default::default()
    }
}

/// 第4弾のカードと第10弾のカードの定義。
fn definitions() -> Vec<CardDef> {
    vec![card(OLD, "古いカード"), card(NEW, "新しいカード")]
}

/// 2枚の定義の印刷。それぞれ自分の定義の印刷。
fn printings() -> Vec<Printing> {
    vec![
        Printing {
            id: OLD,
            card: OLD,
            card_set: 10004,
        },
        Printing {
            id: NEW,
            card: NEW,
            card_set: 10010,
        },
    ]
}

/// 古いカードの別の印刷を足した印刷。
fn printings_with_a_reprint() -> Vec<Printing> {
    let mut printings = printings();
    printings.push(Printing {
        id: OLD_PRINT,
        card: OLD,
        card_set: 10004,
    });
    printings
}

/// 定義と印刷から作ったカードデータベースとカードIDテーブル。
fn db_and_table(definitions: &[CardDef], printings: &[Printing]) -> (CardDb, CardIdTable) {
    let mut db = CardDb::new();
    let mut cards = Vec::new();
    for definition in definitions {
        db.insert(definition.clone());
        cards.push(TableCard {
            def: definition.clone(),
            is_token: false,
        });
    }
    let table = CardIdTable::from_parts(
        cards,
        printings.iter().map(|printing| TablePrinting {
            id: printing.id,
            card: CardId::new(printing.card),
            card_set_id: printing.card_set,
        }),
    )
    .expect("the table is valid");
    (db, table)
}

/// 古いカードと新しいカードを3枚ずつ持つデッキ。枚数は40でないが、形式の検査だけを見る。
fn deck() -> DeckList {
    DeckList::from_entries(Class::Sword, [OLD, NEW].map(|id| (CardId::new(id), 3)))
}

#[test]
fn the_format_row_selects_the_environment_of_the_check() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck(
        &deck(),
        Some(Format::rotation(Environment::new(4, 0))),
        &db,
        &table,
        CardSet::new(10),
    )
    .expect_err("the new card is outside the old environment");
    assert_eq!(
        problems,
        vec![
            DeckProblem::Incomplete { cards: 6 },
            DeckProblem::Unavailable {
                cards: vec![CardId::new(NEW)],
            },
        ]
    );
}

/// `format` の行の無いデッキは、最新のアンリミテッドとして検査する（第4弾のカードも使える） [kamo:deck]。
#[test]
fn a_deck_without_a_format_row_is_checked_as_the_newest_unlimited() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck(&deck(), None, &db, &table, CardSet::new(10))
        .expect_err("the deck does not have 40 cards");
    assert_eq!(problems, vec![DeckProblem::Incomplete { cards: 6 }]);
}

/// 第10弾のカード14種だけで組んだ40枚（13種を3枚と1種を1枚）は、`format` の行が無ければ最新のアンリミテッドで通る。
#[test]
fn a_deck_of_new_cards_without_a_format_row_passes() {
    let ids: Vec<u32> = (300..314).collect();
    let definitions: Vec<CardDef> = ids
        .iter()
        .map(|&id| card(id, &format!("新しいカード{id}")))
        .collect();
    let printings: Vec<Printing> = ids
        .iter()
        .map(|&id| Printing {
            id,
            card: id,
            card_set: 10010,
        })
        .collect();
    let (db, table) = db_and_table(&definitions, &printings);
    let deck = DeckList::from_entries(
        Class::Sword,
        ids.iter()
            .enumerate()
            .map(|(index, &id)| (CardId::new(id), if index == 13 { 1 } else { 3 })),
    );
    assert_eq!(
        check_deck(&deck, None, &db, &table, CardSet::new(10)),
        Ok(())
    );
}

/// 古いカードと新しいカードを同じアンリミテッドのデッキで使える。
#[test]
fn unlimited_uses_every_card_set_up_to_its_environment() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck(
        &deck(),
        Some(Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(0),
            },
            Environment::new(10, 1),
        )),
        &db,
        &table,
        CardSet::new(4),
    )
    .expect_err("the deck is short; both cards are usable");
    assert_eq!(problems, vec![DeckProblem::Incomplete { cards: 6 }]);
}

#[test]
fn the_environment_can_be_given_to_the_check_directly() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck_in(
        &deck(),
        &db,
        &table,
        Format::rotation(Environment::new(10, 0)),
        cardsim_cards::LIMITS,
    )
    .expect_err("the old card is outside the newest environment");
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

/// 偽の一覧。古いカードは禁止（上限0）、新しいカードは1枚まで。
static CAPS: &[(CardId, u8)] = &[(CardId::new(OLD), 0), (CardId::new(NEW), 1)];
static LIMITS: &[Limit] = &[Limit {
    id: LimitId::new(1),
    applied_on: "2000-01-01",
    caps: CAPS,
}];

#[test]
fn the_limits_of_the_list_cap_the_copies_in_unlimited() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck_in(
        &deck(),
        &db,
        &table,
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(1),
            },
            Environment::new(10, 0),
        ),
        LIMITS,
    )
    .expect_err("the list caps both names");
    assert_eq!(
        problems,
        vec![
            DeckProblem::Incomplete { cards: 6 },
            DeckProblem::TooManyCopies {
                card: CardId::new(OLD),
                cards: vec![CardId::new(OLD)],
                count: 3,
                limit: 0,
            },
            DeckProblem::TooManyCopies {
                card: CardId::new(NEW),
                cards: vec![CardId::new(NEW)],
                count: 3,
                limit: 1,
            },
        ]
    );
}

#[test]
fn infinity_does_not_read_the_limits_list() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck_in(
        &deck(),
        &db,
        &table,
        Format::new(FormatKind::Infinity, Environment::new(10, 0)),
        LIMITS,
    )
    .expect_err("the deck is short");
    assert_eq!(problems, vec![DeckProblem::Incomplete { cards: 6 }]);
}

/// 連番0は一覧が1つも出ていない時点を指すので、一覧が出た後でも禁止・制限を適用しない。
#[test]
fn the_empty_limits_list_is_empty_after_a_list_exists() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck_in(
        &deck(),
        &db,
        &table,
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(0),
            },
            Environment::new(10, 0),
        ),
        LIMITS,
    )
    .expect_err("the deck is short");
    // 連番0を一覧に無い連番として断らず、空の一覧として検査する（枚数の問題だけ）。
    assert_eq!(problems, vec![DeckProblem::Incomplete { cards: 6 }]);
}

#[test]
fn the_limits_count_printings_of_a_card_together() {
    let (db, table) = db_and_table(&definitions(), &printings_with_a_reprint());
    let deck = DeckList::from_entries(
        Class::Sword,
        [OLD, OLD_PRINT, NEW].map(|id| (CardId::new(id), 1)),
    );
    let problems = check_deck_in(
        &deck,
        &db,
        &table,
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(1),
            },
            Environment::new(10, 0),
        ),
        LIMITS,
    )
    .expect_err("the printing and the definition are the same card and share the cap");
    assert_eq!(
        problems,
        vec![
            DeckProblem::Incomplete { cards: 3 },
            DeckProblem::TooManyCopies {
                card: CardId::new(OLD),
                cards: vec![CardId::new(OLD), CardId::new(OLD_PRINT)],
                count: 2,
                limit: 0,
            },
        ]
    );
    // インフィニティは一覧を読まないので、枚数の問題だけになる。
    assert_eq!(
        check_deck_in(
            &deck,
            &db,
            &table,
            Format::new(FormatKind::Infinity, Environment::new(10, 0)),
            LIMITS,
        ),
        Err(vec![DeckProblem::Incomplete { cards: 3 }])
    );
}

#[test]
fn a_limits_serial_newer_than_the_list_is_refused() {
    let (db, table) = db_and_table(&definitions(), &printings());
    let problems = check_deck_in(
        &deck(),
        &db,
        &table,
        Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(2),
            },
            Environment::new(10, 0),
        ),
        LIMITS,
    )
    .expect_err("the list has no version 2");
    assert_eq!(
        problems,
        vec![DeckProblem::UnknownLimits {
            serial: LimitId::new(2),
            newest: LimitId::new(1),
        }]
    );
}
