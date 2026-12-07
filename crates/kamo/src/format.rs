//! 形式の行。`.damo` の `format` の行と記録の見出しが同じ型を使う。
//!
//! 型（形式・形式の語・環境・一覧の連番）は `cardsim-loadout` が持つ。このモジュールは行の読み書きだけを持つ。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_loadout::{Environment, Format, FormatKind, FormatWord, LimitId};

use crate::error::{ErrorKind, ReadError};
use crate::lex::{Args, RawLine};
use crate::syntax::{Annotated, Annotations, Generated, Token, name, number_text, u8_number};

/// `format` の行のキー（この順）。
const FORMAT_KEYS: &[&str] = &["environment", "limits"];

/// 一覧を持たない形式の `format` の行のキー。
const KEYS_WITHOUT_LIMITS: &[&str] = &["environment"];

/// `format` の行を読む。`.damo` と記録の見出しの両方で使う。
pub(crate) fn parse_line(line: &RawLine) -> Result<Annotated<Format>, ReadError> {
    let parsed = parse_line_inner(line);
    match parsed {
        // 旧い形（`environment:10 revision:3`）は読まず、新しい形を誤りの文で名指す。
        Err(_) if is_the_old_form(line) => Err(old_form_error(line)),
        other => other,
    }
}

/// `format` の行を読む。
fn parse_line_inner(line: &RawLine) -> Result<Annotated<Format>, ReadError> {
    crate::record::reject_mark(line)?;
    crate::record::reject_indent(line)?;
    let mut args = Args::new(line);
    let row = args.positional()?;
    if name(row)? != "format" {
        return Err(row.error(ErrorKind::UnknownRow));
    }
    let word = parse_word(args.positional()?)?;
    let environment = parse_environment(args.key("environment", FORMAT_KEYS)?)?;
    // 一覧の連番を読むのはアンリミテッドだけ。
    // 一覧を持たない形式の `limits` は知らないキーにする（欠けたキーは `not canonical`）。
    let (kind, valid): (FormatKind, &[&str]) = match word {
        FormatWord::Rotation => (FormatKind::Rotation, KEYS_WITHOUT_LIMITS),
        FormatWord::Unlimited => {
            let limits = u8_number(args.key("limits", FORMAT_KEYS)?)?;
            (
                FormatKind::Unlimited {
                    limits: LimitId::new(limits),
                },
                FORMAT_KEYS,
            )
        }
        FormatWord::Infinity => (FormatKind::Infinity, KEYS_WITHOUT_LIMITS),
    };
    args.finish(valid)?;
    Ok(Annotated {
        value: Format::new(kind, environment),
        annotations: line.annotations(),
    })
}

/// 形式の語を読む。
fn parse_word(token: Token<'_>) -> Result<FormatWord, ReadError> {
    match name(token)? {
        "rotation" => Ok(FormatWord::Rotation),
        "unlimited" => Ok(FormatWord::Unlimited),
        "infinity" => Ok(FormatWord::Infinity),
        _ => Err(token.error(ErrorKind::NotCanonical)),
    }
}

/// `environment` の値 `<弾>.<リビジョン>` を読む。
fn parse_environment(token: Token<'_>) -> Result<Environment, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    let Some((card_set, revision)) = token.text.split_once('.') else {
        return Err(token.error(ErrorKind::NotCanonical));
    };
    let number = number_text(card_set, token.line, token.column)?;
    let number = u8::try_from(number).map_err(|_| token.error(ErrorKind::NotCanonical))?;
    let revision = number_text(revision, token.line, token.column)?;
    let revision = u8::try_from(revision).map_err(|_| token.error(ErrorKind::NotCanonical))?;
    Environment::try_new(number, revision).ok_or_else(|| token.error(ErrorKind::NotCanonical))
}

