//! 目録の名前を `CardDb` に上書きし、カードIDテーブルに無い自作のカードを足す。

use cardsim_core::{CardDb, CardDef, CardId};
use cardsim_data::{CardCatalog, ImportedCard, ImportedCatalog};

/// カードIDテーブルにある公式の形のID。
const OFFICIAL: u32 = 10021110;
/// 公式の形でないID（自作のカード）。
const CUSTOM: u32 = 1;
/// 公式の形だが、カードIDテーブルに無いID。
const UNKNOWN: u32 = 19901110;

/// 取り込む1枚。カード定義そのもの（再録ではない）。
fn imported(id: u32, name: &str) -> ImportedCard {
    ImportedCard {
        id,
        base_card_id: id,
        name: name.to_string(),
        card_set_id: 10010,
        ..Default::default()
    }
}

fn catalog(cards: Vec<ImportedCard>) -> CardCatalog {
    CardCatalog::from_import(ImportedCatalog {
        fetched_at: None,
        cards,
    })
    .expect("the cards load")
}

/// 表の1枚。名前は `card-<id>`。
fn table_card() -> CardDef {
    CardDef {
        id: CardId::new(OFFICIAL),
        name: format!("card-{OFFICIAL}"),
        ..Default::default()
    }
}

#[test]
fn the_catalog_sets_only_the_names_of_the_table_cards() {
    let mut db = CardDb::new();
    db.insert(CardDef {
        cost: 2,
        atk: 1,
        life: 3,
        ..table_card()
    });
    // 目録の数値は表と違えておく。公式のカードの数値はカードIDテーブルだけが正。
    catalog(vec![ImportedCard {
        cost: 7,
        atk: 7,
        life: 7,
        ..imported(OFFICIAL, "公式のカード")
    }])
    .overlay(&mut db);
    let def = db.get(CardId::new(OFFICIAL));
    assert_eq!(def.name, "公式のカード");
    assert_eq!(
        (def.cost, def.atk, def.life),
        (2, 1, 3),
        "the values of an official card stay those of the card ID table"
    );
}

#[test]
fn the_catalog_adds_a_card_without_an_official_id_but_not_an_unknown_official_card() {
    let mut db = CardDb::new();
    catalog(vec![
        ImportedCard {
            cost: 7,
            atk: 7,
            life: 7,
            ..imported(CUSTOM, "自作のカード")
        },
        imported(UNKNOWN, "知らないカード"),
    ])
    .overlay(&mut db);
    // 公式の形でないIDは、目録の値で入る。
    assert!(db.contains(CardId::new(CUSTOM)), "a custom card enters");
    let def = db.get(CardId::new(CUSTOM));
    assert_eq!(def.name, "自作のカード");
    assert_eq!(
        (def.cost, def.atk, def.life),
        (7, 7, 7),
        "the custom card's value comes from the catalog"
    );
    // 公式の8桁のIDはカードIDテーブルだけが正で、目録にしか無いカードは入れない。
    assert!(
        !db.contains(CardId::new(UNKNOWN)),
        "a card outside the card ID table must not be in the db"
    );
}
