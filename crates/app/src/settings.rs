//! 画面の設定（テーマ・言語・データのルート・記録の一覧の列の幅・新しい対局の始め方）。
//!
//! 画面は設定を `%APPDATA%\cardsim\settings.toml` に保存する（`APPDATA` が無ければ保存しない）。
//! 起動の引数（`--theme`・`--lang`・`--data-root`）は保存した値に重ねるだけで、書き戻さない。
//!
//! ファイルの読み書きは `cardsim_files::settings` が持つ。このモジュールは読んだ値の意味だけを見る。
//! 欄が1つ誤ってもファイル全体を捨てない。知らない欄・型の違う値・知らないテーマと言語は、ファイル名と欄の名前を含む英語の警告にして呼んだ側へ返す。
//! 文法の誤りは警告1つにして、全部を既定にする。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cardsim_files::settings::{SettingValue, SettingsContents};
use cardsim_loadout::FormatWord;
use cardsim_store::DeckId;

use crate::Locale;
use crate::new_game::{GameForm, NewGame, TurnOrder};
use crate::opponent::AgentKind;
use crate::theme::Theme;

/// 画面の設定。
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: Theme,
    pub lang: Locale,
    /// 利用者のデータディレクトリのルート。無ければ環境変数か既定を使う（[`crate::DataDirs`]）。
    pub data_root: Option<PathBuf>,
    /// 記録の一覧の列の幅。列の安定した名前から幅へ。
    ///
    /// アプリは列の名前の一覧を知らない。知らない名前と、列に当てられない幅は画面が捨てる。
    pub record_columns: BTreeMap<String, f32>,
    /// 記録の画面の絞り込みの欄を開いておくか。既定は開く。
    pub record_filter_open: bool,
    /// 前回の対局を始めたときの設定。
    ///
    /// 消えたデッキのIDが残ることがあるので、使う前に [`NewGame::forget_missing_decks`] に今のデッキの一覧を渡す。
    pub new_game: NewGame,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            lang: Locale::default(),
            data_root: None,
            record_columns: BTreeMap::new(),
            record_filter_open: true,
            new_game: NewGame::default(),
        }
    }
}

impl Settings {
    /// 設定のファイルの場所 `%APPDATA%\cardsim\settings.toml`。`APPDATA` が無ければ `None`。
    pub fn path() -> Option<PathBuf> {
        cardsim_files::dirs::settings_path()
    }

    /// `path` の設定を読む。
    /// ファイルが無ければ既定値。
    /// 警告は `cardsim: ` で始まる1行で返し、呼んだ側が示す。
    pub fn load(path: &Path) -> (Self, Vec<String>) {
        match cardsim_files::settings::read(path) {
            SettingsContents::Missing => (Self::default(), Vec::new()),
            SettingsContents::Table(table) => {
                let (settings, warnings) = from_table(path, table);
                let warnings = warnings
                    .into_iter()
                    .map(|warning| format!("cardsim: {warning}"))
                    .collect();
                (settings, warnings)
            }
            SettingsContents::Unreadable(message) => {
                (Self::default(), vec![format!("cardsim: {message}")])
            }
        }
    }

