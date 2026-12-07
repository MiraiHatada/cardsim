//! 環境（弾とリビジョンの組）と、パッチの名前。

use core::fmt;

use cardsim_core::CardSet;

/// 環境：弾と、その中で適用したパッチのリビジョン。パッチのIDも兼ねる。`Display` は `10.3`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Environment {
    pub card_set: CardSet,
    /// 弾の中のパッチのリビジョン（連番）。0は弾の最初の状態。
    pub revision: u8,
}

impl Environment {
    /// 弾 `card_set` のリビジョン `revision` の環境。
    /// `Environment::new(6, 0)` は第6弾の環境の開始時点。
    /// 弾の番号が0..=99の外なら panic する。範囲を先に確かめるなら [`Environment::try_new`]。
    pub const fn new(card_set: u8, revision: u8) -> Self {
        Self {
            card_set: CardSet::new(card_set),
            revision,
        }
    }

    /// 弾 `card_set` のリビジョン `revision` の環境。弾の番号が範囲の外なら `None`。
    pub const fn try_new(card_set: u8, revision: u8) -> Option<Self> {
        match CardSet::try_new(card_set) {
            Some(card_set) => Some(Self { card_set, revision }),
            None => None,
        }
    }

    /// `PATCH(10,3)` の形のパッチの名前。エラーの文でパッチを指すのに使う。
    pub fn patch_name(self) -> PatchName {
        PatchName(self)
    }
}

impl fmt::Display for Environment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.card_set.number(), self.revision)
    }
}

/// [`Environment::patch_name`] が返すパッチの名前。`Display` は `PATCH(10,3)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchName(Environment);

impl fmt::Display for PatchName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PATCH({},{})", self.0.card_set.number(), self.0.revision)
    }
}
