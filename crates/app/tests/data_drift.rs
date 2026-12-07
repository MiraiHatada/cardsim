//! `Cards` が持つ目録・カードIDテーブル・文面のフィンガープリントの表で食い違いを答えること。
//!
//! 小さな目録とカードIDテーブルを手で作り、取得したデータ無しで回す。期待値は実装から作らず手で書く。

use cardsim_app::Cards;
use cardsim_cards::{CardIdTable, TableCard, TablePrinting};
use cardsim_core::{CardDb, CardDef, CardId, CardKind, Class};
use cardsim_data::{CardCatalog, CardMeta};

/// カードIDテーブルとデータの印刷の弾。
const SET: u32 = 10010;
/// PATCH(4,1) でコストが2から4へ変わったカード。能力は変わっていない。
const PATCHED: u32 = 10263310;

fn follower(cost: u8) -> CardDef {
    CardDef {
        id: CardId::new(PATCHED),
        name: format!("test card {PATCHED}"),
        class: Class::Neutral,
        kind: CardKind::Follower,
        cost,
        atk: 2,
        life: 2,
        ..CardDef::default()
    }
}

fn catalog(def: &CardDef, text_fingerprint: u64) -> CardCatalog {
    CardCatalog::from_metas(
        SET,
        [CardMeta {
            text_fingerprint,
            ..cardsim_testcards::meta(def)
        }],
    )
    .expect("one card")
}

/// `def` 1枚の、目録の印刷と同じ弾の印刷1つを持つカードIDテーブル。
fn matching_table(def: &CardDef) -> CardIdTable {
    CardIdTable::from_parts(
        [TableCard {
            def: def.clone(),
            is_token: false,
        }],
        [TablePrinting {
            id: def.id.raw(),
            card: def.id,
            card_set_id: SET,
        }],
    )
    .expect("the table is valid")
}

/// `Cards` は作るときに読んだ文面のフィンガープリントの表で比べ、`data_drift` を何度呼んでも同じ文面の違いを返す。
/// 表が空だと文面の違いが出ないので、持った表を使っていることも確かめる。
#[test]
fn cards_answers_the_same_text_drift_on_every_call() {
    let text = cardsim_cards::text_fingerprints()
        .fingerprint(CardId::new(PATCHED))
        .expect("the card has a text fingerprint");
    let data_text = !text;
    let def = follower(4);
    let cards = Cards::from_parts(
        CardDb::new(),
        catalog(&def, data_text),
        matching_table(&def),
    );
    let first = cards.data_drift();
    assert_eq!(first.cards().len(), 1, "{first:?}");
    let card = &first.cards()[0];
    assert_eq!(
        card.text.as_ref().map(|drift| (drift.table, drift.data)),
        Some((text, data_text)),
        "the text drift compares against the table the cards hold"
    );
    assert_eq!(cards.data_drift(), first, "the drift changed between calls");
}
