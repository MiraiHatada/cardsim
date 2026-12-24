//! `.kamo`（記録）と `.damo`（デッキ）の行の形式。
//!
//! 不変条件はこの crate の `README.md` が持つ。
//! 字句と正規形は [kamo:lexical] [kamo:canonical] が正。
//! 記録の種類と行は [kamo:kind] [kamo:rows]。

#![no_std]

extern crate alloc;

mod action;
mod annotations;
mod board;
mod deck;
mod error;
mod format;
mod guess;
mod hash;
mod lex;
mod record;
mod reserve;
mod syntax;

pub use action::{ActionCard, action_to_row, row_to_action};
pub use annotations::{
    AnnotationNotice, AnnotationPlace, EVOLVE_UNLOCK_LABEL, SUPER_EVOLVE_UNLOCK_LABEL,
    check_annotations, refresh_annotations,
};
pub use board::{board_hash, board_text};
pub use deck::{
    CardEntry, DeckBody, DeckFile, DeckSection, DeckSource, class_name, parse_deck,
    rewrite_deck_without_annotations, write_deck,
};
pub use error::{ErrorKind, ReadError};
pub use format::rewrite_old_format_line;
pub use guess::{Guess, GuessDeck, parse_guess, write_guess};
pub use hash::Hash;
pub use record::{
    AttackRow, AttackTarget, BodyLine, CardEvent, ChoosePick, ChooseRow, DealtCards, DealtRow,
    EndRow, EventKind, EventRow, FuseRow, HandVisibility, MulliganCards, MulliganRow, OpeningRow,
    Origin, PlayRow, Record, RecordKind, ResultRow, ResultValue, Row, SeatClass, SeatEntry,
    TurnRow, UnitRow, UnseenValue, ValueRow, Via, Viewpoint, Visibility, parse_record, record_hash,
    row_text, write_record,
};
pub use syntax::{Annotated, Annotations, CardValue, Generated, Position};

/// 文法の版。最初の行の数。
pub const GRAMMAR_VERSION: u32 = 1;
