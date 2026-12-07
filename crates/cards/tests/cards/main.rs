//! カードのスクリプトが働くことを確かめるテスト。クラスごとのモジュール。カードIDテーブルとスクリプトだけを読む。

// カードIDテーブルとスクリプトの補助は、クレートのほかのテストと1つにまとめる（`tests/common/mod.rs`）。
#[path = "../common/mod.rs"]
mod common;

mod abyss;
mod dragon;
mod forest;
mod haven;
mod neutral;
mod portal;
mod rune;
mod sword;

/// 信仰を持つカードは、印刷された5枚だけ [rule:faith.cards]。
#[test]
fn the_five_faith_cards_are_the_printed_ones() {
    let db = common::card_db();
    let mut ids: Vec<u32> = db
        .iter()
        .filter(|def| def.faith.is_some())
        .map(|def| def.id.raw())
        .collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        vec![10354110, 10614120, 10624120, 10634120, 10664120],
        "the cards with a printed faith"
    );
}
