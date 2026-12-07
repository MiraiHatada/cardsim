//! 取得したデータとカードIDテーブルの食い違いを、カードごとの向きで返すこと。
//!
//! 小さな目録とカードIDテーブルを手で作り、取得したデータ無しで回す。期待値は実装から作らず手で書く。

use std::fmt::Write as _;

use cardsim_cards::{
    CardIdTable, PATCH_3_1, PATCH_4_1, TableCard, TablePrinting, TextFingerprints,
};
use cardsim_core::{CardDef, CardId, CardKind, Class, Tribes};
use cardsim_data::{CardCatalog, CardMeta, ImportedCard, ImportedCatalog};
use cardsim_drift::{
    CardDrift, CardField, DataDrift, DriftAnswer, DriftDirection, FieldDrift, FieldValue,
    PrintingDifference, PrintingDrift, TextDrift, data_drift,
};

/// カードIDテーブルとデータの印刷の弾。
const SET: u32 = 10010;
/// 再録の印刷ID。
const REPRINT: u32 = 19001110;
/// PATCH(4,1) でコストが2から4へ変わったカード。能力は変わっていない。
const PATCHED: u32 = 10263310;
/// PATCH(3,1) でコストが10から9、攻撃力と体力が8から7へ変わったカード。
const SPLIT: u32 = 10173130;
/// PATCH(10,1) で能力が変わったカード。
const SCRIPT_CHANGED: u32 = 10514110;
/// どのパッチにも現れない公式の形のカード。
const UNPATCHED: u32 = 10041110;
/// どのパッチにも現れない公式の形のカード。
const OTHER: u32 = 10041120;

fn follower(id: u32, cost: u8, atk: i32, life: i32) -> CardDef {
    CardDef {
        id: CardId::new(id),
        name: format!("test card {id}"),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost,
        atk,
        life,
        ..CardDef::default()
    }
}

fn catalog(cards: impl IntoIterator<Item = CardMeta>) -> CardCatalog {
    CardCatalog::from_metas(SET, cards).expect("the cards have distinct ids")
}

fn imported_catalog(cards: Vec<ImportedCard>) -> CardCatalog {
    CardCatalog::from_import(ImportedCatalog {
        fetched_at: None,
        cards,
    })
    .expect("the records load")
}

/// カードIDテーブルの1行。
fn table_card(def: &CardDef) -> TableCard {
    TableCard {
        def: def.clone(),
        is_token: false,
    }
}

fn table_printing(id: u32, card: CardId, card_set_id: u32) -> TablePrinting {
    TablePrinting {
        id,
        card,
        card_set_id,
    }
}

fn table(
    cards: impl IntoIterator<Item = TableCard>,
    printings: impl IntoIterator<Item = TablePrinting>,
) -> CardIdTable {
    CardIdTable::from_parts(cards, printings).expect("the table is valid")
}

/// `def` 1枚の、目録の印刷と同じ弾の印刷1つを持つカードIDテーブル。
fn matching_table(def: &CardDef) -> CardIdTable {
    table(
        [table_card(def)],
        [table_printing(def.id.raw(), def.id, SET)],
    )
}

/// 空の文面のフィンガープリントの表で食い違いを求める。文面を比べないテストに使う。
fn data_drift_without_text(catalog: &CardCatalog, table: &CardIdTable) -> DataDrift {
    data_drift(catalog, table, &TextFingerprints::default())
}

/// 文面のフィンガープリントの表。ハッシュは手で書く。
fn fingerprints(rows: &[(u32, u64)]) -> TextFingerprints {
    let body = rows.iter().fold(String::new(), |mut body, (id, hash)| {
        let _ = writeln!(body, "{id} {hash:016x}");
        body
    });
    TextFingerprints::parse(&body).expect("the fingerprint table is valid")
}

/// `def` の文面のフィンガープリントを `text_fingerprint` にした目録のメタデータ。
fn meta_with_text(def: &CardDef, text_fingerprint: u64) -> CardMeta {
    CardMeta {
        text_fingerprint,
        ..cardsim_testcards::meta(def)
    }
}

/// 目録のレコード1枚。`base` が自分と違えば再録。
fn record(def: &CardDef, id: u32, base: u32, card_set_id: u32) -> ImportedCard {
    ImportedCard {
        id,
        base_card_id: base,
        name: def.name.clone(),
        class: def.class,
        kind: def.kind,
        cost: def.cost,
        atk: def.atk,
        life: def.life,
        rotation: true,
        card_set_id,
        ..ImportedCard::default()
    }
}

fn only_card(drift: &DataDrift) -> &CardDrift {
    assert_eq!(drift.cards().len(), 1, "{drift:?}");
    &drift.cards()[0]
}

