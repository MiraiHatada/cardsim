//! 利用者のDB（SQLite）。
//!
//! デッキはファイルの文章のまま持たず、表に分けて持つ。
//! デッキ1件が `decks` の1行で、その名前・クラス・メモ・タグを持つ。
//! 中身は変えられない版として `deck_versions` に持ち、カードはカードごとに枚数を添えて `deck_version_cards` の1行になる。
//! `.damo` は取り込みと書き出しの形式だけ。
//! 記録は `.kamo` の正規形の原文を `records` の1行に持ち、`.kamo` は取り込みと書き出しの形式だけ。
//! 検索の欄は原文から作る。
//! 原文に無い事柄は、DBの欄として持つ。
//! プレイヤーは `players` の行に持ち、「自分」の1行から始まる。
//!
//! 表の版は `PRAGMA user_version` で持ち、古いファイルは残りの段を同じトランザクションの中で当てて今の版にする。
//! 書き込みはトランザクションで行い、確定するまで表は変わらない。
//! デッキと記録を消すときは、まずごみ箱の印（`deleted_at`）を付け、戻すと印を消す。
//! ごみ箱の記録だけは完全に消せ、そのときは記録を指す行も同じトランザクションで消す。
//!
//! DBを開くのはこの crate だけ。
//! `cardsim-app` がカードIDテーブルを知る検査を通したデッキを渡す。
//! この crate はカードIDテーブルを知らず、渡された名前・クラス・形式・カードの行と、正規形に直した記録を書くだけ。

mod archetype;
mod deck;
mod open;
mod player;
mod record;
mod time;

pub use archetype::{
    ArchetypeId, ArchetypeSource, DeckArchetype, SeatArchetype, StoredArchetype,
    StoredArchetypeVariant, VariantId,
};
pub use deck::{
    DeckId, DeckSave, DeckVersion, DeckVersionId, DeckVersionLink, DeckVersionNumber, NewDeck,
    StoredDeck,
};
pub use open::{STORE_VERSION, StoreRead, StoreWrite, UserStore};
pub use player::{Player, PlayerId};
pub use record::{
    GuessId, MatchKind, RecordEntry, RecordId, RecordSeat, StoredGuess, StoredRecord,
};
pub use time::LocalTime;
