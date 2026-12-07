//! 1行の字句、封筒、書き手の道具。
//!
//! 1行は `<連番> <時刻> <種別> (<名前>=<値の並び>)*` で、値の並びは `,` で区切る。
//! 値は引用符で囲んだ文字列か、引用符を付けない語（数・列挙の語・`-`）のどちらか。

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::text::{read_quoted, write_quoted};

/// 1件の封筒。連番と時刻を持つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Envelope {
    /// 書く側がそのプロセスで0から数える連番。
    pub seq: u64,
    /// 書く側が単調な時計で測った経過ミリ秒。
    pub time_ms: u64,
}

/// 1行を読めなかった理由。行を捨てるかどうかは呼び手が決める。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineError {
    message: String,
    offset: usize,
}

impl LineError {
    pub(crate) fn new(message: impl Into<String>, offset: usize) -> Self {
        Self {
            message: message.into(),
            offset,
        }
    }

    /// 誤りの説明。
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 行の先頭からのバイト位置。
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.message, self.offset)
    }
}

impl core::error::Error for LineError {}

/// 解析した1行。知らない種別でも封筒と欄は返す。
pub(crate) struct Parsed<'a> {
    pub(crate) envelope: Envelope,
    pub(crate) kind: &'a str,
    pub(crate) fields: Vec<Field<'a>>,
    pub(crate) length: usize,
}

impl<'a> Parsed<'a> {
    /// 名前が `name` の欄のうち最後のもの。
    pub(crate) fn field(&self, name: &str) -> Option<&Field<'a>> {
        self.fields.iter().rev().find(|field| field.name == name)
    }

    /// 欄が無い誤り。位置は行の終わり。
    pub(crate) fn missing(&self, name: &str) -> LineError {
        LineError::new(format!("the field '{name}' is missing"), self.length)
    }

    /// 行全体についての誤り。位置は行の終わり。
    pub(crate) fn bad(&self, message: impl Into<String>) -> LineError {
        LineError::new(message, self.length)
    }
}

/// 名前つきの欄。値は1つ以上。
pub(crate) struct Field<'a> {
    name: &'a str,
    values: Vec<Scalar<'a>>,
    at: usize,
}

impl<'a> Field<'a> {
    pub(crate) fn name(&self) -> &'a str {
        self.name
    }

    pub(crate) fn at(&self) -> usize {
        self.at
    }

    pub(crate) fn values(&self) -> &[Scalar<'a>] {
        &self.values
    }

    /// 引用符を付けない語1つ。
    pub(crate) fn word(&self) -> Result<&'a str, LineError> {
        match self.values.as_slice() {
            [Scalar::Word(word)] => Ok(word),
            [Scalar::Text(_)] => Err(self.wrong("an unquoted word")),
            _ => Err(self.wrong("one value")),
        }
    }

    /// 引用符で囲んだ文字列1つ。
    pub(crate) fn text(&self) -> Result<&str, LineError> {
        match self.values.as_slice() {
            [Scalar::Text(text)] => Ok(text),
            [Scalar::Word(_)] => Err(self.wrong("a quoted string")),
            _ => Err(self.wrong("one value")),
        }
    }

    /// 数1つ。
    pub(crate) fn number<T: TryFrom<u64>>(&self) -> Result<T, LineError> {
        let word = self.word()?;
        let value = word.parse::<u64>().map_err(|_| self.wrong_number(word))?;
        T::try_from(value).map_err(|_| self.wrong_number(word))
    }

    /// 浮動小数点数1つ。
    pub(crate) fn float(&self) -> Result<f32, LineError> {
        let word = self.word()?;
        word.parse::<f32>().map_err(|_| self.wrong_number(word))
    }

    /// `true` か `false`。
    pub(crate) fn flag(&self) -> Result<bool, LineError> {
        match self.word()? {
            "true" => Ok(true),
            "false" => Ok(false),
            word => Err(LineError::new(
                format!(
                    "the field '{}' wants true or false, found '{word}'",
                    self.name
                ),
                self.at,
            )),
        }
    }

    /// 引用符を付けない語の並び。
    pub(crate) fn words(&self) -> Result<Vec<&'a str>, LineError> {
        self.values
            .iter()
            .map(|value| match value {
                Scalar::Word(word) => Ok(*word),
                Scalar::Text(_) => Err(self.wrong("unquoted words")),
            })
            .collect()
    }

    fn wrong(&self, what: &str) -> LineError {
        LineError::new(format!("the field '{}' wants {what}", self.name), self.at)
    }

    fn wrong_number(&self, word: &str) -> LineError {
        LineError::new(
            format!("the field '{}' wants a number, found '{word}'", self.name),
            self.at,
        )
    }
}

