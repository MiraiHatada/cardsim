//! 行の字句。語・文字列・生成の注釈・自由な注釈に分ける。

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::{ErrorKind, ReadError};
use crate::syntax::{Annotations, Generated, Token, is_name};

/// 字句に分けた行。
pub(crate) enum LexedLine {
    Blank,
    Comment { number: u32, text: String },
    Words(RawLine),
}

/// 語に分けた行。
pub(crate) struct RawLine {
    pub number: u32,
    pub words: Vec<RawWord>,
    pub before: Vec<String>,
    pub trailing: Option<String>,
    pub end_column: u32,
    /// 行の頭に空白をちょうど2つ置いた、字下げした行。
    pub indent: bool,
}

impl RawLine {
    /// 最初の語。
    pub(crate) fn first(&self) -> &str {
        &self.words[0].text
    }

    /// 最初の語の列。
    pub(crate) fn first_column(&self) -> u32 {
        self.words[0].column
    }

    /// 行の注釈。
    pub(crate) fn annotations(&self) -> Annotations {
        Annotations {
            before: self.before.clone(),
            generated: self
                .words
                .iter()
                .enumerate()
                .filter_map(|(word, raw)| {
                    raw.generated.as_ref().map(|text| Generated {
                        word,
                        text: text.clone(),
                    })
                })
                .collect(),
            trailing: self.trailing.clone(),
        }
    }
}

/// 語。
pub(crate) struct RawWord {
    /// 引用符を外しエスケープを戻した語。
    pub text: String,
    /// 引用符の外の最初の `:` の位置。`キー:値` の語だけ。
    pub key_end: Option<usize>,
    /// 値が引用された文字列か。
    pub quoted: bool,
    pub column: u32,
    /// この語に付く生成の注釈の中身。
    pub generated: Option<String>,
}

impl RawWord {
    /// キー。
    pub(crate) fn key(&self) -> Option<&str> {
        self.key_end.map(|end| &self.text[..end])
    }

    /// 値。
    pub(crate) fn value(&self) -> Option<&str> {
        self.key_end.map(|end| &self.text[end + 1..])
    }

    /// 値を読むための見方。
    pub(crate) fn token(&self, line: u32) -> Token<'_> {
        Token {
            text: self.value().unwrap_or(&self.text),
            quoted: self.quoted,
            line,
            column: self.column,
        }
    }
}

/// 語を順に読む。
pub(crate) struct Args<'a> {
    line: &'a RawLine,
    index: usize,
    seen: Vec<&'a str>,
}

impl<'a> Args<'a> {
    pub(crate) fn new(line: &'a RawLine) -> Self {
        Self::at(line, 0)
    }

    pub(crate) fn at(line: &'a RawLine, index: usize) -> Self {
        Self {
            line,
            index,
            seen: Vec::new(),
        }
    }

    fn missing(&self) -> ReadError {
        ReadError::new(
            self.line.number,
            self.line.end_column,
            ErrorKind::NotCanonical,
        )
    }

