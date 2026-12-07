//! 行の中の値と、注釈の入れ物。

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::state::{MAX_BOARD, OPENING_HAND};
use cardsim_core::{CardId, Seat};

use crate::error::{ErrorKind, ReadError};

/// 語を、値として読むための見方。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Token<'a> {
    /// 語の値。`キー:値` なら `値`。
    pub text: &'a str,
    /// 値が `"…"` の文字列か。
    pub quoted: bool,
    pub line: u32,
    pub column: u32,
}

impl Token<'_> {
    pub(crate) fn error(self, kind: ErrorKind) -> ReadError {
        ReadError::new(self.line, self.column, kind)
    }
}

/// 生成の注釈。`word` は注釈が付く語の番号（0から）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    pub word: usize,
    pub text: String,
}

/// 1行の注釈。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Annotations {
    /// この行の前の、注釈だけの行。上から順。
    pub before: Vec<String>,
    /// 語に付く生成の注釈。語の番号の順。
    pub generated: Vec<Generated>,
    /// 行の終わりの自由な注釈。`;` の後ろの字をそのまま持つ。
    pub trailing: Option<String>,
}

impl Annotations {
    /// 注釈の無い行。
    pub const fn empty() -> Self {
        Self {
            before: Vec::new(),
            generated: Vec::new(),
            trailing: None,
        }
    }
}

/// 値と、その行の注釈。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotated<T> {
    pub value: T,
    pub annotations: Annotations,
}

impl<T> Annotated<T> {
    /// 注釈の無い値。
    pub const fn new(value: T) -> Self {
        Self {
            value,
            annotations: Annotations::empty(),
        }
    }
}

/// カードの値。`?` は見えない、`!` は見えたはずだが読めなかった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardValue {
    Id(CardId),
    Unknown,
    Unreadable,
}

/// 手札・場・山札の位置。`?` は見えない、`!` は見えたはずだが読めなかった。
///
/// `Index` は0からの添え字で持つ。
/// 記録には1から書くので、変換は `position` と `record::position_word` の1か所ずつで行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Index(usize),
    Unknown,
    Unreadable,
}

/// 名前の語か。
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// 名前の語として読む。
pub(crate) fn name(token: Token<'_>) -> Result<&str, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    if !is_name(token.text) {
        return Err(token.error(ErrorKind::Lexical));
    }
    Ok(token.text)
}

/// 行の名前を確かめる。
pub(crate) fn require(token: &Token<'_>, expected: &str) -> Result<(), ReadError> {
    let found = name(*token)?;
    if found != expected {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    Ok(())
}

/// 席の語。
pub(crate) fn seat_name(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "first",
        Seat::Second => "second",
    }
}

/// 席として読む。
pub(crate) fn seat(token: Token<'_>) -> Result<Seat, ReadError> {
    match name(token)? {
        "first" => Ok(Seat::First),
        "second" => Ok(Seat::Second),
        _ => Err(token.error(ErrorKind::NotCanonical)),
    }
}

/// 10進の数として読む。頭の0は許さない。
pub(crate) fn number(token: Token<'_>) -> Result<u64, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    number_text(token.text, token.line, token.column)
}

/// 10進の数として読む。頭の0は許さない。
pub(crate) fn number_text(text: &str, line: u32, column: u32) -> Result<u64, ReadError> {
    let error = || ReadError::new(line, column, ErrorKind::Lexical);
    if text.is_empty() {
        return Err(error());
    }
    if text.len() > 1 && text.starts_with('0') {
        return Err(error());
    }
    if !text.chars().all(|c| c.is_ascii_digit()) {
        return Err(error());
    }
    text.parse().map_err(|_| error())
}

/// `u32` として読む。
pub(crate) fn u32_number(token: Token<'_>) -> Result<u32, ReadError> {
    let value = number(token)?;
    u32::try_from(value).map_err(|_| token.error(ErrorKind::NotCanonical))
}

/// `u8` として読む。
pub(crate) fn u8_number(token: Token<'_>) -> Result<u8, ReadError> {
    let value = number(token)?;
    u8::try_from(value).map_err(|_| token.error(ErrorKind::NotCanonical))
}

/// 文字列として読む。
pub(crate) fn string(token: Token<'_>) -> Result<String, ReadError> {
    if !token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    Ok(token.text.to_string())
}