#[test]
fn a_catalog_that_matches_the_table_agrees() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&def)]),
        &matching_table(&def),
    );
    assert_eq!(drift.answer(), DriftAnswer::Agree);
    assert!(drift.cards().is_empty());
}

#[test]
fn a_value_from_before_a_patch_makes_the_data_stale() {
    // カードIDテーブルはパッチの後（コスト4）。データはパッチの前（コスト2）のまま。
    let table_def = follower(PATCHED, 4, 0, 0);
    let data_def = follower(PATCHED, 2, 0, 0);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&data_def)]),
        &matching_table(&table_def),
    );

    assert_eq!(drift.answer(), DriftAnswer::Stale);
    assert_eq!(drift.count(DriftDirection::Stale), 1);
    let card = only_card(&drift);
    assert_eq!(card.id, CardId::new(PATCHED));
    assert_eq!(card.direction, DriftDirection::Stale);
    assert!(card.in_table);
    assert!(card.in_data);
    assert_eq!(
        card.fields,
        vec![FieldDrift {
            field: CardField::Cost,
            table: FieldValue::Cost(4),
            data: FieldValue::Cost(2),
            before: vec![PATCH_4_1],
        }]
    );
}

#[test]
fn a_value_that_matches_no_patch_makes_the_data_newer() {
    // データのコスト3は、パッチの「変更前」の2とも、カードIDテーブルの4とも違う。
    let table_def = follower(PATCHED, 4, 0, 0);
    let data_def = follower(PATCHED, 3, 0, 0);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&data_def)]),
        &matching_table(&table_def),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(card.direction, DriftDirection::Newer);
    assert_eq!(card.fields.len(), 1);
    assert_eq!(card.fields[0].before, Vec::new());
}

#[test]
fn a_card_only_in_the_data_is_newer() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&def)]),
        &CardIdTable::default(),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert!(card.in_data);
    assert!(!card.in_table);
    assert!(card.fields.is_empty());
    assert_eq!(
        card.printings,
        vec![PrintingDrift {
            printing: UNPATCHED,
            card: CardId::new(UNPATCHED),
            difference: PrintingDifference::OnlyInData,
        }]
    );
}

#[test]
fn a_card_only_in_the_table_is_stale() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let drift = data_drift_without_text(&CardCatalog::default(), &matching_table(&def));

    assert_eq!(drift.answer(), DriftAnswer::Stale);
    let card = only_card(&drift);
    assert!(card.in_table);
    assert!(!card.in_data);
    assert!(card.fields.is_empty());
    assert_eq!(
        card.printings,
        vec![PrintingDrift {
            printing: UNPATCHED,
            card: CardId::new(UNPATCHED),
            difference: PrintingDifference::OnlyInTable,
        }]
    );
}

#[test]
fn a_printing_only_in_the_table_is_stale() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&def)]),
        &table(
            [table_card(&def)],
            [
                table_printing(UNPATCHED, def.id, SET),
                table_printing(REPRINT, def.id, SET),
            ],
        ),
    );

    assert_eq!(drift.answer(), DriftAnswer::Stale);
    let card = only_card(&drift);
    assert!(card.fields.is_empty());
    assert_eq!(
        card.printings,
        vec![PrintingDrift {
            printing: REPRINT,
            card: def.id,
            difference: PrintingDifference::OnlyInTable,
        }]
    );
}

#[test]
fn a_printing_only_in_the_data_is_newer() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let records = vec![
        record(&def, UNPATCHED, UNPATCHED, SET),
        record(&def, REPRINT, UNPATCHED, SET),
    ];
    let drift = data_drift_without_text(&imported_catalog(records), &matching_table(&def));

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert!(card.fields.is_empty());
    assert_eq!(
        card.printings,
        vec![PrintingDrift {
            printing: REPRINT,
            card: def.id,
            difference: PrintingDifference::OnlyInData,
        }]
    );
}

#[test]
fn a_printing_in_another_set_is_newer() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&def)]),
        &table(
            [table_card(&def)],
            [table_printing(UNPATCHED, def.id, SET + 1)],
        ),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(
        card.printings,
        vec![PrintingDrift {
            printing: UNPATCHED,
            card: def.id,
            difference: PrintingDifference::CardSet {
                table: SET + 1,
                data: SET,
            },
        }]
    );
}

