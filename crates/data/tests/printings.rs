//! 印刷をカード定義へ寄せる取り込みと、再録と原書の食い違いの検査（取り込むレコードを直接書く）。

use cardsim_core::{CardId, CardKind, Class, Rarity};
use cardsim_data::{CardCatalog, CardText, CatalogError, ImportedCard, ImportedCatalog, PrintId};

/// 取り込む印刷。`base` が `id` と違えば再録。
fn card(id: u32, base: u32, set: u32, image: &str) -> ImportedCard {
    ImportedCard {
        id,
        base_card_id: base,
        name: "試験用のカード".to_string(),
        class: Class::Rune,
        kind: CardKind::Spell,
        cost: 1,
        atk: 0,
        life: 0,
        rarity: Some(Rarity::Bronze),
        tribes: Vec::new(),
        is_token: false,
        rotation: true,
        card_set_id: set,
        text: CardText::plain_lines("Xは2から始まる。"),
        image_hash: image.to_string(),
        text_fingerprint: 0x1234,
        ..Default::default()
    }
}

fn load(cards: Vec<ImportedCard>) -> Result<CardCatalog, CatalogError> {
    CardCatalog::from_import(ImportedCatalog {
        fetched_at: None,
        cards,
    })
}

#[test]
fn a_reprint_is_one_card_definition_with_two_printings() {
    let catalog = load(vec![
        card(100, 100, 10001, "original-art"),
        card(200, 100, 10008, "reprint-art"),
    ])
    .expect("a reprint with the same fields loads");

    assert_eq!(catalog.len(), 1, "one card definition");
    let definition = CardId::new(100);
    assert_eq!(
        catalog.printings_of(definition),
        [PrintId(100), PrintId(200)],
        "the original and the reprint, in id order"
    );
    assert!(
        catalog.get(CardId::new(200)).is_none(),
        "the reprint is no card definition"
    );
    let original = catalog.printing(PrintId(100)).expect("the original print");
    assert_eq!(original.card, definition);
    assert_eq!(original.card_set_id, 10001);
    let reprint = catalog.printing(PrintId(200)).expect("the reprint");
    assert_eq!(reprint.card, definition);
    assert_eq!(reprint.card_set_id, 10008);
    assert_eq!(reprint.image_hash, "reprint-art");
    // カード定義の絵は原書の絵。
    assert_eq!(
        catalog.get(definition).expect("the definition").image_hash,
        "original-art"
    );
    assert_eq!(catalog.card_of(PrintId(200)), Some(definition));
    assert_eq!(catalog.card_of(PrintId(100)), Some(definition));

    // 外から来たIDの変換。印刷IDは原書の定義を示すエラーにする。
    assert_eq!(catalog.card_definition(100), Ok(definition));
    let error = catalog.card_definition(200).expect_err("a printing id");
    assert!(error.contains("200"), "{error}");
    assert!(
        error.contains("100"),
        "the error does not name the definition: {error}"
    );
    let error = catalog.card_definition(999).expect_err("an unknown id");
    assert!(error.contains("not in the card data"), "{error}");

    // 弾は印刷ごとに持ち、どれかの印刷が属する弾にカード定義を数える。
    assert!(catalog.card_set(1).contains(&definition));
    assert!(catalog.card_set(8).contains(&definition));
    assert!(catalog.card_set(9).is_empty());
    assert_eq!(catalog.latest_card_set(), 8);
}

#[test]
fn a_card_id_twice_stops_the_import() {
    let error = load(vec![
        card(100, 100, 10001, "art"),
        card(100, 100, 10008, "art"),
    ])
    .expect_err("the same print twice");
    let CatalogError::Invalid(message) = error;
    assert!(message.contains("100"), "{message}");
    assert!(message.contains("twice"), "{message}");
}

#[test]
fn a_missing_base_card_id_stops_the_import() {
    let error = load(vec![
        card(100, 100, 10001, "original-art"),
        card(200, 999, 10008, "reprint-art"),
    ])
    .expect_err("a missing original");
    let CatalogError::Invalid(message) = error;
    assert!(message.contains("200"), "{message}");
    assert!(
        message.contains("999"),
        "the message does not name the missing card: {message}"
    );
}

#[test]
fn a_chain_of_reprints_stops_the_import() {
    let error = load(vec![
        card(100, 100, 10001, "original-art"),
        card(200, 100, 10008, "reprint-art"),
        card(300, 200, 10009, "second-reprint-art"),
    ])
    .expect_err("a reprint of a reprint");
    let CatalogError::Invalid(message) = error;
    assert!(message.contains("300"), "{message}");
    assert!(message.contains("200"), "{message}");
    assert!(message.contains("100"), "{message}");
}

/// 食い違いのエラーが、再録と原書のIDと欄の名前を示すか。`mutate` は再録を書き換える。
fn assert_mismatch(mutate: impl FnOnce(&mut ImportedCard), field: &str) {
    let mut reprint = card(200, 100, 10008, "reprint-art");
    mutate(&mut reprint);
    let error = load(vec![card(100, 100, 10001, "original-art"), reprint])
        .expect_err("a difference from the original");
    let CatalogError::Invalid(message) = error;
    assert!(message.contains("200"), "{message}");
    assert!(message.contains("100"), "{message}");
    assert!(
        message.contains(field),
        "the message does not name the field: {message}"
    );
}

#[test]
fn numbers_class_kind_tribes_and_rarity_must_match_the_original() {
    assert_mismatch(|c| c.cost = 2, "cost");
    assert_mismatch(|c| c.atk = 1, "attack");
    assert_mismatch(|c| c.life = 1, "life");
    assert_mismatch(|c| c.class = Class::Dragon, "class");
    assert_mismatch(|c| c.kind = CardKind::Follower, "card kind");
    assert_mismatch(
        |c| c.tribes = vec![(1, "試験のタイプ".to_string())],
        "tribes",
    );
    assert_mismatch(|c| c.rarity = Some(Rarity::Silver), "rarity");
}

#[test]
fn the_rotation_mark_and_text_must_match_the_original() {
    assert_mismatch(|c| c.rotation = false, "rotation");
    assert_mismatch(|c| c.text_fingerprint = 0x5678, "text fingerprint");
}

#[test]
fn the_catalog_keeps_the_fetch_time() {
    let catalog = CardCatalog::from_import(ImportedCatalog {
        fetched_at: Some("2026-11-01T00:00:00+00:00".to_string()),
        cards: vec![card(100, 100, 10001, "art")],
    })
    .expect("one card");
    assert_eq!(catalog.fetched_at(), Some("2026-11-01T00:00:00+00:00"));
    let without = load(vec![card(100, 100, 10001, "art")]).expect("one card");
    assert_eq!(without.fetched_at(), None);
}