    /// `path` に書き出す。親のディレクトリが無ければ作る。
    ///
    /// 今のファイルがTOMLとして読めなければ書かずに誤りを返す。
    /// 読めないファイルは既定として読んでいるので、書くと利用者が手で書いた欄（`data_root` も）を既定で消すため。
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let SettingsContents::Unreadable(message) = cardsim_files::settings::read(path) {
            return Err(format!(
                "{message} (fix or remove the file before the settings are saved)"
            ));
        }
        cardsim_files::settings::write(path, &self.to_table())
    }

    /// 設定の表。列の幅は名前の昇順に並べる。
    ///
    /// テーマと言語は既定のままでも書く。`[records]` と `[new_game]` は既定のままなら書かない。
    /// 保存した設定を読み込んで再び保存しても内容は変わらない。
    fn to_table(&self) -> BTreeMap<String, SettingValue> {
        let mut table = BTreeMap::new();
        table.insert(
            "theme".to_string(),
            SettingValue::String(self.theme.code().to_string()),
        );
        table.insert(
            "lang".to_string(),
            SettingValue::String(self.lang.code().to_string()),
        );
        if let Some(root) = &self.data_root {
            table.insert(
                "data_root".to_string(),
                SettingValue::String(root.display().to_string()),
            );
        }
        if !self.record_columns.is_empty() || !self.record_filter_open {
            let mut records = BTreeMap::new();
            if !self.record_columns.is_empty() {
                let mut columns = BTreeMap::new();
                for (name, width) in &self.record_columns {
                    // 文字に合わせた幅は端数になる。利用者が開くファイルなので、画素の整数に丸めて書く。
                    columns.insert(name.clone(), SettingValue::Float(f64::from(width.round())));
                }
                records.insert("columns".to_string(), SettingValue::Table(columns));
            }
            // 既定（開く）のときは書かない。書いて読んで書くと、同じ文書になる。
            if !self.record_filter_open {
                records.insert("filter_open".to_string(), SettingValue::Boolean(false));
            }
            table.insert("records".to_string(), SettingValue::Table(records));
        }
        if self.new_game != NewGame::default() {
            table.insert(
                "new_game".to_string(),
                SettingValue::Table(new_game_table(&self.new_game)),
            );
        }
        table
    }
}

/// `[new_game]` の表。デッキなしの欄は書かない。
fn new_game_table(new_game: &NewGame) -> BTreeMap<String, SettingValue> {
    let mut table = BTreeMap::new();
    for (key, deck) in ["left_deck", "right_deck"].into_iter().zip(new_game.decks) {
        if let Some(deck) = deck {
            table.insert(key.to_string(), SettingValue::Integer(deck.raw()));
        }
    }
    for (key, word) in [
        ("form", new_game.form.name()),
        ("turn_order", new_game.turn_order.name()),
        ("agent", new_game.agent.name()),
        ("format", new_game.format.as_str()),
    ] {
        table.insert(key.to_string(), SettingValue::String(word.to_string()));
    }
    table
}

/// 読んだ表を設定にする。読めない欄は警告にして飛ばす。
fn from_table(path: &Path, table: BTreeMap<String, SettingValue>) -> (Settings, Vec<String>) {
    let mut settings = Settings::default();
    let mut warnings = Vec::new();
    for (key, value) in table {
        read_field(path, &key, value, &mut settings, &mut warnings);
    }
    (settings, warnings)
}

/// トップレベルの欄を1つ読む。読めない欄は警告にして飛ばす。
fn read_field(
    path: &Path,
    key: &str,
    value: SettingValue,
    settings: &mut Settings,
    warnings: &mut Vec<String>,
) {
    match key {
        "theme" => match value {
            SettingValue::String(text) => match Theme::parse(&text) {
                Some(theme) => settings.theme = theme,
                None => warn(path, warnings, "theme", &format!("unknown theme {text:?}")),
            },
            other => warn_type(path, warnings, "theme", "a string", &other),
        },
        "lang" => match value {
            SettingValue::String(text) => match Locale::parse(&text) {
                Some(lang) => settings.lang = lang,
                None => warn(path, warnings, "lang", &format!("unknown lang {text:?}")),
            },
            other => warn_type(path, warnings, "lang", "a string", &other),
        },
        "data_root" => match value {
            // 空の文字列は無いものとして読む（既定を使う）。
            SettingValue::String(text) => {
                settings.data_root = (!text.is_empty()).then(|| PathBuf::from(text));
            }
            other => warn_type(path, warnings, "data_root", "a string", &other),
        },
        "records" => match value {
            SettingValue::Table(records) => read_records(path, records, settings, warnings),
            other => warn_type(path, warnings, "records", "a table", &other),
        },
        "new_game" => match value {
            SettingValue::Table(table) => read_new_game(path, table, settings, warnings),
            other => warn_type(path, warnings, "new_game", "a table", &other),
        },
        other => warn(path, warnings, other, "unknown field"),
    }
}

