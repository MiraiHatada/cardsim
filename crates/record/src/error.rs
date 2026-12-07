//! 記録の再生のエラー。

use core::fmt;

use cardsim_core::{Seat, SetupError};

/// このビルドで記録を再生できなかった。
#[derive(Debug)]
pub enum ReplayError {
    /// 再生のみの（観測の）記録。
    ObservedOnly,
    /// 席の見出しのクラスが具体的でない（`?`・`!`）ので、組んだデッキが作れない。
    SeatClass(Seat),
    /// `Game::new_with_values` が記録の初手の値とデッキを受け付けなかった。
    Setup(SetupError),
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplayError::ObservedOnly => {
                write!(f, "this record is observed only, so it cannot be replayed")
            }
            ReplayError::SeatClass(seat) => {
                write!(
                    f,
                    "the {seat:?} seat has no concrete class, so its deck cannot be built"
                )
            }
            ReplayError::Setup(error) => {
                write!(
                    f,
                    "cannot start a game with the record's opening values and decks: {error:?}"
                )
            }
        }
    }
}

impl core::error::Error for ReplayError {}
