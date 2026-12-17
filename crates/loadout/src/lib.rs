//! 対局の前に持ち込む値。環境・形式・禁止と制限の一覧の連番・組んだデッキ。
//!
//! 不変条件の正は `README.md`（ユーザーが手で持つ）。以下は守り方と判断に要る事情。
//!
//! - 自分の値だけで答えられることだけを持つ。
//!   弾 `CardSet` はゲームの論理の土台（`cardsim-core`）が持ち、ここはそれを読む。
//!   使える弾の番号の算術 [rule:deck.rotation] は `CardSet` が持つ。
//!   カードIDテーブル・`PATCHES`・`LIMITS` を読む判定は持たない。
//! - [`LimitId`] の連番0は「一覧が1つも出ていない（空の一覧）」だけを表す。
//!   一覧がまだ決まっていないアンリミテッドは、連番を持たない [`FormatWord`] で渡す。
//! - ビルドに無い連番はこの crate では断らない。値は表せて、断るのはカードIDテーブルと `LIMITS` を読む `Cards::for_format`（`cardsim-app`）。
//! - [`FormatKind::Rotation`] と [`FormatKind::Infinity`] は連番を持たない。連番を持つのは [`FormatKind::Unlimited`] だけで、型で表す。
//! - [`DeckList`] は組んだデッキで、クラスとカードIDごとの枚数を持つ。
//!   合法か（40枚か・同名の枚数・クラス・形式で使えるか）は判定しない。
//!   判定はカードIDテーブルと禁止と制限の一覧を読む側（`cardsim-deckcheck`）が持つ。
//!
//! 外部の crate には依存しない（`#![no_std]`）。`cardsim-core` の値だけを読む。`Vec` は `alloc` から使う。

#![no_std]

extern crate alloc;

mod archetypes;
mod core_slots;
mod deck;
mod environment;
mod format;
mod limits;

pub use archetypes::{BuiltinArchetype, BuiltinArchetypes, archetypes};
pub use core_slots::{
    CoreSlot, CoreSlotCandidate, CoreSlotCard, CoreSlotSection, CoreSlots, core_slots,
};
pub use deck::DeckList;
pub use environment::{Environment, PatchName};
pub use format::{Format, FormatKind, FormatWord};
pub use limits::LimitId;
