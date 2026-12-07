//! 利用者のDB（SQLite）。
//!
//! デッキはファイルの文章のまま持たず、2つの表に分けて持つ。
//! デッキ1件が `decks` の1行で、そのカードはカードごとに枚数を添えて `deck_cards` の1行になる。
//! `.damo` は取り込みと書き出しの形式だけ。
//! 記録は `.kamo` の正規形の原文を `records` の1行に持ち、`.kamo` は取り込みと書き出しの形式だけ。
//! 検索の欄は原文から作る [arch:user-store.record]。
//!
//! DBのファイルと版は [arch:user-store.db] [arch:user-store.version]。
//! デッキの表と列は [arch:user-store.deck]、取り込むときに確定する形式は [arch:user-store.format]。
//! 書き込みの単位は [arch:user-store.write]、読み出しは [arch:user-store.export]、
//! ごみ箱は [arch:user-store.trash]、記録と仮定のシートは [arch:user-store.record] が正。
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
