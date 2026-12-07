//! 画面の設定（テーマと言語）の読み書き。`key=value` の1行1項目。

use std::path::PathBuf;

use cardsim_app::{Locale, Settings, Theme};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cardsim-settings-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

#[test]
fn the_settings_round_trip() {
    let dir = temp_dir("round-trip");
    // 親のディレクトリが無ければ作る。
    let path = dir.join("cardsim").join("settings.txt");
    let settings = Settings {
        theme: Theme::Dark,
        lang: Locale::En,
        data_root: None,
    };
    settings.save(&path).expect("the settings are written");
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(text, "theme=dark\nlang=en\n");
}

#[test]
fn the_data_root_round_trips() {
    let dir = temp_dir("data-root");
    let path = dir.join("settings.txt");
    let settings = Settings {
        theme: Theme::Light,
        lang: Locale::Ja,
        data_root: Some(PathBuf::from("local/cardsim-data")),
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(text, "theme=light\nlang=ja\ndata_root=local/cardsim-data\n");
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// 空の `data_root=` は無いものとして読む（既定を使う）。
#[test]
fn an_empty_data_root_means_the_default() {
    let path = PathBuf::from("settings.txt");
    let (settings, warnings) = Settings::parse(&path, "data_root=\n");
    assert_eq!(settings.data_root, None);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_missing_file_gives_the_defaults() {
    let dir = temp_dir("missing");
    let path = dir.join("settings.txt");
    let (settings, warnings) = Settings::load(&path);
    assert_eq!(settings, Settings::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(settings.theme, Theme::Light);
    assert_eq!(settings.lang, Locale::Ja);
}

#[test]
fn unknown_lines_are_reported_and_skipped() {
    let dir = temp_dir("unknown");
    let path = dir.join("settings.txt");
    let text = "\n\
        theme=dark\n\
        mood=happy\n\
        lang=fr\n\
        no equals sign\n\
        lang=en\n";
    let (settings, warnings) = Settings::parse(&path, text);
    // 読めた行は読み、読めない行は飛ばす。
    assert_eq!(settings.theme, Theme::Dark);
    assert_eq!(settings.lang, Locale::En);
    // 警告はファイル名と行番号を含む。
    let name = path.display().to_string();
    assert_eq!(warnings.len(), 3);
    assert!(
        warnings[0].contains(&format!("{name}:3")),
        "{}",
        warnings[0]
    );
    assert!(warnings[0].contains("mood"), "{}", warnings[0]);
    assert!(
        warnings[1].contains(&format!("{name}:4")),
        "{}",
        warnings[1]
    );
    assert!(warnings[1].contains("fr"), "{}", warnings[1]);
    assert!(
        warnings[2].contains(&format!("{name}:5")),
        "{}",
        warnings[2]
    );
}

#[test]
fn the_codes_parse_and_print() {
    for theme in Theme::ALL {
        assert_eq!(Theme::parse(theme.code()), Some(theme));
    }
    assert_eq!(Theme::parse("Dark"), None);
    for lang in Locale::ALL {
        assert_eq!(Locale::parse(lang.code()), Some(lang));
    }
    assert_eq!(Locale::parse("jp"), None);
}
