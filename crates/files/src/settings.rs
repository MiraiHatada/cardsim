//! 画面の設定のファイル（TOML）の読み書き。
//!
//! 値はこの crate の [`SettingValue`] で返し、`toml` の型を外へ出さない。
//! 読む結果は、ファイルが無い（[`SettingsContents::Missing`]）・読めた（[`SettingsContents::Table`]）・読めない（[`SettingsContents::Unreadable`]）に分ける。
//! 読めないときの文言は、ファイル名と、文法の誤りなら行と桁を含む英語の1行。
//! 書くときは親のディレクトリを作る。

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

use toml::Value;

/// 設定のファイルの値。
///
/// 表は名前の昇順。`toml` の型を公開の口に出さないための型。
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    /// 文字列。
    String(String),
    /// 整数。
    Integer(i64),
    /// 小数。
    Float(f64),
    /// 真偽。
    Boolean(bool),
    /// 表。
    Table(BTreeMap<String, SettingValue>),
    /// 設定に使わない型。英語の型の名前を持つ（`"an array"` など）。
    Unsupported(&'static str),
}

impl SettingValue {
    /// 値の型の英語の名前。警告に使う。
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::String(_) => "a string",
            Self::Integer(_) => "an integer",
            Self::Float(_) => "a float",
            Self::Boolean(_) => "a boolean",
            Self::Table(_) => "a table",
            Self::Unsupported(name) => name,
        }
    }

    /// `toml` の値にする。設定に使わない型は `None`。
    fn to_toml(&self) -> Option<Value> {
        match self {
            Self::String(text) => Some(Value::String(text.clone())),
            Self::Integer(value) => Some(Value::Integer(*value)),
            Self::Float(value) => Some(Value::Float(*value)),
            Self::Boolean(value) => Some(Value::Boolean(*value)),
            Self::Table(rows) => {
                let mut table = toml::Table::new();
                for (key, value) in rows {
                    table.insert(key.clone(), value.to_toml()?);
                }
                Some(Value::Table(table))
            }
            Self::Unsupported(_) => None,
        }
    }

    /// `toml` の値から作る。表の名前は昇順に並ぶ。
    fn from_toml(value: Value) -> Self {
        match value {
            Value::String(text) => Self::String(text),
            Value::Integer(value) => Self::Integer(value),
            Value::Float(value) => Self::Float(value),
            Value::Boolean(value) => Self::Boolean(value),
            Value::Table(table) => Self::Table(
                table
                    .into_iter()
                    .map(|(key, value)| (key, Self::from_toml(value)))
                    .collect(),
            ),
            Value::Datetime(_) => Self::Unsupported("a datetime"),
            Value::Array(_) => Self::Unsupported("an array"),
        }
    }
}

/// 設定のファイルを読んだ結果。
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsContents {
    /// ファイルが無い。
    Missing,
    /// 読めた設定の表。
    Table(BTreeMap<String, SettingValue>),
    /// 読めない。ファイル名を含む英語の1行。
    Unreadable(String),
}

/// `path` の設定を読む。ファイルが無ければ [`SettingsContents::Missing`]。
pub fn read(path: &Path) -> SettingsContents {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return SettingsContents::Missing,
        Err(error) => {
            return SettingsContents::Unreadable(format!(
                "{}: cannot read the settings: {error}",
                path.display()
            ));
        }
    };
    match text.parse::<toml::Table>() {
        Ok(table) => SettingsContents::Table(
            table
                .into_iter()
                .map(|(key, value)| (key, SettingValue::from_toml(value)))
                .collect(),
        ),
        Err(error) => SettingsContents::Unreadable(syntax_error(path, &error, &text)),
    }
}

/// `path` に設定を書く。親のディレクトリが無ければ作る。
pub fn write(path: &Path, table: &BTreeMap<String, SettingValue>) -> Result<(), String> {
    let mut document = toml::Table::new();
    for (key, value) in table {
        let value = value.to_toml().ok_or_else(|| {
            format!(
                "{}: {key}: cannot write {}",
                path.display(),
                value.type_name()
            )
        })?;
        document.insert(key.clone(), value);
    }
    let text = document.to_string();
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// 文法の誤りを、ファイル名で始まる1行にする。行と桁は `toml` の誤りの範囲から作る。
fn syntax_error(path: &Path, error: &toml::de::Error, text: &str) -> String {
    let Some(span) = error.span() else {
        return format!("{}: {}", path.display(), error.message());
    };
    let (line, column) = line_column(text, span.start);
    format!(
        "{}: line {line}, column {column}: {}",
        path.display(),
        error.message()
    )
}

/// `index` の行と桁。どちらも1から数える。
fn line_column(text: &str, index: usize) -> (usize, usize) {
    // `index` が文字の途中に落ちても panic しない。位置は警告にしか使わない。
    let before = text.get(..index).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit_once('\n')
        .map_or(before, |(_, rest)| rest)
        .chars()
        .count()
        + 1;
    (line, column)
}