/// 旧い形の `format` の行を `format <語> environment:<弾>.<リビジョン>` に直す。
/// 旧い形でなければ `None`。
///
/// 字の並びではなく、行の語と、語に付く注釈の単位で直す。
/// `environment` か `revision` に付いた生成の注釈は、まとめた語に移す。
/// 両方に付いていれば、空白でつないだ注釈にまとめる（注釈の文は捨てない）。
/// 自由な注釈と、`format` の行の外の字は変えない。
pub fn rewrite_old_format_line(line: &str) -> Option<String> {
    let lexed = crate::lex::lines(&alloc::format!("{line}\n")).ok()?;
    if lexed.len() != 1 {
        return None;
    }
    let raw = crate::lex::bind(lexed).ok()?.into_iter().next()?;
    if raw.first() != "format" {
        return None;
    }
    let environment = raw
        .words
        .iter()
        .position(|word| word.key() == Some("environment"))?;
    let revision = environment + 1;
    let revision_word = raw.words.get(revision)?;
    if revision_word.key() != Some("revision") {
        return None;
    }
    let set_value = raw.words[environment].value()?;
    let revision_value = revision_word.value()?;
    if set_value.contains('.') || !is_digits(set_value) || !is_digits(revision_value) {
        return None;
    }
    let mut words: Vec<String> = raw
        .words
        .iter()
        .map(|word| word.text.as_str().to_string())
        .collect();
    words[environment] = alloc::format!("environment:{set_value}.{revision_value}");
    words.remove(revision);
    let mut generated = Vec::new();
    let mut merged = None;
    for (index, word) in raw.words.iter().enumerate() {
        let Some(text) = &word.generated else {
            continue;
        };
        if index == revision {
            merged = Some(match merged {
                Some(first) => alloc::format!("{first} {text}"),
                None => text.clone(),
            });
        } else if index == environment {
            merged = Some(text.clone());
        } else {
            generated.push(Generated {
                word: if index > revision { index - 1 } else { index },
                text: text.clone(),
            });
        }
    }
    if let Some(text) = merged {
        generated.push(Generated {
            word: environment,
            text,
        });
    }
    generated.sort_by_key(|generated| generated.word);
    let annotations = Annotations {
        before: raw.before.clone(),
        generated,
        trailing: raw.trailing.clone(),
    };
    let mut out = String::new();
    crate::lex::write_line(&mut out, &words, &annotations);
    out.pop();
    Some(out)
}

/// 10進の数字だけか。空は数字でない。
fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `format` の行が旧い形（`environment:<弾> revision:<リビジョン>`）か。
fn is_the_old_form(line: &RawLine) -> bool {
    line.first() == "format"
        && (line.words.iter().any(|word| word.key() == Some("revision"))
            || line.words.iter().any(|word| {
                word.key() == Some("environment")
                    && !word.value().is_some_and(|value| value.contains('.'))
            }))
}

/// 旧い形を読んだ誤り。新しい形を名指す。
fn old_form_error(line: &RawLine) -> ReadError {
    let column = line
        .words
        .iter()
        .find(|word| word.key() == Some("environment") || word.key() == Some("revision"))
        .map_or(line.first_column(), |word| word.column);
    ReadError::renamed_format(line.number, column)
}

/// `format` の行の語。
pub(crate) fn words(format: Format) -> Vec<String> {
    let mut words = alloc::vec![
        "format".to_string(),
        format.kind.as_str().to_string(),
        format!(
            "environment:{}.{}",
            format.environment.card_set.number(),
            format.environment.revision
        ),
    ];
    if let Some(limits) = format.limits() {
        words.push(format!("limits:{limits}"));
    }
    words
}

/// `format` の行を書く。
pub(crate) fn write_line(out: &mut String, format: &Annotated<Format>) {
    crate::lex::write_line(out, &words(format.value), &format.annotations);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_formats_write_the_keys_in_order() {
        let rotation = Format::rotation(Environment::new(10, 1));
        assert_eq!(
            words(rotation),
            ["format", "rotation", "environment:10.1"].map(ToString::to_string)
        );
        let unlimited = Format::new(
            FormatKind::Unlimited {
                limits: LimitId::new(0),
            },
            Environment::new(10, 1),
        );
        assert_eq!(
            words(unlimited),
            ["format", "unlimited", "environment:10.1", "limits:0"].map(ToString::to_string)
        );
        let infinity = Format::new(FormatKind::Infinity, Environment::new(10, 1));
        assert_eq!(
            words(infinity),
            ["format", "infinity", "environment:10.1"].map(ToString::to_string)
        );
    }

    #[test]
    fn the_old_row_is_rewritten_with_its_annotations() {
        assert_eq!(
            rewrite_old_format_line("format rotation environment:9 [第9弾] revision:1").as_deref(),
            Some("format rotation environment:9.1 [第9弾]")
        );
        assert_eq!(
            rewrite_old_format_line("format rotation environment:9 revision:1 [第1弾]").as_deref(),
            Some("format rotation environment:9.1 [第1弾]")
        );
        assert_eq!(
            rewrite_old_format_line(
                "format rotation environment:9 [一] revision:1 [二] ; environment:9 revision:1"
            )
            .as_deref(),
            Some("format rotation environment:9.1 [一 二] ; environment:9 revision:1")
        );
        assert_eq!(
            rewrite_old_format_line("format rotation environment:9.1"),
            None
        );
        assert_eq!(
            rewrite_old_format_line("format rotation environment:9.1 ; revision:1"),
            None
        );
    }
}