/// 欄の値の1つ。文字列はエスケープを解いたもの。
pub(crate) enum Scalar<'a> {
    Text(String),
    Word(&'a str),
}

/// 1行を解析し、封筒と名前つきの欄の並びにする。
///
/// 行は末尾のLFで確定する。LFが無ければ、途中で切れた行として誤りにする。
pub(crate) fn parse(line: &str) -> Result<Parsed<'_>, LineError> {
    if line.is_empty() {
        return Err(LineError::new("the line is empty", 0));
    }
    let Some(text) = line.strip_suffix('\n') else {
        return Err(LineError::new(
            "the line has no LF at the end; the line was cut",
            line.len(),
        ));
    };
    if text.is_empty() {
        return Err(LineError::new("the line is empty", 0));
    }
    if let Some(offset) = text.bytes().position(|byte| byte < 0x20) {
        return Err(LineError::new(
            "a control character in the line; only the LF at the line end is allowed",
            offset,
        ));
    }
    let mut cursor = Cursor {
        text,
        bytes: text.as_bytes(),
        pos: 0,
    };
    let seq = cursor.digits("the sequence number")?;
    cursor.space()?;
    let time_ms = cursor.digits("the time")?;
    if cursor.done() {
        return Err(cursor.error("want the kind", cursor.pos));
    }
    cursor.space()?;
    let kind = cursor.kind()?;
    let mut fields = Vec::new();
    while !cursor.done() {
        cursor.space()?;
        let at = cursor.pos;
        let name = cursor.name()?;
        cursor.expect(b'=', "an '=' after the field name")?;
        let values = cursor.values()?;
        fields.push(Field { name, values, at });
    }
    let length = cursor.pos;
    Ok(Parsed {
        envelope: Envelope { seq, time_ms },
        kind,
        fields,
        length,
    })
}

struct Cursor<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn done(&self) -> bool {
        self.pos == self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn error(&self, message: impl Into<String>, at: usize) -> LineError {
        LineError::new(message, at)
    }

    fn space(&mut self) -> Result<(), LineError> {
        if self.peek() == Some(b' ') {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error("want one space", self.pos))
        }
    }

    fn expect(&mut self, byte: u8, what: &str) -> Result<(), LineError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(format!("want {what}"), self.pos))
        }
    }

    fn digits(&mut self, what: &str) -> Result<u64, LineError> {
        let start = self.pos;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.error(format!("want {what}"), start));
        }
        let digits = &self.text[start..self.pos];
        digits
            .parse::<u64>()
            .map_err(|_| self.error(format!("{what} is too large: '{digits}'"), start))
    }

    fn kind(&mut self) -> Result<&'a str, LineError> {
        let start = self.pos;
        if !self.peek().is_some_and(|byte| byte.is_ascii_lowercase()) {
            return Err(self.error("want the kind", start));
        }
        self.pos += 1;
        while self
            .peek()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            self.pos += 1;
        }
        Ok(&self.text[start..self.pos])
    }

    fn name(&mut self) -> Result<&'a str, LineError> {
        let start = self.pos;
        if !self.peek().is_some_and(|byte| byte.is_ascii_lowercase()) {
            return Err(self.error("want a field name", start));
        }
        self.pos += 1;
        while self.peek().is_some_and(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'.'
        }) {
            self.pos += 1;
        }
        Ok(&self.text[start..self.pos])
    }

    fn values(&mut self) -> Result<Vec<Scalar<'a>>, LineError> {
        let mut values = Vec::new();
        loop {
            let start = self.pos;
            if self.peek() == Some(b'"') {
                let (text, end) = read_quoted(self.bytes, self.pos)
                    .map_err(|(at, message)| self.error(message, at))?;
                self.pos = end;
                values.push(Scalar::Text(text));
            } else {
                while self.peek().is_some_and(is_value_byte) {
                    self.pos += 1;
                }
                if self.pos == start {
                    return Err(self.error("want a value", start));
                }
                values.push(Scalar::Word(&self.text[start..self.pos]));
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b' ') | None => break,
                Some(_) => {
                    return Err(self.error(
                        "want a comma, a space, or the line end after a value",
                        self.pos,
                    ));
                }
            }
        }
        Ok(values)
    }
}

