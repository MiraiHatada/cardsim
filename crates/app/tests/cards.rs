//! 画面に渡すカードデータ。[`Cards::deck_art_keys`] が返す両デッキの絵のキー。

use std::collections::BTreeSet;

use cardsim_app::{AgentRecord, Cards, DeckFile, GameSetup, PlayerRecord, Session};
use cardsim_core::{CardDb, CardDef, CardId};
use cardsim_data::CardCatalog;
use cardsim_testcards::DECK_ART_KEYS;

mod common;

fn player(deck: &DeckFile) -> PlayerRecord {
    cardsim_app::deck_player(deck, "human")
}

/// 自作の2つのデッキで始めた対局。
fn session(cards: &Cards) -> Session {
    let (sword, dragon) = (common::test_sword(), common::test_dragon());
    let setup = GameSetup::new(
        7,
        [sword.deck_list().expand(), dragon.deck_list().expand()],
        [player(&sword), player(&dragon)],
    );
    Session::start(cards, setup).expect("the decks are valid")
}

#[test]
fn the_deck_keys_are_exactly_the_pictures_of_both_decks() {
    let cards = common::test_cards();
    let keys = cards.deck_art_keys(&session(&cards));

    let found: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    let expected: BTreeSet<&str> = DECK_ART_KEYS.into_iter().collect();
    assert_eq!(found, expected, "the keys of the pictures of both decks");
    assert_eq!(keys.len(), DECK_ART_KEYS.len(), "a key is repeated");
}

#[test]
fn the_deck_keys_are_the_same_on_every_call() {
    let cards = common::test_cards();
    let session = session(&cards);
    assert_eq!(
        cards.deck_art_keys(&session),
        cards.deck_art_keys(&session),
        "the order of the keys is not deterministic"
    );
}

#[test]
fn a_session_without_a_setup_has_no_deck_keys() {
    let cards = common::test_cards();
    assert!(cards.deck_art_keys(&Session::default()).is_empty());
}

/// 絵のキーの無いカードは読むファイルが無いので、キーに出さない。
#[test]
fn a_card_without_a_picture_has_no_key() {
    let def = CardDef {
        id: CardId::new(1),
        name: "no picture".to_string(),
        ..Default::default()
    };
    let mut db = CardDb::new();
    db.insert(def.clone());
    let mut meta = cardsim_testcards::meta(&def);
    meta.image_hash = String::new();
    meta.evo_image_hash = None;
    let catalog = CardCatalog::from_metas(10009, [meta]).expect("one card");
    let table = cardsim_testcards::table_of(&db);
    let cards = Cards::from_parts(db, catalog, table);

    let deck = vec![CardId::new(1); 40];
    let setup = GameSetup::new(
        7,
        [deck.clone(), deck],
        [
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
            PlayerRecord::new(
                None,
                cardsim_app::SeatClass::Class(cardsim_app::Class::Sword),
                AgentRecord::new("human"),
            ),
        ],
    );
    let session = Session::start(&cards, setup).expect("a game");
    assert!(cards.deck_art_keys(&session).is_empty());
}