#[test]
fn a_printing_of_another_card_is_newer() {
    let def = follower(UNPATCHED, 2, 2, 2);
    let other = follower(OTHER, 3, 3, 3);
    let records = vec![
        record(&def, UNPATCHED, UNPATCHED, SET),
        record(&def, REPRINT, UNPATCHED, SET),
        record(&other, OTHER, OTHER, SET),
    ];
    let drift = data_drift_without_text(
        &imported_catalog(records),
        &table(
            [table_card(&def), table_card(&other)],
            [
                table_printing(UNPATCHED, def.id, SET),
                table_printing(OTHER, other.id, SET),
                table_printing(REPRINT, other.id, SET),
            ],
        ),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(card.id, def.id);
    assert_eq!(
        card.printings,
        vec![PrintingDrift {
            printing: REPRINT,
            card: def.id,
            difference: PrintingDifference::Card {
                table: other.id,
                data: def.id,
            },
        }]
    );
}

#[test]
fn fields_pulling_in_both_directions_choose_the_newer() {
    // コスト10はパッチの「変更前」。攻撃力9はどの「変更前」（8）とも違う。
    let table_def = follower(SPLIT, 9, 7, 7);
    let data_def = follower(SPLIT, 10, 9, 7);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&data_def)]),
        &matching_table(&table_def),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(card.direction, DriftDirection::Newer);
    assert_eq!(
        card.fields,
        vec![
            FieldDrift {
                field: CardField::Cost,
                table: FieldValue::Cost(9),
                data: FieldValue::Cost(10),
                before: vec![PATCH_3_1],
            },
            FieldDrift {
                field: CardField::Atk,
                table: FieldValue::Atk(7),
                data: FieldValue::Atk(9),
                before: Vec::new(),
            },
        ]
    );
}

#[test]
fn a_text_change_on_a_script_changed_card_makes_the_data_stale() {
    // 数値は同じで、文面だけが違う。PATCH(10,1) が能力を変えている。
    let def = follower(SCRIPT_CHANGED, 2, 2, 2);
    let table_text = 0x1111_1111_1111_1111;
    let data_text = 0x2222_2222_2222_2222;
    let drift = data_drift(
        &catalog([meta_with_text(&def, data_text)]),
        &matching_table(&def),
        &fingerprints(&[(SCRIPT_CHANGED, table_text)]),
    );

    assert_eq!(drift.answer(), DriftAnswer::Stale);
    let card = only_card(&drift);
    assert_eq!(card.direction, DriftDirection::Stale);
    assert!(card.fields.is_empty());
    assert_eq!(
        card.text,
        Some(TextDrift {
            table: table_text,
            data: data_text,
            direction: DriftDirection::Stale,
        })
    );
}

#[test]
fn a_text_change_without_a_script_change_makes_the_data_newer() {
    // 数値だけが変わった調整のカード（PATCH(4,1)）。カードIDテーブルとデータの数値は同じで、文面だけが違う。
    let def = follower(PATCHED, 4, 0, 0);
    let table_text = 0x1111_1111_1111_1111;
    let data_text = 0x2222_2222_2222_2222;
    let drift = data_drift(
        &catalog([meta_with_text(&def, data_text)]),
        &matching_table(&def),
        &fingerprints(&[(PATCHED, table_text)]),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(card.direction, DriftDirection::Newer);
    assert_eq!(
        card.text,
        Some(TextDrift {
            table: table_text,
            data: data_text,
            direction: DriftDirection::Newer,
        })
    );
}

#[test]
fn a_card_outside_the_text_table_is_not_compared() {
    // 文面のフィンガープリントの表には別のカードだけがある。文面が違っても比べない。
    let def = follower(UNPATCHED, 2, 2, 2);
    let drift = data_drift(
        &catalog([meta_with_text(&def, 0x2222_2222_2222_2222)]),
        &matching_table(&def),
        &fingerprints(&[(OTHER, 0x3333_3333_3333_3333)]),
    );

    assert_eq!(drift.answer(), DriftAnswer::Agree);
}

#[test]
fn a_value_from_before_a_patch_and_a_newer_text_choose_the_newer() {
    // コスト2はPATCH(4,1)の「変更前」。能力は変わっていないので、文面の違いはデータが新しいと読む。
    let table_def = follower(PATCHED, 4, 0, 0);
    let data_def = follower(PATCHED, 2, 0, 0);
    let drift = data_drift(
        &catalog([meta_with_text(&data_def, 0x2222_2222_2222_2222)]),
        &matching_table(&table_def),
        &fingerprints(&[(PATCHED, 0x1111_1111_1111_1111)]),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(card.direction, DriftDirection::Newer);
    assert_eq!(card.fields[0].before, vec![PATCH_4_1]);
    assert_eq!(
        card.text.expect("the text differs").direction,
        DriftDirection::Newer
    );
}

#[test]
fn a_value_newer_than_the_patches_and_an_older_text_choose_the_newer() {
    // コスト5はどの「変更前」とも違う（このカードのパッチは能力だけ）。文面は能力を変えた変更より古い。
    let table_def = follower(SCRIPT_CHANGED, 3, 0, 0);
    let data_def = follower(SCRIPT_CHANGED, 5, 0, 0);
    let drift = data_drift(
        &catalog([meta_with_text(&data_def, 0x2222_2222_2222_2222)]),
        &matching_table(&table_def),
        &fingerprints(&[(SCRIPT_CHANGED, 0x1111_1111_1111_1111)]),
    );

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    assert_eq!(card.direction, DriftDirection::Newer);
    assert!(card.fields[0].before.is_empty());
    assert_eq!(
        card.text.expect("the text differs").direction,
        DriftDirection::Stale
    );
}

#[test]
fn stale_and_newer_cards_together_are_mixed() {
    let only_data = follower(UNPATCHED, 2, 2, 2);
    let only_table = follower(OTHER, 2, 2, 2);
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&only_data)]),
        &matching_table(&only_table),
    );

    assert_eq!(drift.answer(), DriftAnswer::Mixed);
    assert_eq!(drift.count(DriftDirection::Stale), 1);
    assert_eq!(drift.count(DriftDirection::Newer), 1);
    let stale: Vec<CardId> = drift.stale().map(|card| card.id).collect();
    let newer: Vec<CardId> = drift.newer().map(|card| card.id).collect();
    assert_eq!(stale, vec![CardId::new(OTHER)]);
    assert_eq!(newer, vec![CardId::new(UNPATCHED)]);
    assert_eq!(
        drift.cards().iter().map(|card| card.id).collect::<Vec<_>>(),
        vec![CardId::new(UNPATCHED), CardId::new(OTHER)]
    );
}

