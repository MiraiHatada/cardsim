//! デッキ編集画面のカード検索条件。

mod common;

use cardsim_app::{CardId, Cards, Class, DeckCardFilter, FormatWord, FoundCard, newest_format};
use cardsim_core::{CardDef, CardKind};
use cardsim_data::{CardCatalog, CardText};

use common::{OLD_CARD, cards_with_an_old_card};

/// 剣士の名前を、ニュートラルのフォロワーの文面に書いた `Cards`。
fn cards_naming_a_card_in_another_text() -> Cards {
    let db = cardsim_testcards::db();
    let table = cardsim_testcards::table_of(&db);
    let metas = db.iter().map(|def| {
        let mut meta = cardsim_testcards::meta(def);
        if def.id == CardId::new(301) {
            meta.text = CardText::plain_lines("「試験剣士イ」を手札に加える");
        }
        meta
    });
    let catalog = CardCatalog::from_metas(10010, metas).expect("the card ids are distinct");
    Cards::from_parts(db, catalog, table)
}

fn found(cards: &Cards, filter: &DeckCardFilter) -> Vec<u32> {
    cards
        .search_deck_cards(filter)
        .into_iter()
        .map(|found| found.card.raw())
        .collect()
}

#[test]
fn the_first_conditions_are_the_class_of_the_deck_and_neutral_cards_that_can_be_used() {
    let cards = common::test_cards();
    let filter = DeckCardFilter::new(Class::Sword);
    assert_eq!(filter.classes, [Class::Sword, Class::Neutral]);
    assert!(filter.usable_only);
    assert!(!filter.has_conditions());
    let ids = found(&cards, &filter);
    assert!(ids.contains(&101) && ids.contains(&301));
    assert!(!ids.contains(&201), "a dragon card is not shown");
}

#[test]
fn a_word_finds_both_a_name_and_a_text() {
    let cards = cards_naming_a_card_in_another_text();
    let mut filter = DeckCardFilter::new(Class::Sword);
    filter.word = " 試験剣士イ ".to_string();
    // 101は名前、301は文面だけに当たる。
    assert_eq!(found(&cards, &filter), [101, 301]);
}

#[test]
fn unusable_cards_are_shown_only_when_usable_only_is_off() {
    let cards = cards_with_an_old_card();
    let mut filter = DeckCardFilter::new(Class::Sword);
    assert!(!found(&cards, &filter).contains(&OLD_CARD.raw()));
    filter.usable_only = false;
    let shown = cards.search_deck_cards(&filter);
    assert!(shown.contains(&FoundCard {
        card: OLD_CARD,
        usable: false
    }));
    assert!(shown.contains(&FoundCard {
        card: CardId::new(101),
        usable: true
    }));

    // アンリミテッドでは、古いカードも使える。
    let unlimited = newest_format(FormatWord::Unlimited, cards.table());
    let cards = cards.for_format(unlimited).expect("the newest unlimited");
    filter.usable_only = true;
    assert!(found(&cards, &filter).contains(&OLD_CARD.raw()));
}

/// コストが0、10、12のカードを足した `Cards`。
fn cards_with_extreme_costs() -> Cards {
    let mut db = cardsim_testcards::db();
    for (id, cost) in [(8000, 0), (8012, 12), (8010, 10)] {
        db.insert(CardDef {
            id: CardId::new(id),
            name: format!("cost {cost}"),
            class: Class::Sword,
            kind: CardKind::Follower,
            cost,
            atk: 1,
            life: 1,
            ..CardDef::default()
        });
    }
    let catalog = cardsim_testcards::catalog_of(&db);
    let table = cardsim_testcards::table_of(&db);
    Cards::from_parts(db, catalog, table)
}

fn costs(cards: &Cards, filter: &DeckCardFilter) -> Vec<u8> {
    let mut costs: Vec<u8> = found(cards, filter)
        .into_iter()
        .map(|id| cards.db().get(CardId::new(id)).cost)
        .collect();
    costs.dedup();
    costs
}

#[test]
fn a_cost_step_is_pressed_extended_and_released() {
    let cards = cards_with_extreme_costs();
    let mut filter = DeckCardFilter::new(Class::Sword);
    filter.press_cost(1);
    assert_eq!(filter.cost_range(), Some((1, 1)));
    assert_eq!(costs(&cards, &filter), [0, 1], "the first step is 0 and 1");
    filter.press_cost(10);
    assert_eq!(
        costs(&cards, &filter),
        [10, 12],
        "the last step is 10 or more"
    );
    filter.press_cost(3);
    filter.extend_cost(5);
    assert_eq!(costs(&cards, &filter), [3, 4, 5]);
    // 起点から反対側にも広げられる。
    filter.extend_cost(2);
    assert_eq!(filter.cost_range(), Some((2, 3)));
    // 範囲の中の段を押すと、その段だけになる。
    filter.press_cost(2);
    assert_eq!(filter.cost_range(), Some((2, 2)));
    filter.press_cost(2);
    assert_eq!(filter.cost_range(), None, "pressing it again releases it");
    filter.extend_cost(4);
    assert_eq!(filter.cost_range(), Some((4, 4)));
}

#[test]
fn clearing_keeps_the_classes_and_usable_only() {
    let mut filter = DeckCardFilter::new(Class::Sword);
    filter.classes = vec![Class::Neutral];
    filter.usable_only = false;
    assert!(!filter.has_conditions());
    filter.word = "剣".to_string();
    assert!(filter.has_conditions());
    filter.clear();
    assert!(!filter.has_conditions());
    assert_eq!(filter.classes, [Class::Neutral]);
    assert!(!filter.usable_only);

    filter.press_cost(2);
    filter.kinds = vec![CardKind::Spell];
    assert!(filter.has_conditions());
    filter.clear();
    assert!(!filter.has_conditions());
    let mut expected = DeckCardFilter::new(Class::Sword);
    expected.classes = vec![Class::Neutral];
    expected.usable_only = false;
    assert_eq!(filter, expected);
}
