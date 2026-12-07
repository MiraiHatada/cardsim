//! 読みの誤り。

use core::fmt;

/// 読みの誤りの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// 語・文字列・生成の注釈の字句が正しくない。
    Lexical,
    /// 行の種類を知らない。
    UnknownRow,
    /// 行が持たないキー。
    UnknownKey,
    /// キーが正規の順に並んでいない。
    KeyOrder,
    /// 字句は読めるが、正規形でない。
    NotCanonical,
    /// 文法の版が違う。
    GrammarVersion,
    /// 記録の種類が許さない行かキー。
    KindMismatch,
}

impl ErrorKind {
    /// 誤りの種類の名前。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lexical => "lexical",
            Self::UnknownRow => "unknown row",
            Self::UnknownKey => "unknown key",
            Self::KeyOrder => "key order",
            Self::NotCanonical => "not canonical",
            Self::GrammarVersion => "grammar version",
            Self::KindMismatch => "record kind",
        }
    }
}

/// 読みの誤り。行と列は1から数える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadError {
    pub line: u32,
    pub column: u32,
    pub kind: ErrorKind,
    /// 種類だけでは分からない補足。消した行・キーを読んだときに付く。
    pub note: Option<&'static str>,
}

impl ReadError {
    pub(crate) const fn new(line: u32, column: u32, kind: ErrorKind) -> Self {
        Self {
            line,
            column,
            kind,
            note: None,
        }
    }

    /// 値の行の前の形を読んだ誤り。
    pub(crate) const fn old(line: u32, column: u32, kind: ErrorKind) -> Self {
        Self {
            line,
            column,
            kind,
            note: Some("this is the record form before value rows"),
        }
    }

    /// 旧い形の `format` の行を読んだ誤り。新しい形を名指す。
    pub(crate) const fn renamed_format(line: u32, column: u32) -> Self {
        Self {
            line,
            column,
            kind: ErrorKind::NotCanonical,
            note: Some("the format row is `format <word> environment:<card set>.<revision>`"),
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line,
            self.column,
            self.kind.as_str()
        )?;
        if let Some(note) = self.note {
            write!(f, " ({note})")?;
        }
        Ok(())
    }
}

impl core::error::Error for ReadError {}