/// カードの値として読む。
pub(crate) fn card_value(token: Token<'_>) -> Result<CardValue, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    match token.text {
        "?" => Ok(CardValue::Unknown),
        "!" => Ok(CardValue::Unreadable),
        text => {
            let value = number_text(text, token.line, token.column)?;
            let value = u32::try_from(value).map_err(|_| token.error(ErrorKind::Lexical))?;
            Ok(CardValue::Id(CardId::new(value)))
        }
    }
}

/// 位置として読む。記録には1から書く。0は `not canonical`。
pub(crate) fn position(token: Token<'_>) -> Result<Position, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    match token.text {
        "?" => Ok(Position::Unknown),
        "!" => Ok(Position::Unreadable),
        text => {
            let value = number_text(text, token.line, token.column)?;
            let value = usize::try_from(value).map_err(|_| token.error(ErrorKind::Lexical))?;
            let value = value
                .checked_sub(1)
                .ok_or_else(|| token.error(ErrorKind::NotCanonical))?;
            Ok(Position::Index(value))
        }
    }
}

/// 読み手が確かめる位置の上限。
/// ゲームの決まりで固定の上限だけを確かめる。
/// そのときの手札の枚数のように盤面で変わる上限は、再生が合法手や値と照らして止める [arch:record.replay]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Limit {
    /// 最初の手札の枚数まで。
    OpeningHand,
    /// 場の枠の数まで。
    BoardSlots,
    /// 読み手では確かめない。
    Unchecked,
}

impl Limit {
    /// 0からの添え字の上限（この値は含まない）。確かめないなら `None`。
    fn max(self) -> Option<usize> {
        match self {
            Self::OpeningHand => Some(OPENING_HAND),
            Self::BoardSlots => Some(MAX_BOARD),
            Self::Unchecked => None,
        }
    }
}

/// 位置として読む。1から `limit` の上限までを受け、外れたら `not canonical`。
pub(crate) fn position_upto(token: Token<'_>, limit: Limit) -> Result<Position, ReadError> {
    let value = position(token)?;
    if let Position::Index(index) = value
        && limit.max().is_some_and(|max| index >= max)
    {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    Ok(value)
}

/// 1から数える番号を `u8` で読む。0は `not canonical`。
///
/// 型が持てる最大の添え字（255）の1からの形（256）を読めるように、1を引いてから `u8` に狭める。
pub(crate) fn ordinal_u8(token: Token<'_>) -> Result<u8, ReadError> {
    let value = u32_number(token)?;
    let value = value
        .checked_sub(1)
        .ok_or_else(|| token.error(ErrorKind::NotCanonical))?;
    u8::try_from(value).map_err(|_| token.error(ErrorKind::NotCanonical))
}

/// 1から数える番号を `u32` で読む。0は `not canonical`。
///
/// 型が持てる最大の添え字（`u32::MAX`）の1からの形を読めるように、1を引いてから `u32` に狭める。
pub(crate) fn ordinal_u32(token: Token<'_>) -> Result<u32, ReadError> {
    let value = number(token)?;
    let value = value
        .checked_sub(1)
        .ok_or_else(|| token.error(ErrorKind::NotCanonical))?;
    u32::try_from(value).map_err(|_| token.error(ErrorKind::NotCanonical))
}

/// 位置の並びとして読む。空は `-`。具体的な位置は1から `max` までで、昇順でなければならない。
pub(crate) fn positions(token: Token<'_>, limit: Limit) -> Result<Vec<Position>, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    if token.text == "-" {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut last = None;
    for part in token.text.split(',') {
        let value = position_upto(
            Token {
                text: part,
                quoted: false,
                line: token.line,
                column: token.column,
            },
            limit,
        )?;
        if let Position::Index(index) = value {
            if last.is_some_and(|last| index <= last) {
                return Err(token.error(ErrorKind::NotCanonical));
            }
            last = Some(index);
        }
        out.push(value);
    }
    Ok(out)
}

/// 文字列を `"…"` にする。
pub(crate) fn write_string(out: &mut String, value: &str) {
    assert!(
        !value.contains('\n') && !value.contains('\r'),
        "a string value contains a line break"
    );
    out.push('"');
    for c in value.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
}

/// 生成の注釈の中身にする。`]` と `\` を逃がす。
pub(crate) fn write_generated(out: &mut String, value: &str) {
    assert!(
        !value.contains('\n') && !value.contains('\r'),
        "a generated annotation contains a line break"
    );
    for c in value.chars() {
        if c == ']' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
}