/// 引用符を付けない語に使う字。数・列挙の語・`-`・能力バッジの区切りの `|` が入る。
fn is_value_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-' | b'+' | b':' | b'|')
}

/// 書き手。1行を組み立てる。
pub(crate) struct Writer {
    text: String,
}

impl Writer {
    pub(crate) fn new(envelope: Envelope, kind: &str) -> Self {
        let mut text = String::new();
        use core::fmt::Write;
        let _ = write!(text, "{} {} {kind}", envelope.seq, envelope.time_ms);
        Self { text }
    }

    pub(crate) fn word(&mut self, name: &str, value: &str) {
        self.begin(name);
        self.text.push_str(value);
    }

    pub(crate) fn number(&mut self, name: &str, value: impl fmt::Display) {
        self.begin(name);
        use core::fmt::Write;
        let _ = write!(self.text, "{value}");
    }

    pub(crate) fn float(&mut self, name: &str, value: f32) {
        self.number(name, value);
    }

    pub(crate) fn flag(&mut self, name: &str, value: bool) {
        self.word(name, if value { "true" } else { "false" });
    }

    pub(crate) fn text(&mut self, name: &str, value: &str) {
        self.begin(name);
        write_quoted(&mut self.text, value);
    }

    /// 引用符を付けない語の並び。空では呼ばない。
    pub(crate) fn list(&mut self, name: &str, values: &[&str]) {
        self.begin(name);
        for (position, value) in values.iter().enumerate() {
            if position > 0 {
                self.text.push(',');
            }
            self.text.push_str(value);
        }
    }

    pub(crate) fn item(&mut self, name: &str, item: &Item) {
        self.begin(name);
        self.text.push_str(&item.text);
    }

    fn begin(&mut self, name: &str) {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push('=');
    }

    pub(crate) fn finish(mut self) -> String {
        self.text.push('\n');
        self.text
    }
}

/// 項目の値の並び。`,` で区切った値を持つ。
pub(crate) struct Item {
    text: String,
    started: bool,
}

impl Item {
    pub(crate) fn new() -> Self {
        Self {
            text: String::new(),
            started: false,
        }
    }

    pub(crate) fn word(&mut self, value: &str) {
        self.separate();
        self.text.push_str(value);
    }

    pub(crate) fn number(&mut self, value: impl fmt::Display) {
        self.separate();
        use core::fmt::Write;
        let _ = write!(self.text, "{value}");
    }

    pub(crate) fn float(&mut self, value: f32) {
        self.number(value);
    }

    pub(crate) fn flag(&mut self, value: bool) {
        self.word(if value { "true" } else { "false" });
    }

    pub(crate) fn text(&mut self, value: &str) {
        self.separate();
        write_quoted(&mut self.text, value);
    }

    /// 値が無いことを表す `-`。
    pub(crate) fn none(&mut self) {
        self.word("-");
    }

    pub(crate) fn optional_word(&mut self, value: Option<&str>) {
        match value {
            Some(value) => self.word(value),
            None => self.none(),
        }
    }

    pub(crate) fn optional_text(&mut self, value: Option<&str>) {
        match value {
            Some(value) => self.text(value),
            None => self.none(),
        }
    }

    pub(crate) fn optional_number<T: fmt::Display>(&mut self, value: Option<T>) {
        match value {
            Some(value) => self.number(value),
            None => self.none(),
        }
    }

    pub(crate) fn optional_float(&mut self, value: Option<f32>) {
        self.optional_number(value);
    }

    fn separate(&mut self) {
        if self.started {
            self.text.push(',');
        }
        self.started = true;
    }
}
