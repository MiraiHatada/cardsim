//! 画面の設定（テーマ・言語・データのルート・記録の一覧の列の幅）の読み書き。形式はTOML。

use std::collections::BTreeMap;
use std::path::PathBuf;

use cardsim_app::{
    AgentKind, DeckId, FormatWord, GameForm, Locale, NewGame, Settings, Theme, TurnOrder,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cardsim-settings-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir
}

/// 設定のファイルを本文そのままに書く（文法の誤りも試せるように）。
fn write_file(name: &str, text: &str) -> PathBuf {
    let path = temp_dir(name).join("settings.toml");
    std::fs::write(&path, text).expect("the settings are written");
    path
}

/// 本文を書いて読み、警告も返す。
fn load_text(name: &str, text: &str) -> (PathBuf, Settings, Vec<String>) {
    let path = write_file(name, text);
    let (settings, warnings) = Settings::load(&path);
    (path, settings, warnings)
}

/// 列の幅の表。名前の昇順に並べる。
fn columns(rows: &[(&str, f32)]) -> BTreeMap<String, f32> {
    let mut columns = BTreeMap::new();
    for (name, width) in rows {
        columns.insert((*name).to_string(), *width);
    }
    columns
}

/// 文字に合わせた端数のある幅は、画素の整数に丸めて書く。
#[test]
fn a_fractional_width_is_written_in_whole_pixels() {
    let path = temp_dir("fraction").join("settings.toml");
    let settings = Settings {
        record_columns: columns(&[("name", 210.700_01)]),
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert!(text.contains("name = 211.0\n"), "{text}");
}

/// 文法の壊れたファイルは上書きしない。手で書いた欄を既定で消さないため。
#[test]
fn a_broken_file_is_not_overwritten() {
    let dir = temp_dir("broken-save");
    let path = dir.join("settings.toml");
    let broken = "theme = \"github-dark\"\ndata_root = \"D:\\\\cardsim\n";
    std::fs::write(&path, broken).expect("the broken file is written");
    let error = Settings::default()
        .save(&path)
        .expect_err("a broken file is not overwritten");
    assert!(error.contains("settings.toml"), "{error}");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(text, broken);
}

#[test]
fn the_settings_round_trip() {
    let dir = temp_dir("round-trip");
    // 親のディレクトリが無ければ作る。
    let path = dir.join("cardsim").join("settings.toml");
    let settings = Settings {
        theme: Theme::GitHubLight,
        lang: Locale::En,
        data_root: None,
        record_columns: columns(&[("name", 180.), ("time", 140.)]),
        record_filter_open: true,
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(
        text,
        "lang = \"en\"\ntheme = \"github-light\"\n\n[records.columns]\nname = 180.0\ntime = 140.0\n"
    );
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");

    // 読んで書くと、同じ文書になる。
    let again = dir.join("again.toml");
    loaded.save(&again).expect("the settings are written again");
    assert_eq!(
        std::fs::read_to_string(&again).expect("the file is readable"),
        text
    );
}

/// `\` を含むパスも、書いて読むと同じ値になる。
#[test]
fn the_data_root_round_trips() {
    let dir = temp_dir("data-root");
    let path = dir.join("settings.toml");
    let settings = Settings {
        theme: Theme::GitHubDark,
        lang: Locale::Ja,
        data_root: Some(PathBuf::from("D:\\cardsim\\data")),
        record_columns: BTreeMap::new(),
        record_filter_open: true,
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// 列の幅は名前の昇順に書く。トップレベルの欄の後ろに表を置く。
#[test]
fn the_column_widths_are_written_in_name_order() {
    let dir = temp_dir("order");
    let path = dir.join("settings.toml");
    let settings = Settings {
        record_columns: columns(&[("time", 140.), ("kind", 90.), ("name", 180.)]),
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(
        text,
        "lang = \"ja\"\ntheme = \"github-dark\"\n\n[records.columns]\nkind = 90.0\nname = 180.0\ntime = 140.0\n"
    );
}

/// 欄を省いたファイルと、空のファイルは既定。
#[test]
fn a_file_without_fields_gives_the_defaults() {
    let (_, settings, warnings) = load_text("no-fields", "");
    assert_eq!(settings, Settings::default());
    assert!(warnings.is_empty(), "{warnings:?}");

    // 省いた欄は既定。
    let (_, settings, warnings) = load_text("theme-only", "theme = \"github-light\"\n");
    assert_eq!(settings.theme, Theme::GitHubLight);
    assert_eq!(settings.lang, Locale::Ja);
    assert_eq!(settings.data_root, None);
    assert!(settings.record_columns.is_empty());
    assert!(warnings.is_empty(), "{warnings:?}");

    let (_, settings, warnings) = load_text("records-only", "[records.columns]\n");
    assert_eq!(settings, Settings::default());
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_missing_file_gives_the_defaults() {
    let dir = temp_dir("missing");
    let path = dir.join("settings.toml");
    let (settings, warnings) = Settings::load(&path);
    assert_eq!(settings, Settings::default());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(settings.theme, Theme::GitHubDark);
    assert_eq!(settings.lang, Locale::Ja);
}

/// 知らない欄は欄の名前つきの警告にし、ほかの欄は読む。
#[test]
fn unknown_fields_are_reported_by_name_and_skipped() {
    let text = "\
        theme = \"github-dark\"\n\
        mood = \"happy\"\n\
        [window]\n\
        width = 800\n\
        [records.columns]\n\
        name = 180.0\n";
    let (path, settings, warnings) = load_text("unknown-fields", text);
    assert_eq!(settings.theme, Theme::GitHubDark);
    assert_eq!(settings.record_columns, columns(&[("name", 180.)]));
    let name = path.display().to_string();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings.iter().all(|warning| warning.contains(&name)));
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("mood") && warning.contains("unknown field")),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|warning| warning.contains("window")),
        "{warnings:?}"
    );
}

/// 知らないテーマと言語は欄の名前つきの警告にし、ほかの欄は読む。
#[test]
fn an_unknown_theme_and_language_are_reported_by_name() {
    let text = "theme = \"blue\"\nlang = \"fr\"\ndata_root = 'D:\\cardsim'\n";
    let (_, settings, warnings) = load_text("unknown-codes", text);
    assert_eq!(settings.theme, Theme::GitHubDark);
    assert_eq!(settings.lang, Locale::Ja);
    assert_eq!(settings.data_root, Some(PathBuf::from("D:\\cardsim")));
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("theme") && warning.contains("blue")),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("lang") && warning.contains("fr")),
        "{warnings:?}"
    );
}

