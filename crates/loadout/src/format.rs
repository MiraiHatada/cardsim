//! 形式の語と、環境・禁止と制限の一覧の連番を組にした形式。

use crate::{Environment, LimitId};

/// 形式の語。環境・禁止と制限の一覧の連番を持たない。
///
/// 一覧がまだ決まっていないアンリミテッドはこの型で渡し、一覧の連番を入れるのは、それを読む側（`cardsim-cards` の `newest_format` など）にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FormatWord {
    /// 第N弾環境（ローテーション）。
    Rotation,
    /// ベーシックと第1弾から第N弾までのすべての弾。禁止・制限の一覧を参照する。
    Unlimited,
    /// ベーシックと第1弾から第N弾までのすべての弾。一覧を参照しない。
    Infinity,
}

impl FormatWord {
    /// 行に書く語。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rotation => "rotation",
            Self::Unlimited => "unlimited",
            Self::Infinity => "infinity",
        }
    }
}

/// 形式の語と、禁止・制限の一覧の連番。
///
/// 連番を持つのはアンリミテッドだけ。ローテーションとインフィニティは連番を持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FormatKind {
    /// 第N弾環境（ローテーション）。
    Rotation,
    /// ベーシックと第1弾から第N弾までのすべての弾。禁止・制限の一覧の連番を持つ。
    Unlimited { limits: LimitId },
    /// ベーシックと第1弾から第N弾までのすべての弾。一覧を参照しない。
    Infinity,
}

impl FormatKind {
    /// 形式の語 `word` と禁止・制限の一覧の連番 `limits` から組む。`limits` を使うのはアンリミテッドだけ。
    pub const fn new(word: FormatWord, limits: LimitId) -> Self {
        match word {
            FormatWord::Rotation => Self::Rotation,
            FormatWord::Unlimited => Self::Unlimited { limits },
            FormatWord::Infinity => Self::Infinity,
        }
    }

    /// 形式の語（一覧の連番を落とす）。
    pub const fn word(self) -> FormatWord {
        match self {
            Self::Rotation => FormatWord::Rotation,
            Self::Unlimited { .. } => FormatWord::Unlimited,
            Self::Infinity => FormatWord::Infinity,
        }
    }

    /// 行に書く語。
    pub fn as_str(self) -> &'static str {
        self.word().as_str()
    }

    /// 禁止・制限の一覧の連番。一覧を持たない形式は `None`。
    pub fn limits(self) -> Option<LimitId> {
        match self {
            Self::Unlimited { limits } => Some(limits),
            Self::Rotation | Self::Infinity => None,
        }
    }
}

/// 形式。
/// 記録の見出しでは、対局した形式の語・環境・アンリミテッドの一覧の連番を持つ。
/// デッキの `format` の行では、形式の語は目当ての形式、環境と一覧の連番は組んだときの環境を表す [arch:user-store.format]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Format {
    pub kind: FormatKind,
    /// 環境（弾とリビジョン）。
    pub environment: Environment,
}

impl Format {
    pub const fn new(kind: FormatKind, environment: Environment) -> Self {
        Self { kind, environment }
    }

    /// ローテーション。
    pub const fn rotation(environment: Environment) -> Self {
        Self::new(FormatKind::Rotation, environment)
    }

    /// 禁止・制限の一覧の連番。一覧を持たない形式は `None`。
    pub fn limits(self) -> Option<LimitId> {
        self.kind.limits()
    }
}