    fn next_word(&mut self) -> Result<&'a RawWord, ReadError> {
        let word = self
            .line
            .words
            .get(self.index)
            .ok_or_else(|| self.missing())?;
        self.index += 1;
        Ok(word)
    }

    /// 位置の引数を読む。
    pub(crate) fn positional(&mut self) -> Result<Token<'a>, ReadError> {
        let word = self.next_word()?;
        if word.key_end.is_some() {
            return Err(ReadError::new(
                self.line.number,
                word.column,
                ErrorKind::NotCanonical,
            ));
        }
        Ok(word.token(self.line.number))
    }

    /// 次の語。
    pub(crate) fn peek_word(&self) -> Option<&'a RawWord> {
        self.line.words.get(self.index)
    }

    /// 行の番号。
    pub(crate) fn line_number(&self) -> u32 {
        self.line.number
    }

    /// 決まった順のキーを読む。
    pub(crate) fn key(&mut self, expected: &str, valid: &[&str]) -> Result<Token<'a>, ReadError> {
        let (key, token) = self.any_key(&[expected], valid)?;
        if key != expected {
            return Err(ReadError::new(
                self.line.number,
                token.column,
                ErrorKind::KeyOrder,
            ));
        }
        Ok(token)
    }

    /// 決まった順のキーを、無くてもよいものとして読む。次がそのキーでなければ読まない。
    pub(crate) fn optional_key(
        &mut self,
        expected: &str,
        valid: &[&str],
    ) -> Result<Option<Token<'a>>, ReadError> {
        if self
            .peek_word()
            .is_none_or(|word| word.key() != Some(expected))
        {
            return Ok(None);
        }
        self.key(expected, valid).map(Some)
    }

    /// 決まった順のキーを、選べる名の中から読む。
    pub(crate) fn any_key(
        &mut self,
        expected: &[&str],
        valid: &[&str],
    ) -> Result<(&'a str, Token<'a>), ReadError> {
        let word = self.next_word()?;
        let Some(key) = word.key() else {
            return Err(ReadError::new(
                self.line.number,
                word.column,
                ErrorKind::NotCanonical,
            ));
        };
        if !is_name(key) {
            return Err(ReadError::new(
                self.line.number,
                word.column,
                ErrorKind::Lexical,
            ));
        }
        if !valid.contains(&key) {
            return Err(ReadError::new(
                self.line.number,
                word.column,
                ErrorKind::UnknownKey,
            ));
        }
        if !expected.contains(&key) {
            return Err(ReadError::new(
                self.line.number,
                word.column,
                ErrorKind::KeyOrder,
            ));
        }
        if self.seen.contains(&key) {
            return Err(ReadError::new(
                self.line.number,
                word.column,
                ErrorKind::KeyOrder,
            ));
        }
        self.seen.push(key);
        Ok((key, word.token(self.line.number)))
    }

    /// 行の終わりを確かめる。
    pub(crate) fn finish(self, valid: &[&str]) -> Result<(), ReadError> {
        let Some(word) = self.line.words.get(self.index) else {
            return Ok(());
        };
        let kind = match word.key() {
            Some(key) if valid.contains(&key) => ErrorKind::KeyOrder,
            Some(key) if !is_name(key) => ErrorKind::Lexical,
            Some(_) => ErrorKind::UnknownKey,
            None => ErrorKind::NotCanonical,
        };
        Err(ReadError::new(self.line.number, word.column, kind))
    }
}

/// 入力を行に分け、語に分ける。
pub(crate) fn lines(input: &str) -> Result<Vec<LexedLine>, ReadError> {
    if input.is_empty() {
        return Err(ReadError::new(1, 1, ErrorKind::Lexical));
    }
    if !input.ends_with('\n') {
        let line = input.split('\n').count() as u32;
        let column = input
            .rsplit('\n')
            .next()
            .map_or(1, |last| last.chars().count() as u32 + 1);
        return Err(ReadError::new(line, column, ErrorKind::Lexical));
    }
    let body = &input[..input.len() - 1];
    let mut out = Vec::new();
    for (index, text) in body.split('\n').enumerate() {
        let number = index as u32 + 1;
        out.push(line(text, number)?);
    }
    Ok(out)
}

/// 注釈だけの行を、次の行に結び付ける。
pub(crate) fn bind(lines: Vec<LexedLine>) -> Result<Vec<RawLine>, ReadError> {
    let mut out = Vec::new();
    let mut pending: Vec<(u32, String)> = Vec::new();
    for line in lines {
        match line {
            LexedLine::Blank => {}
            LexedLine::Comment { number, text } => pending.push((number, text)),
            LexedLine::Words(mut line) => {
                line.before = pending.drain(..).map(|(_, text)| text).collect();
                out.push(line);
            }
        }
    }
    if let Some((number, _)) = pending.first() {
        return Err(ReadError::new(*number, 1, ErrorKind::NotCanonical));
    }
    Ok(out)
}

