//! 設定のファイル（TOML）の読み書きと、その `data_root` の読み取り。

use std::collections::BTreeMap;
use std::path::PathBuf;

use cardsim_files::dirs::settings_data_root_at;
use cardsim_files::settings::{self, SettingValue, SettingsContents};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cardsim-files-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

/// 本文そのままの設定のファイルを書く（文法の誤りも試せるように）。
fn write_text(name: &str, text: &str) -> PathBuf {
    let path = temp_dir(name).join("settings.toml");
    std::fs::write(&path, text).expect("the settings are written");
    path
}

#[test]
fn the_settings_round_trip() {
    let dir = temp_dir("round-trip");
    // 親のディレクトリが無ければ作る。
    let path = dir.join("cardsim").join("settings.toml");
    let mut columns = BTreeMap::new();
    columns.insert("name".to_string(), SettingValue::Float(180.0));
    let mut records = BTreeMap::new();
    records.insert("columns".to_string(), SettingValue::Table(columns));
    let mut table = BTreeMap::new();
    table.insert(
        "theme".to_string(),
        SettingValue::String("dark".to_string()),
    );
    table.insert("records".to_string(), SettingValue::Table(records));

    settings::write(&path, &table).expect("the settings are written");
    assert_eq!(settings::read(&path), SettingsContents::Table(table));
}

#[test]
fn a_missing_file_is_reported() {
    let path = temp_dir("missing").join("settings.toml");
    assert_eq!(settings::read(&path), SettingsContents::Missing);
}

/// 文法の誤りは、ファイル名と行・桁を含む1行にする。
#[test]
fn a_broken_file_is_reported_with_the_line_and_column() {
    let path = write_text("broken", "theme = \"dark\"\nlang = \n");
    let SettingsContents::Unreadable(message) = settings::read(&path) else {
        panic!("a broken file is unreadable");
    };
    assert!(message.contains(&path.display().to_string()), "{message}");
    assert!(message.contains("line 2, column 8"), "{message}");
    assert_eq!(message.lines().count(), 1, "{message}");
}

/// 表と、設定に使わない型も読む。型の名前は英語で返す。
#[test]
fn the_values_keep_their_kinds() {
    let path = write_text(
        "kinds",
        "text = \"x\"\ncount = 3\nratio = 1.5\nflag = true\nlist = [1, 2]\n\
         when = 1979-05-27T07:32:00Z\n[table]\ninner = \"y\"\n",
    );
    let SettingsContents::Table(table) = settings::read(&path) else {
        panic!("the file reads");
    };
    assert_eq!(table["text"], SettingValue::String("x".to_string()));
    assert_eq!(table["count"], SettingValue::Integer(3));
    assert_eq!(table["ratio"], SettingValue::Float(1.5));
    assert_eq!(table["flag"], SettingValue::Boolean(true));
    assert_eq!(table["list"], SettingValue::Unsupported("an array"));
    assert_eq!(table["when"], SettingValue::Unsupported("a datetime"));
    let SettingValue::Table(inner) = &table["table"] else {
        panic!("the table reads");
    };
    assert_eq!(inner["inner"], SettingValue::String("y".to_string()));
    assert_eq!(table["list"].type_name(), "an array");
}

/// 設定に使わない型は書けない。
#[test]
fn an_unsupported_value_cannot_be_written() {
    let path = temp_dir("unsupported").join("settings.toml");
    let mut table = BTreeMap::new();
    table.insert("list".to_string(), SettingValue::Unsupported("an array"));
    let error = settings::write(&path, &table).expect_err("the value cannot be written");
    assert!(error.contains("an array"), "{error}");
    assert!(!path.exists());
}

/// 同じ `data_root` が2つあると文法の誤りなので、値は無い。
#[test]
fn a_duplicated_data_root_is_a_syntax_error() {
    let path = write_text(
        "duplicate-root",
        "data_root = \"C:\\\\one\"\ndata_root = 'C:\\two'\n",
    );
    assert!(matches!(
        settings::read(&path),
        SettingsContents::Unreadable(_)
    ));
    assert_eq!(settings_data_root_at(&path), None);
}

/// 行末のコメントが付いていても読める。
#[test]
fn a_comment_after_the_data_root_is_read() {
    let path = write_text("root-comment", "data_root = \"C:\\\\one\" # the root\n");
    assert_eq!(settings_data_root_at(&path), Some(PathBuf::from("C:\\one")));
}

/// 空の文字列と文字列でない値は、無いものとして扱う。
#[test]
fn an_empty_or_non_string_data_root_is_none() {
    let empty = write_text("empty-root", "data_root = \"\"\n");
    assert_eq!(settings_data_root_at(&empty), None);
    let number = write_text("number-root", "data_root = 3\n");
    assert_eq!(settings_data_root_at(&number), None);
    let missing = temp_dir("missing-root").join("settings.toml");
    assert_eq!(settings_data_root_at(&missing), None);
}

/// 表の中の同じ名前の項目は、トップレベルの `data_root` ではない。
#[test]
fn a_data_root_inside_a_table_is_not_the_top_level_one() {
    let path = write_text(
        "nested-root",
        "data_root = 'top'\n[records.columns]\ndata_root = 'column'\n",
    );
    assert_eq!(settings_data_root_at(&path), Some(PathBuf::from("top")));
}
