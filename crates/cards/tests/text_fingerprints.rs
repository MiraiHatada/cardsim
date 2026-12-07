//! 文面のフィンガープリントの表そのものの検査：壊れた行を拒むこと、カードIDからハッシュを引けること、表の行がスクリプトのあるカードと過不足なく一致すること。
//! 取得したデータは読まない。

use cardsim_cards::{TextFingerprints, text_fingerprints};
use cardsim_core::CardId;

#[test]
fn a_hash_is_looked_up_by_card_id() {
    let table = TextFingerprints::parse("10021110 0123456789abcdef\n10021120 fedcba9876543210\n")
        .expect("the table is valid");

    assert_eq!(
        table.fingerprint(CardId::new(10021110)),
        Some(0x0123_4567_89ab_cdef)
    );
    assert_eq!(
        table.fingerprint(CardId::new(10021120)),
        Some(0xfedc_ba98_7654_3210)
    );
    assert_eq!(table.fingerprint(CardId::new(10021130)), None);
    assert_eq!(table.len(), 2);
}

#[test]
fn broken_rows_are_rejected_with_the_line_number() {
    let cases = [
        ("a hash is missing", "10021110\n", "line 1"),
        (
            "the hash is too short",
            "10021110 0123456789abcde\n",
            "16 hex digits",
        ),
        (
            "the hash is not hexadecimal",
            "10021110 0123456789abcdeg\n",
            "16 hex digits",
        ),
        (
            "the card id is not a number",
            "card 0123456789abcdef\n",
            "not a number",
        ),
        (
            "the ids are not ascending",
            "10021120 0123456789abcdef\n10021110 fedcba9876543210\n",
            "line 2",
        ),
        (
            "the same id appears twice",
            "10021110 0123456789abcdef\n10021110 fedcba9876543210\n",
            "appears twice",
        ),
    ];
    for (what, text, expected) in cases {
        let error =
            TextFingerprints::parse(text).expect_err("a broken fingerprint table must be rejected");
        assert!(
            error.contains(expected),
            "{what}: the error does not contain {expected:?}: {error}"
        );
        assert!(
            error.contains("line"),
            "{what}: the error does not name the line: {error}"
        );
    }

    let error = TextFingerprints::parse("10021110 0123456789abcdef")
        .expect_err("the last line must end with a newline");
    assert!(error.contains("newline"), "{error}");
}

#[test]
fn the_table_holds_every_scripted_card() {
    let table = text_fingerprints();
    let missing: Vec<CardId> = cardsim_cards::scripted()
        .into_iter()
        .filter(|&id| table.fingerprint(id).is_none())
        .collect();
    assert!(
        missing.is_empty(),
        "scripted cards missing from text_fingerprints.txt (regenerate it): {missing:?}"
    );
    // 逆向き：スクリプトを消したカードの行が残ると、`data_drift` がスクリプトの無いカードの文面まで比べる。
    // スクリプトのあるカードがすべて表にあるので、数が同じなら余分な行は無い。
    let scripted: std::collections::BTreeSet<CardId> =
        cardsim_cards::scripted().into_iter().collect();
    assert_eq!(
        table.len(),
        scripted.len(),
        "text_fingerprints.txt has rows for cards without a script (regenerate it)"
    );
}
