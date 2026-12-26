//! クレストと信仰の切り方の表の読み手。

use cardsim_cards::{CrestCrop, CrestIdTable, crest_id_table};
use cardsim_core::CardId;

fn error_of(text: &str) -> String {
    CrestIdTable::parse(text).expect_err("the row must be rejected")
}

#[test]
fn the_built_in_table_reads_and_names_the_parent_card() {
    let table = crest_id_table();
    let row = table.get(CardId::new(10_114_112)).expect("the row");
    assert_eq!(
        *row,
        CrestCrop {
            crest: CardId::new(10_114_112),
            evolved: false,
            x: 617,
            y: 337,
            diameter: 195,
        }
    );
    assert_eq!(row.parent(), CardId::new(10_114_110));
}

#[test]
fn rows_come_back_in_id_order() {
    let table = CrestIdTable::parse("12 1 500 350 195\n22 0 500 350 195\n").expect("two rows");
    let ids: Vec<u32> = table.iter().map(|row| row.crest.raw()).collect();
    assert_eq!(ids, [12, 22]);
    assert_eq!(table.len(), 2);
    assert!(table.get(CardId::new(12)).expect("12").evolved);
}

#[test]
fn a_row_with_the_wrong_number_of_columns_is_rejected_with_its_line() {
    let error = error_of("12 0 500 350 195\n22 0 500 350\n");
    assert!(error.contains("line 2"), "{error}");
    assert!(error.contains("5 columns"), "{error}");
    assert!(error_of("12 0 500 350 195 1\n").contains("5 columns"));
    assert!(error_of("12  0 500 350 195\n").contains("5 columns"));
}

#[test]
fn a_field_that_is_not_a_number_or_out_of_range_is_rejected() {
    assert!(error_of("12 0 5x0 350 195\n").contains('x'));
    assert!(error_of("12 0 500 +350 195\n").contains('y'));
    assert!(error_of("12 2 500 350 195\n").contains("evolved"));
    assert!(error_of("12 0 1001 350 195\n").contains("above 1000"));
    assert!(error_of("12 0 500 350 0\n").contains("above zero"));
}

#[test]
fn ids_that_do_not_rise_are_rejected() {
    let back = error_of("22 0 500 350 195\n12 0 500 350 195\n");
    assert!(back.contains("line 2"), "{back}");
    assert!(error_of("12 0 500 350 195\n12 0 500 350 195\n").contains("unique"));
    assert!(error_of("12 0 500 350 195").contains("newline"));
}

/// 直径195の丸は、絵の幅530の中で半径51.675画素。
/// 横は98〜902、縦は76〜924が絵に収まる。
#[test]
fn a_circle_that_leaves_the_art_is_rejected() {
    for row in [
        "12 0 98 350 195",
        "12 0 902 350 195",
        "12 0 500 76 195",
        "12 0 500 924 195",
    ] {
        assert!(CrestIdTable::parse(&format!("{row}\n")).is_ok(), "{row}");
    }
    for row in [
        "12 0 97 350 195",
        "12 0 903 350 195",
        "12 0 500 75 195",
        "12 0 500 925 195",
    ] {
        assert!(
            error_of(&format!("{row}\n")).contains("leaves the art"),
            "{row}"
        );
    }
}