#[test]
fn a_card_outside_the_official_id_form_is_not_compared() {
    let custom = follower(1, 7, 7, 7);
    // データにだけある自作のカード。
    let drift = data_drift_without_text(
        &catalog([cardsim_testcards::meta(&custom)]),
        &CardIdTable::default(),
    );
    assert_eq!(drift.answer(), DriftAnswer::Agree);
    // カードIDテーブルにだけある自作のカード。
    let drift = data_drift_without_text(&CardCatalog::default(), &matching_table(&custom));
    assert_eq!(drift.answer(), DriftAnswer::Agree);
}

#[test]
fn every_card_definition_field_is_compared() {
    let table_def = CardDef {
        id: CardId::new(UNPATCHED),
        name: "カードIDテーブルのカード".to_string(),
        class: Class::Sword,
        kind: CardKind::Follower,
        cost: 2,
        atk: 2,
        life: 2,
        tribes: Tribes::OFFICER,
        faith_link: Some(CardId::new(OTHER)),
        alt_forms: vec![CardId::new(REPRINT)],
        ..CardDef::default()
    };
    let data_def = CardDef {
        id: CardId::new(UNPATCHED),
        name: "データのカード".to_string(),
        class: Class::Dragon,
        kind: CardKind::Amulet,
        cost: 3,
        atk: 3,
        life: 4,
        tribes: Tribes::PIXIE,
        faith_link: None,
        alt_forms: vec![CardId::new(19001120)],
        ..CardDef::default()
    };
    let data = CardMeta {
        is_token: true,
        ..cardsim_testcards::meta(&data_def)
    };
    let drift = data_drift_without_text(&catalog([data]), &matching_table(&table_def));

    assert_eq!(drift.answer(), DriftAnswer::Newer);
    let card = only_card(&drift);
    let fields: Vec<(CardField, &FieldValue, &FieldValue)> = card
        .fields
        .iter()
        .map(|field| (field.field, &field.table, &field.data))
        .collect();
    assert_eq!(
        fields,
        vec![
            (
                CardField::Token,
                &FieldValue::Token(false),
                &FieldValue::Token(true),
            ),
            (
                CardField::Class,
                &FieldValue::Class(Class::Sword),
                &FieldValue::Class(Class::Dragon),
            ),
            (
                CardField::Kind,
                &FieldValue::Kind(CardKind::Follower),
                &FieldValue::Kind(CardKind::Amulet),
            ),
            (CardField::Cost, &FieldValue::Cost(2), &FieldValue::Cost(3),),
            (CardField::Atk, &FieldValue::Atk(2), &FieldValue::Atk(3)),
            (CardField::Life, &FieldValue::Life(2), &FieldValue::Life(4)),
            (
                CardField::Tribes,
                &FieldValue::Tribes(Tribes::OFFICER),
                &FieldValue::Tribes(Tribes::PIXIE),
            ),
            (
                CardField::FaithLink,
                &FieldValue::FaithLink(Some(CardId::new(OTHER))),
                &FieldValue::FaithLink(None),
            ),
            (
                CardField::AltForms,
                &FieldValue::AltForms(vec![CardId::new(REPRINT)]),
                &FieldValue::AltForms(vec![CardId::new(19001120)]),
            ),
        ]
    );
    // パッチに現れないカードなので、どの欄も「変更前」を持たない。
    assert!(card.fields.iter().all(|field| field.before.is_empty()));
}
