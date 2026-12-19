//! 文書の例を読んで、書き直すと一字一句同じになること。
//!
//! 正規の文書のファイルの形の例 [kamo:examples] を `common` に写している。
//! 文書の例を変えたら、ここの文字列も同じに変える。

mod common;

use cardsim_kamo::{parse_deck, parse_guess, parse_record, write_deck, write_guess, write_record};

// 書き手の出力を読んで書き直すと一字一句同じになる [kamo:canonical]。
#[test]
fn the_reproducible_record_writes_the_same_text() {
    let record = parse_record(common::REPRODUCIBLE).expect("the example is readable");
    assert_eq!(write_record(&record), common::REPRODUCIBLE);
}

#[test]
fn the_replay_only_record_writes_the_same_text() {
    let record = parse_record(common::REPLAY_ONLY).expect("the example is readable");
    assert_eq!(write_record(&record), common::REPLAY_ONLY);
}

#[test]
fn the_deck_writes_the_same_text() {
    let deck = parse_deck(common::DECK).expect("the example is readable");
    assert_eq!(write_deck(&deck), common::DECK);
}

#[test]
fn the_guess_writes_the_same_text() {
    let guess = parse_guess(common::GUESS).expect("the example is readable");
    assert_eq!(write_guess(&guess), common::GUESS);
}
