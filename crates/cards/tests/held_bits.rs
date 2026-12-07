//! 能力の集合 `Held` の幅。
//!
//! 場のカードは「まだ持っている印刷の能力」をビットの集合（`Held`）で持つ。
//! 幅は16なので、1枚のカードの能力の数が幅を超えると、超えた分のビットが無く、その能力は働かない。
//! データの全カードで、幅に収まることを確かめる。
//! 幅を広げるときは、このテストの数字と `Held` の型を一緒に直す。

use cardsim_core::Held;

mod common;

/// 能力の数が最大のカードでも `Held` の幅に収まる。
#[test]
fn no_card_has_more_abilities_than_the_held_bits() {
    let db = common::card_db();
    let widest = db
        .iter()
        .max_by_key(|def| def.abilities.len())
        .expect("the catalog has cards");
    println!(
        "widest: {:?} '{}' with {} abilities",
        widest.id,
        widest.name,
        widest.abilities.len()
    );
    assert!(
        widest.abilities.len() <= Held::WIDTH,
        "{:?} has {} abilities, more than the {}-bit Held mask",
        widest.id,
        widest.abilities.len(),
        Held::WIDTH
    );
}

/// `Held::of` は `def` が印刷している能力の数だけビットを立てる。
#[test]
fn held_of_marks_exactly_the_cards_abilities() {
    let db = common::card_db();
    for def in db.iter() {
        let held = Held::of(def);
        for ai in 0..Held::WIDTH {
            assert_eq!(
                held.holds(ai),
                ai < def.abilities.len(),
                "{:?} '{}' ability {ai}",
                def.id,
                def.name
            );
        }
    }
}
