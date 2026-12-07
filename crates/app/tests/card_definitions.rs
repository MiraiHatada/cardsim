//! 記録のカードIDはカード定義のIDだけを受け付ける。
//!
//! 印刷ID（自身以外を指す `base_card_id` を持つID）は原書の定義を示してエラーにする。
//! デッキの印刷IDの検査そのものは `cardsim-deckcheck` のテストが見て、ここはエラーに出すデッキ名を見る。

use cardsim_app::{Annotated, Annotations, CardEntry, CardId, DeckBody, DeckFile, Session};
use cardsim_core::Game;
use cardsim_loadout::Environment;
use cardsim_record::{Format, Recorder, SeatInput};

mod common;

/// 第9弾の再録(card:10831310) と、その原書の(card:10131320)。
const REPRINT: u32 = 10831310;
const ORIGINAL: u32 = 10131320;

/// デッキ名の無い `.damo` のエラーは、拡張子を除いたファイル名で知らせる。
#[test]
fn a_printing_id_in_an_unnamed_deck_is_reported_by_its_file_name() {
    let cards = common::table_cards(None);
    let deck = DeckFile {
        header: Annotations::default(),
        format: None,
        class: Annotated::new(cardsim_app::Class::Sword),
        deck: DeckBody {
            name: None,
            cards: vec![Annotated::new(CardEntry {
                id: CardId::new(REPRINT),
                count: 1,
            })],
        },
    };
    let name = cardsim_app::deck_display_name(&deck, std::path::Path::new("unnamed.damo"));
    let error = cards
        .deck_setup(
            7,
            [(&deck, name.as_str()), (&deck, "other")],
            ["human", "human"],
        )
        .expect_err("a printing id in a deck");
    assert!(error.contains("deck \"unnamed\""), "{error}");
}

#[test]
fn a_record_with_a_printing_id_is_refused() {
    let cards = common::table_cards(None);
    let deck = vec![CardId::new(ORIGINAL); 12];
    let game = Game::new(cards.db(), [deck.clone(), deck.clone()], 7).expect("a valid deck");
    let recorder = Recorder::new(
        &game,
        [
            SeatInput {
                deck: deck.clone(),
                name: None,
                class: cardsim_app::Class::Sword,
                agent: "random".to_string(),
            },
            SeatInput {
                deck,
                name: None,
                class: cardsim_app::Class::Sword,
                agent: "random".to_string(),
            },
        ],
        Format::rotation(Environment::new(9, 1)),
    )
    .expect("the new game is sealed");
    let mut record = recorder.finish(&game);
    record.decks[0].deck.cards[0].value.id = CardId::new(REPRINT);

    let mut session = Session::default();
    let error = session
        .open(&cards, &record, "test record")
        .expect_err("a printing id in a record");
    assert!(error.contains(&REPRINT.to_string()), "{error}");
    assert!(
        error.contains(&ORIGINAL.to_string()),
        "the error does not name the card definition: {error}"
    );
}
