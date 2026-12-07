//! カードIDの桁の読み。
//!
//! 期待値は取得データから作らず、桁の表から手で書く。

use cardsim_core::{
    CardDb, CardDef, CardForm, CardId, CardSet, CardSetSlot, Class, PrintedKind, Rarity,
};

/// 桁の表からカードIDを組み立てる。各桁は `code()` の読む位置に置く。
fn id_of(set: u32, class: u32, rarity: u32, kind: u32, serial: u32, form: u32) -> u32 {
    set * 100_000 + class * 10_000 + rarity * 1_000 + kind * 100 + serial * 10 + form
}

fn code(id: u32) -> cardsim_core::CardCode {
    CardId::new(id)
        .code()
        .unwrap_or_else(|| panic!("card {id} should have a digit reading"))
}

#[test]
fn reads_the_digits_of_an_official_id() {
    // 10131320：第1弾（card_set_id 10001）のルーン・スペル、ブロンズ。
    let code = code(10_131_320);
    assert_eq!(code.set, CardSetSlot::CardSet(CardSet::new(1)));
    assert_eq!(code.set.card_set(), Some(CardSet::new(1)));
    assert_eq!(code.set.card_set_id(), 10_001);
    assert!(!code.set.is_token());
    assert_eq!(code.class, Class::Rune);
    assert_eq!(code.rarity, Rarity::Bronze);
    assert_eq!(code.rarity.number(), 1);
    assert_eq!(code.kind, PrintedKind::Spell);
    assert_eq!(code.serial, 2);
    assert_eq!(code.form, CardForm::Base);
    assert!(!code.is_token());
    assert!(!CardId::new(10_131_320).is_token_set());
    assert_eq!(CardId::new(10_131_320).raw(), 10_131_320);
    assert_eq!(CardId::new(10_131_320).parent(), None);
}

#[test]
fn reads_tokens_and_derived_cards() {
    // 90051130：先頭が900の弾のトークン。8桁目は0。
    let token = code(90_051_130);
    assert_eq!(token.set, CardSetSlot::Token);
    assert_eq!(token.set.card_set(), None);
    assert_eq!(token.set.card_set_id(), 90_000);
    assert!(token.set.is_token());
    assert_eq!(token.class, Class::Abyss);
    assert_eq!(token.rarity, Rarity::Bronze);
    assert_eq!(token.kind, PrintedKind::Follower);
    assert_eq!(token.serial, 3);
    assert_eq!(token.form, CardForm::Base);
    assert!(token.is_token());
    assert!(CardId::new(90_051_130).is_token_set());
    assert_eq!(CardId::new(90_051_130).parent(), None);

    // 10412312：クレスト。親の10412310はスペル。
    let crest = code(10_412_312);
    assert_eq!(crest.set.card_set_id(), 10_004);
    assert_eq!(crest.class, Class::Forest);
    assert_eq!(crest.rarity, Rarity::Silver);
    assert_eq!(crest.kind, PrintedKind::Spell);
    assert_eq!(crest.serial, 1);
    assert_eq!(crest.form, CardForm::Derived);
    assert!(crest.is_token());
    assert_eq!(
        CardId::new(10_412_312).parent(),
        Some(CardId::new(10_412_310))
    );

    // 10962122：【結晶】のアミュレット。親の10962120はフォロワー。
    let crystal = code(10_962_122);
    assert_eq!(crystal.class, Class::Haven);
    assert_eq!(crystal.kind, PrintedKind::Follower);
    assert_eq!(crystal.form, CardForm::Derived);
    assert_eq!(
        CardId::new(10_962_122).parent(),
        Some(CardId::new(10_962_120))
    );

    // 10624122：【信仰】の項目。親の10624120はフォロワー。
    let faith = code(10_624_122);
    assert_eq!(faith.rarity, Rarity::Legend);
    assert_eq!(faith.kind, PrintedKind::Follower);
    assert_eq!(
        CardId::new(10_624_122).parent(),
        Some(CardId::new(10_624_120))
    );
}

