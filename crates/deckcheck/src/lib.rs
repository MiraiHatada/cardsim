//! デッキの検査と、デッキから決まる遊ぶ形式。
//!
//! 不変条件の正は `README.md`（ユーザーが手で持つ）。以下は守り方と判断に要る事情。
//!
//! - 検査は組んだデッキの値 [`DeckList`] と、デッキの `format` の行 [`Format`] を受ける。
//!   `.damo` の文法の型（`cardsim-kamo` の `DeckFile`）は知らない。取り出すのは呼び手。
//! - 検査の違反は [`DeckProblem`] で返し、人間に読ませる文は呼び手が作る。
//!   カード定義IDへの直しの失敗は [`CardDefinitionError`] で返し、英語の1行はその `Display` が作る（デッキ名は呼び手が前に付ける）。
//! - 検査は違反をすべて返す。ただし形式の一覧の連番が渡された一覧の最新より新しければ、[`DeckProblem::UnknownLimits`] だけを返す。
//! - デッキの値は合法でなくてよい（40枚でない・同じ名前が4枚以上・クラスに合わないデッキも表せる）。
//!   合法かはここが決める [rule:deck.size] [rule:deck.rotation] [rule:deck.unlimited] [rule:deck.infinity]。
//! - 検査の結果は、`.damo` にカードを書いた順によらない（[`DeckList`] はカードIDの昇順に回す）。
//! - カードIDテーブル・`PATCHES`・`LIMITS` を読む。ファイルと時刻は読まず、標準出力にも書かない。
//!
//! 外部の crate には依存しない（`#![no_std]`）。`Vec` は `alloc` から使う。

#![no_std]

extern crate alloc;

mod check;
mod definitions;
mod play_format;
mod rules;

pub use check::{
    DECK_SIZE, DeckProblem, MAX_COPIES, check_deck, check_deck_in, is_only_incomplete,
};
pub use definitions::{CardDefinitionError, card_definition_ids, unscripted_cards};
pub use play_format::{FormatWordMismatch, choose_format, play_format_of};
pub use rules::{CardRules, CardStanding, limit_caps};