fn line(line: &str, number: u32) -> Result<LexedLine, ReadError> {
    let chars: Vec<char> = line.chars().collect();
    if let Some(index) = chars.iter().position(|&c| c == '\r') {
        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
    }
    if chars.iter().all(|&c| c == ' ') {
        return Ok(LexedLine::Blank);
    }
    // 字下げはちょうど2つの空白だけ。値の行は直前の字下げの無い行に属する。
    let indent = if chars.first() == Some(&' ') {
        let spaces = chars.iter().take_while(|&&c| c == ' ').count();
        if spaces != 2 || chars.get(2) == Some(&';') {
            return Err(ReadError::new(number, 1, ErrorKind::NotCanonical));
        }
        true
    } else {
        false
    };
    let start = if indent { 2 } else { 0 };
    if chars.get(start) == Some(&';') {
        return Ok(LexedLine::Comment {
            number,
            text: free_annotation(&chars, start, number)?,
        });
    }
    let end_column = chars.len() as u32 + 1;
    let mut words = Vec::new();
    let mut trailing = None;
    let mut index = start;
    while index < chars.len() {
        let column = index as u32 + 1;
        let mut text = String::new();
        let mut key_end = None;
        let mut quoted = false;
        // `{…}` の中では `:` を値の字として読み、`{` の対応する `}` は語の中で閉じる。
        // 0 = `{` の外、1 = 中、2 = 閉じた後。
        let mut braces = 0u8;
        while index < chars.len() {
            let c = chars[index];
            match c {
                ' ' | ';' if braces == 1 => {
                    return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                }
                ' ' | ';' => break,
                '{' => {
                    // `{…}` は `キー:` の値の頭にだけ置ける（`state:{…}`）。語の途中の `{` は字句でない。
                    if braces != 0 || key_end.is_none_or(|end| text.len() != end + 1) {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                    braces = 1;
                    text.push(c);
                    index += 1;
                }
                '}' => {
                    if braces != 1 {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                    braces = 2;
                    text.push(c);
                    index += 1;
                }
                '[' => {
                    return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                }
                '"' => {
                    if braces != 0 {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                    let starts_value = match key_end {
                        Some(end) => text.len() == end + 1,
                        None => text.is_empty(),
                    };
                    if !starts_value {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                    let (value, next) = string(&chars, index, number)?;
                    text.push_str(&value);
                    quoted = true;
                    index = next;
                    if index < chars.len() && !matches!(chars[index], ' ' | ';') {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                }
                ':' => {
                    if braces == 1 {
                        text.push(c);
                        index += 1;
                        continue;
                    }
                    if key_end.is_some() {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                    key_end = Some(text.len());
                    text.push(':');
                    index += 1;
                }
                _ if braces == 2 => {
                    // `}` の後ろに字は続かない（`{…}` が値の全体）。
                    return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                }
                _ => {
                    text.push(c);
                    index += 1;
                }
            }
        }
        if braces == 1 {
            return Err(ReadError::new(number, column, ErrorKind::Lexical));
        }
        if text.is_empty() && !quoted {
            return Err(ReadError::new(number, column, ErrorKind::Lexical));
        }
        if let Some(end) = key_end {
            if end == 0 {
                return Err(ReadError::new(number, column, ErrorKind::Lexical));
            }
            if !quoted && text.len() == end + 1 {
                return Err(ReadError::new(number, column, ErrorKind::Lexical));
            }
        }
        words.push(RawWord {
            text,
            key_end,
            quoted,
            column,
            generated: None,
        });
        if index >= chars.len() {
            break;
        }
        match chars[index] {
            ';' => {
                return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
            }
            ' ' => {
                let space = index as u32 + 1;
                index += 1;
                if index >= chars.len() {
                    return Err(ReadError::new(number, space, ErrorKind::Lexical));
                }
                match chars[index] {
                    ' ' => {
                        return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                    }
                    ';' => {
                        trailing = Some(free_annotation(&chars, index, number)?);
                        break;
                    }
                    '[' => {
                        let (content, next) = annotation(&chars, index, number)?;
                        if let Some(word) = words.last_mut() {
                            word.generated = Some(content);
                        }
                        index = next;
                        if index >= chars.len() {
                            break;
                        }
                        match chars[index] {
                            ';' => {
                                return Err(ReadError::new(
                                    number,
                                    index as u32 + 1,
                                    ErrorKind::Lexical,
                                ));
                            }
                            ' ' => {
                                let space = index as u32 + 1;
                                index += 1;
                                if index >= chars.len() {
                                    return Err(ReadError::new(number, space, ErrorKind::Lexical));
                                }
                                if chars[index] == ' ' {
                                    return Err(ReadError::new(
                                        number,
                                        index as u32 + 1,
                                        ErrorKind::Lexical,
                                    ));
                                }
                                if chars[index] == '[' {
                                    return Err(ReadError::new(
                                        number,
                                        index as u32 + 1,
                                        ErrorKind::Lexical,
                                    ));
                                }
                                if chars[index] == ';' {
                                    trailing = Some(free_annotation(&chars, index, number)?);
                                    break;
                                }
                            }
                            _ => {
                                return Err(ReadError::new(
                                    number,
                                    index as u32 + 1,
                                    ErrorKind::Lexical,
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {
                return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
            }
        }
    }
    Ok(LexedLine::Words(RawLine {
        number,
        words,
        before: Vec::new(),
        trailing,
        end_column,
        indent,
    }))
}

/// 自由な注釈の字。行の終わりの空白は正規形でない。
fn free_annotation(chars: &[char], semicolon: usize, number: u32) -> Result<String, ReadError> {
    if chars.last() == Some(&' ') {
        return Err(ReadError::new(
            number,
            chars.len() as u32,
            ErrorKind::Lexical,
        ));
    }
    Ok(chars[semicolon + 1..].iter().collect())
}

fn string(chars: &[char], start: usize, number: u32) -> Result<(String, usize), ReadError> {
    let mut out = String::new();
    let mut index = start + 1;
    while index < chars.len() {
        match chars[index] {
            '"' => return Ok((out, index + 1)),
            '\\' => {
                if index + 1 >= chars.len() {
                    return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                }
                match chars[index + 1] {
                    '"' | '\\' => {
                        out.push(chars[index + 1]);
                        index += 2;
                    }
                    _ => {
                        return Err(ReadError::new(number, index as u32 + 2, ErrorKind::Lexical));
                    }
                }
            }
            c => {
                out.push(c);
                index += 1;
            }
        }
    }
    Err(ReadError::new(number, start as u32 + 1, ErrorKind::Lexical))
}

fn annotation(chars: &[char], start: usize, number: u32) -> Result<(String, usize), ReadError> {
    let mut out = String::new();
    let mut index = start + 1;
    while index < chars.len() {
        match chars[index] {
            ']' => return Ok((out, index + 1)),
            '\\' => {
                if index + 1 >= chars.len() {
                    return Err(ReadError::new(number, index as u32 + 1, ErrorKind::Lexical));
                }
                match chars[index + 1] {
                    ']' | '\\' => {
                        out.push(chars[index + 1]);
                        index += 2;
                    }
                    _ => {
                        return Err(ReadError::new(number, index as u32 + 2, ErrorKind::Lexical));
                    }
                }
            }
            c => {
                out.push(c);
                index += 1;
            }
        }
    }
    Err(ReadError::new(number, start as u32 + 1, ErrorKind::Lexical))
}

/// 語と注釈を書く。
pub(crate) fn write_line(out: &mut String, words: &[String], annotations: &Annotations) {
    write_line_at(out, words, annotations, false);
}

/// 字下げする行を書く。注釈だけの行は字下げしない。
pub(crate) fn write_indented_line(out: &mut String, words: &[String], annotations: &Annotations) {
    write_line_at(out, words, annotations, true);
}

fn write_line_at(out: &mut String, words: &[String], annotations: &Annotations, indent: bool) {
    for comment in &annotations.before {
        assert!(
            !comment.contains('\n') && !comment.contains('\r'),
            "a free annotation contains a line break"
        );
        assert!(
            !comment.ends_with(' '),
            "a free annotation ends with a space"
        );
        out.push(';');
        out.push_str(comment);
        out.push('\n');
    }
    let mut annotated = alloc::vec![false; words.len()];
    for generated in &annotations.generated {
        assert!(
            generated.word < words.len(),
            "a generated annotation points past the line"
        );
        assert!(!annotated[generated.word], "two annotations on one word");
        annotated[generated.word] = true;
    }
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        if index == 0 && indent {
            out.push_str("  ");
        }
        out.push_str(word);
        if annotated[index] {
            let generated = annotations
                .generated
                .iter()
                .find(|generated| generated.word == index)
                .expect("a word is marked as annotated");
            out.push_str(" [");
            crate::syntax::write_generated(out, &generated.text);
            out.push(']');
        }
    }
    if let Some(trailing) = &annotations.trailing {
        assert!(
            !trailing.contains('\n') && !trailing.contains('\r'),
            "a free annotation contains a line break"
        );
        assert!(
            !trailing.ends_with(' '),
            "a free annotation ends with a space"
        );
        out.push_str(" ;");
        out.push_str(trailing);
    }
    out.push('\n');
}

/// 注釈の無い語だけを書く。
pub(crate) fn write_canonical_line(out: &mut String, words: &[String]) {
    for (index, word) in words.iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        out.push_str(word);
    }
    out.push('\n');
}

/// 行を順に読む。
pub(crate) struct Cursor<'a> {
    lines: &'a [RawLine],
    index: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(lines: &'a [RawLine]) -> Self {
        Self { lines, index: 0 }
    }

    pub(crate) fn next(&mut self) -> Option<&'a RawLine> {
        let line = self.lines.get(self.index)?;
        self.index += 1;
        Some(line)
    }

    pub(crate) fn peek(&self) -> Option<&'a RawLine> {
        self.lines.get(self.index)
    }

    pub(crate) fn next_required(&mut self) -> Result<&'a RawLine, ReadError> {
        if let Some(line) = self.next() {
            return Ok(line);
        }
        let (line, column) = self
            .lines
            .last()
            .map_or((1, 1), |last| (last.number, last.end_column));
        Err(ReadError::new(line, column, ErrorKind::NotCanonical))
    }

    pub(crate) fn eof(&self) -> bool {
        self.index >= self.lines.len()
    }
}