/// `[new_game]` の表を読む。読めない欄はその欄だけを既定のままにする。
fn read_new_game(
    path: &Path,
    table: BTreeMap<String, SettingValue>,
    settings: &mut Settings,
    warnings: &mut Vec<String>,
) {
    let new_game = &mut settings.new_game;
    for (key, value) in table {
        let field = format!("new_game.{key}");
        match key.as_str() {
            "left_deck" => read_deck(path, warnings, &field, value, &mut new_game.decks[0]),
            "right_deck" => read_deck(path, warnings, &field, value, &mut new_game.decks[1]),
            "form" => read_word(
                path,
                warnings,
                &field,
                value,
                GameForm::parse,
                &mut new_game.form,
            ),
            "turn_order" => read_word(
                path,
                warnings,
                &field,
                value,
                TurnOrder::parse,
                &mut new_game.turn_order,
            ),
            "agent" => read_word(
                path,
                warnings,
                &field,
                value,
                AgentKind::parse,
                &mut new_game.agent,
            ),
            "format" => read_word(
                path,
                warnings,
                &field,
                value,
                parse_format_word,
                &mut new_game.format,
            ),
            _ => warn(path, warnings, &field, "unknown field"),
        }
    }
}

/// デッキのIDを読む。
fn read_deck(
    path: &Path,
    warnings: &mut Vec<String>,
    field: &str,
    value: SettingValue,
    deck: &mut Option<DeckId>,
) {
    match value {
        SettingValue::Integer(id) => *deck = Some(DeckId::new(id)),
        other => warn_type(path, warnings, field, "an integer", &other),
    }
}

/// 語の欄を読む。知らない語なら `target` を変えない。
fn read_word<T>(
    path: &Path,
    warnings: &mut Vec<String>,
    field: &str,
    value: SettingValue,
    parse: impl FnOnce(&str) -> Option<T>,
    target: &mut T,
) {
    match value {
        SettingValue::String(text) => match parse(&text) {
            Some(parsed) => *target = parsed,
            None => warn(path, warnings, field, &format!("unknown word {text:?}")),
        },
        other => warn_type(path, warnings, field, "a string", &other),
    }
}

/// 形式の語を読む。
fn parse_format_word(text: &str) -> Option<FormatWord> {
    [
        FormatWord::Rotation,
        FormatWord::Unlimited,
        FormatWord::Infinity,
    ]
    .into_iter()
    .find(|word| word.as_str() == text)
}

/// `[records]` の表を読む。読む欄は `columns` と `filter_open` で、ほかの欄は警告にする。
fn read_records(
    path: &Path,
    records: BTreeMap<String, SettingValue>,
    settings: &mut Settings,
    warnings: &mut Vec<String>,
) {
    for (key, value) in records {
        match key.as_str() {
            "columns" => read_record_columns(path, value, settings, warnings),
            "filter_open" => match value {
                SettingValue::Boolean(open) => settings.record_filter_open = open,
                other => warn_type(path, warnings, "records.filter_open", "a boolean", &other),
            },
            other => warn(path, warnings, &format!("records.{other}"), "unknown field"),
        }
    }
}

/// `[records]` の `columns` の表を読む。
fn read_record_columns(
    path: &Path,
    value: SettingValue,
    settings: &mut Settings,
    warnings: &mut Vec<String>,
) {
    let columns = match value {
        SettingValue::Table(columns) => columns,
        other => {
            warn_type(path, warnings, "records.columns", "a table", &other);
            return;
        }
    };
    for (name, width) in columns {
        let field = format!("records.columns.{name}");
        // 幅は浮動小数で書くが、整数も数として読む。
        let width = match width {
            SettingValue::Float(width) => width as f32,
            SettingValue::Integer(width) => width as f32,
            other => {
                warn_type(path, warnings, &field, "a number", &other);
                continue;
            }
        };
        settings.record_columns.insert(name, width);
    }
}

/// 警告を1行にする。`field` は `records.columns.name` のような欄の名前。
fn warn(path: &Path, warnings: &mut Vec<String>, field: &str, problem: &str) {
    warnings.push(format!("{}: {field}: {problem}", path.display()));
}

/// 型が違う値の警告。
fn warn_type(
    path: &Path,
    warnings: &mut Vec<String>,
    field: &str,
    wanted: &str,
    value: &SettingValue,
) {
    warn(
        path,
        warnings,
        field,
        &format!("expected {wanted}, got {}", value.type_name()),
    );
}