#[test]
fn reads_newer_sets_and_serial_numbers() {
    // 110の弾のcard_set_idは10010。
    let next = code(id_of(110, 1, 1, 1, 1, 0));
    assert_eq!(next.set.card_set_id(), 10_010);
    assert!(!next.is_token());
    assert_eq!(next.class, Class::Forest);
    assert_eq!(next.serial, 1);
    // 読める弾の上限は199で、card_set_idは10099。
    assert_eq!(code(id_of(199, 1, 1, 1, 1, 0)).set.card_set_id(), 10_099);
    assert!(!CardId::new(id_of(110, 1, 1, 1, 1, 0)).is_token_set());

    // 通し番号は9まで読む。
    let seventh = code(id_of(100, 1, 1, 1, 7, 0));
    assert_eq!(seventh.serial, 7);
    let ninth = code(id_of(100, 1, 1, 1, 9, 0));
    assert_eq!(ninth.serial, 9);
}

#[test]
fn rejects_ids_outside_the_table() {
    // 弾は100〜199と900だけ。200は表に無い。
    assert_eq!(CardId::new(id_of(200, 1, 1, 1, 1, 0)).code(), None);
    // クラスは0〜7。
    assert_eq!(CardId::new(id_of(100, 8, 1, 1, 1, 0)).code(), None);
    // レアリティは1〜4。
    assert_eq!(CardId::new(id_of(100, 1, 0, 1, 1, 0)).code(), None);
    assert_eq!(CardId::new(id_of(100, 1, 5, 1, 1, 0)).code(), None);
    // 印刷された種類は1〜3。
    assert_eq!(CardId::new(id_of(100, 1, 1, 0, 1, 0)).code(), None);
    assert_eq!(CardId::new(id_of(100, 1, 1, 4, 1, 0)).code(), None);
    // 通し番号は1〜9。
    assert_eq!(CardId::new(id_of(100, 1, 1, 1, 0, 0)).code(), None);
    // 8桁目は0か2。
    assert_eq!(CardId::new(id_of(100, 1, 1, 1, 1, 1)).code(), None);
    assert_eq!(CardId::new(id_of(100, 1, 1, 1, 1, 3)).code(), None);
}

#[test]
fn a_card_set_number_outside_the_digits_is_refused() {
    assert_eq!(CardSet::new(0).number(), 0);
    assert_eq!(CardSet::new(0).card_set_id(), 10_000);
    assert_eq!(CardSet::new(10).card_set_id(), 10_010);
    assert_eq!(CardSet::new(CardSet::MAX).number(), CardSet::MAX);
    assert_eq!(
        CardSet::try_new(CardSet::MAX),
        Some(CardSet::new(CardSet::MAX))
    );
    assert_eq!(CardSet::try_new(CardSet::MAX + 1), None);
}

#[test]
#[should_panic(expected = "a card set number must be 0..=99")]
fn a_card_set_number_above_the_max_is_not_created() {
    let _ = CardSet::new(CardSet::MAX + 1);
}

#[test]
fn rejects_ids_that_are_not_eight_digits() {
    for raw in [0, 1, 12, 123, 1_011_110, 100_001_110, 999_999_999] {
        assert_eq!(CardId::new(raw).code(), None, "card {raw}");
        assert_eq!(CardId::new(raw).parent(), None, "card {raw}");
        assert!(!CardId::new(raw).is_token_set(), "card {raw}");
    }
}

#[test]
fn parent_is_the_base_id_for_a_derived_card() {
    assert_eq!(
        CardId::new(10_962_122).parent(),
        Some(CardId::new(10_962_120))
    );
    assert_eq!(CardId::new(10_962_120).parent(), None);
    assert_eq!(CardId::new(123).parent(), None);
}

#[test]
fn displays_the_raw_number() {
    assert_eq!(format!("{}", CardId::new(10_131_320)), "10131320");
    assert_eq!(format!("{}", CardId::new(123)), "123");
}

/// `CardDb` はカードIDの昇順に回る。カードの表は `UnordMap` なので、`iter` が並べる。
#[test]
fn the_card_database_iterates_in_card_id_order() {
    let mut db = CardDb::new();
    for id in [30, 10, 20] {
        db.insert(CardDef {
            id: CardId::new(id),
            ..Default::default()
        });
    }
    let ids: Vec<u32> = db.iter().map(|def| def.id.raw()).collect();
    assert_eq!(ids, vec![10, 20, 30]);
}
