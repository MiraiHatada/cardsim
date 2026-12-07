//! 禁止・制限の一覧の連番。一覧の中身（どのカードが禁止・制限か）は `cardsim-cards` の `LIMITS` が持つ。

use core::fmt;

/// 一覧の版の連番。`PATCHES` とは別の連番。
///
/// 連番0は「一覧が1つも出ていない（空の一覧）」を表す。この crate は一覧の中身を知らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LimitId {
    pub serial: u8,
}

impl LimitId {
    pub const fn new(serial: u8) -> Self {
        Self { serial }
    }
}

impl fmt::Display for LimitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.serial)
    }
}
