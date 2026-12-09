//! 利用者のDB（SQLite）。
//!
//! デッキはファイルの文章のまま持たず、2つの表に分けて持つ。
//! デッキ1件が `decks` の1行で、そのカードはカードごとに枚数を添えて `deck_cards` の1行になる。
//! `.damo` は取り込みと書き出しの形式だけ。
//! 記録は `.kamo` の正規形の原文を `records` の1行に持ち、`.kamo` は取り込みと書き出しの形式だけ。
//! 検索の欄は原文から作る。
//!
//! 表の版は `PRAGMA user_version` で持ち、古いファイルは残りの段を同じトランザクションの中で当てて今の版にする。
//! 書き込みはトランザクションで行い、確定するまで表は変わらない。
//! デッキと記録は消さずにごみ箱の印（`deleted_at`）を付け、戻すと印を消す。
//!
//! DBを開くのはこの crate だけ。
//! `cardsim-app` がカードIDテーブルを知る検査を通したデッキを渡す。
//! この crate はカードIDテーブルを知らず、渡された名前・クラス・形式・カードの行と、正規形に直した記録を書くだけ。

mod deck;
mod open;
mod record;

pub use deck::{DeckId, NewDeck, StoredDeck};
pub use open::{STORE_VERSION, StoreWrite, UserStore};
pub use record::{GuessId, RecordEntry, RecordId, RecordSeat, StoredGuess, StoredRecord};