/// 数でない幅は欄の名前つきの警告にして読み飛ばし、ほかの列は読む。
#[test]
fn a_width_that_is_not_a_number_is_reported_by_name() {
    let (_, settings, warnings) = load_text(
        "width-not-number",
        "[records.columns]\nname = \"wide\"\nkine = 120\n",
    );
    assert_eq!(settings.record_columns, columns(&[("kine", 120.)]));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("records.columns.name"),
        "{}",
        warnings[0]
    );
    assert!(warnings[0].contains("a number"), "{}", warnings[0]);
}

/// 知らない列の名前は警告にしない（画面が捨てる）。
#[test]
fn an_unknown_column_name_is_kept() {
    let (_, settings, warnings) = load_text(
        "unknown-column",
        "[records.columns]\nname = 180.0\nfavourite = 90.0\n",
    );
    assert_eq!(
        settings.record_columns,
        columns(&[("favourite", 90.), ("name", 180.)])
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// 文法の壊れたファイルは警告1つにして、全部を既定にする。
#[test]
fn a_broken_file_warns_once_and_gives_the_defaults() {
    let (path, settings, warnings) = load_text("broken", "theme = \"github-dark\"\nlang = \n");
    assert_eq!(settings, Settings::default());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let warning = &warnings[0];
    assert!(warning.contains(&path.display().to_string()), "{warning}");
    assert!(warning.contains("line 2"), "{warning}");
}

/// 欄の型が違えば、その欄だけを既定にしてほかの欄を読む。
#[test]
fn a_field_of_the_wrong_type_is_reported_and_the_rest_reads() {
    let (_, settings, warnings) = load_text("wrong-type", "theme = 3\nlang = \"en\"\n");
    assert_eq!(settings.theme, Theme::GitHubDark);
    assert_eq!(settings.lang, Locale::En);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("theme"), "{}", warnings[0]);
    assert!(warnings[0].contains("an integer"), "{}", warnings[0]);
}

#[test]
fn the_codes_parse_and_print() {
    for theme in Theme::ALL {
        assert_eq!(Theme::parse(theme.code()), Some(theme));
    }
    assert_eq!(Theme::parse("GitHub Dark"), None);
    for lang in Locale::ALL {
        assert_eq!(Locale::parse(lang.code()), Some(lang));
    }
    assert_eq!(Locale::parse("jp"), None);
}

/// 記録の絞り込みの欄の既定は開いた状態。畳んだときだけ `[records] filter_open = false` を書く。
#[test]
fn the_filter_pane_state_round_trips() {
    let dir = temp_dir("filter-pane");
    let path = dir.join("settings.toml");
    let (settings, warnings) = Settings::load(&path);
    assert!(settings.record_filter_open, "the pane starts open");
    assert!(warnings.is_empty(), "{warnings:?}");

    let settings = Settings {
        record_filter_open: false,
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(
        text,
        "lang = \"ja\"\ntheme = \"github-dark\"\n\n[records]\nfilter_open = false\n"
    );
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// 開いた状態は既定なので書かない。列の幅だけを書く。
#[test]
fn an_open_filter_pane_is_not_written() {
    let dir = temp_dir("filter-open");
    let path = dir.join("settings.toml");
    let settings = Settings {
        record_columns: columns(&[("name", 180.)]),
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert!(!text.contains("filter_open"), "{text}");
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// 真偽でない `filter_open` は欄の名前つきの警告にして読み飛ばす。
#[test]
fn a_filter_pane_state_that_is_not_a_boolean_is_reported() {
    let (_, settings, warnings) = load_text("filter-type", "[records]\nfilter_open = 1\n");
    assert!(settings.record_filter_open, "the default is kept");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("records.filter_open"),
        "{}",
        warnings[0]
    );
    assert!(warnings[0].contains("a boolean"), "{}", warnings[0]);
}

/// 列の幅と、畳んだ絞り込みの欄を両方書いても、読むと同じ値になる。
#[test]
fn the_column_widths_and_the_filter_pane_state_are_written_together() {
    let dir = temp_dir("filter-and-columns");
    let path = dir.join("settings.toml");
    let settings = Settings {
        record_columns: columns(&[("name", 180.)]),
        record_filter_open: false,
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert!(text.contains("[records]"), "{text}");
    assert!(text.contains("[records.columns]"), "{text}");
    assert!(text.contains("filter_open = false"), "{text}");
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// 既定でない始め方。
fn chosen_new_game() -> NewGame {
    NewGame {
        decks: [Some(DeckId::new(3)), Some(DeckId::new(8))],
        form: GameForm::Agents,
        turn_order: TurnOrder::Second,
        agent: AgentKind::Random,
        format: FormatWord::Unlimited,
    }
}

#[test]
fn the_new_game_round_trips() {
    let path = temp_dir("new-game").join("settings.toml");
    let settings = Settings {
        new_game: chosen_new_game(),
        ..Settings::default()
    };
    settings.save(&path).expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert_eq!(
        text,
        "lang = \"ja\"\ntheme = \"github-dark\"\n\n[new_game]\nagent = \"random\"\nform = \"agents\"\nformat = \"unlimited\"\nleft_deck = 3\nright_deck = 8\nturn_order = \"second\"\n"
    );
    let (loaded, warnings) = Settings::load(&path);
    assert_eq!(loaded, settings);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn the_default_new_game_is_not_written() {
    let path = temp_dir("new-game-default").join("settings.toml");
    Settings::default()
        .save(&path)
        .expect("the settings are written");
    let text = std::fs::read_to_string(&path).expect("the file is readable");
    assert!(!text.contains("new_game"), "{text}");
}

/// 知らない語の欄だけが既定になり、ほかの欄は読める。
#[test]
fn an_unknown_word_of_the_new_game_resets_only_that_field() {
    let (path, settings, warnings) = load_text(
        "new-game-word",
        "[new_game]\nleft_deck = 3\nform = \"agents\"\nturn_order = \"third\"\nagent = \"random\"\n",
    );
    assert_eq!(
        settings.new_game,
        NewGame {
            decks: [Some(DeckId::new(3)), None],
            form: GameForm::Agents,
            agent: AgentKind::Random,
            ..NewGame::default()
        }
    );
    assert_eq!(
        warnings,
        [format!(
            "cardsim: {}: new_game.turn_order: unknown word \"third\"",
            path.display()
        )]
    );
}
