//! テストが共有する自作のカードとデッキ。

use cardsim_core::{CardDb, Game};
use cardsim_data::CardCatalog;

/// 自作のカードの定義と目録。
pub(crate) fn cards() -> (CardDb, CardCatalog) {
    let db = cardsim_testcards::db();
    let catalog = cardsim_testcards::catalog_of(&db);
    (db, catalog)
}

/// ロイヤルとドラゴンの40枚のデッキで始めた対局。
pub(crate) fn game(db: &CardDb, seed: u64) -> Game {
    let decks = cardsim_testcards::decks();
    Game::new(db, [decks[0].ids(), decks[1].ids()], seed).expect("the test decks are valid")
}
