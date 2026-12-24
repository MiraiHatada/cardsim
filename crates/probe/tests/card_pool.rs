//! デッキに入れるカードのプールから、親から作る形を外す（カードIDテーブルのカード）。

use std::collections::BTreeSet;

use cardsim_core::{CardId, Class};
use cardsim_probe::fuzz;

/// 【結晶】の親と形。(card:10661110) と(card:10661112)。
const CRYSTAL_PARENT: CardId = CardId::new(10661110);
const CRYSTAL_FORM: CardId = CardId::new(10661112);
/// 【アクセラレート】の親と形。
/// (card:10671110) と(card:10671112)。
const ACCELERATE_PARENT: CardId = CardId::new(10671110);
const ACCELERATE_FORM: CardId = CardId::new(10671112);

/// 親から作る形（【結晶】と【アクセラレート】）のID。カードIDテーブルの `alt_forms` から作る。
fn alt_form_ids(db: &cardsim_core::CardDb) -> BTreeSet<CardId> {
    db.iter()
        .flat_map(|def| def.alt_forms.iter().copied())
        .collect()
}

/// カードIDテーブルのカードでも、同じ判定が働く。
#[test]
fn the_table_keeps_alt_forms_out_of_the_pools() {
    let db = cardsim_cards::card_db();
    let forms = alt_form_ids(&db);
    assert!(!forms.is_empty(), "no alt form in the card ID table");
    for class in fuzz::CLASSES {
        let pool = fuzz::card_pool(&db, class);
        for &form in &forms {
            assert!(!pool.contains(&form), "{form} is in the {class:?} pool");
        }
    }
    // 親カードはスクリプトがある場合に限り、自分のクラスのプールに入る。ニュートラルなら全クラスに入る。
    let scripted: BTreeSet<CardId> = cardsim_cards::scripted().into_iter().collect();
    for def in db.iter() {
        for &form in &def.alt_forms {
            assert!(forms.contains(&form));
            let class = def.class;
            assert_eq!(
                fuzz::card_pool(&db, class).contains(&def.id),
                scripted.contains(&def.id),
                "{} is in the {class:?} pool only when it has a script",
                def.id
            );
        }
    }
}

#[test]
fn the_set_weight_repeats_only_the_favored_cards() {
    let pool = [CardId::new(1), CardId::new(2), CardId::new(3)];
    let favored: BTreeSet<CardId> = [CardId::new(2)].into();
    let weighted = fuzz::weight_pool(&pool, &favored, 4);
    let count = |id: CardId| weighted.iter().filter(|&&x| x == id).count();
    assert_eq!(count(CardId::new(1)), 1);
    assert_eq!(count(CardId::new(2)), 4);
    assert_eq!(count(CardId::new(3)), 1);
    assert_eq!(pool.len(), 3, "the input pool must not change");
}

/// 親から作る形（【結晶】と【アクセラレート】）は、親がプールにあり、形はプールにない。
#[test]
fn a_parent_is_in_the_pool_and_its_alt_form_is_not() {
    let db = cardsim_cards::card_db();
    for (class, parent, form) in [
        (Class::Haven, CRYSTAL_PARENT, CRYSTAL_FORM),
        (Class::Portal, ACCELERATE_PARENT, ACCELERATE_FORM),
    ] {
        // カードIDテーブルでも、形は親の `alt_forms` に載っている。
        assert!(
            db.get(parent).alt_forms.contains(&form),
            "{form} is not an alt form of {parent}"
        );
        let pool = fuzz::card_pool(&db, class);
        assert!(pool.contains(&parent), "{parent} is missing from {class:?}");
        assert!(!pool.contains(&form), "{form} is in the {class:?} pool");
    }
}
