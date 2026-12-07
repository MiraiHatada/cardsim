//! 画面の設定（テーマと言語）と、利用者のデータディレクトリの読み書き。
//!
//! 画面は設定を `%APPDATA%\cardsim\settings.txt` に保存する（`APPDATA` が無ければ保存しない）。
//! 起動の引数（`--theme`・`--lang`・`--data-root`）は保存した値に重ねるだけで、書き戻さない。
//!
//! 形式は1行1項目の `key=value`。
//! 外部のクレートは使わない。
//! 知らない項目・値の行は、ファイル名と行番号を含む英語の警告にして呼んだ側へ返す。

use std::path::{Path, PathBuf};

use crate::Locale;
use crate::theme::Theme;

/// 画面の設定。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub theme: Theme,
    pub lang: Locale,
    /// 利用者のデータディレクトリのルート。無ければ環境変数か既定を使う（[`crate::DataDirs`]）。
    pub data_root: Option<PathBuf>,
}

impl Settings {
    /// 設定のファイルの場所 `%APPDATA%\cardsim\settings.txt`。`APPDATA` が無ければ `None`。
    pub fn path() -> Option<PathBuf> {
        cardsim_files::dirs::settings_path()
    }

    /// `key=value` の1行1項目を読む。読めない行は警告にして読み飛ばす。
    pub fn parse(path: &Path, text: &str) -> (Self, Vec<String>) {
        let mut settings = Self::default();
        let mut warnings = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warnings.push(format!(
                    "{}:{line_number}: expected key=value, got {line:?}",
                    path.display()
                ));
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "theme" => match Theme::parse(value) {
                    Some(theme) => settings.theme = theme,
                    None => warnings.push(format!(
                        "{}:{line_number}: unknown theme {value:?}",
                        path.display()
                    )),
                },
                "lang" => match Locale::parse(value) {
                    Some(lang) => settings.lang = lang,
                    None => warnings.push(format!(
                        "{}:{line_number}: unknown lang {value:?}",
                        path.display()
                    )),
                },
                "data_root" => {
                    settings.data_root = cardsim_files::dirs::data_root_value(value);
                }
                other => warnings.push(format!(
                    "{}:{line_number}: unknown key {other:?}",
                    path.display()
                )),
            }
        }
        (settings, warnings)
    }

    /// `path` の設定を読む。
    /// ファイルが無ければ既定値。
    /// 警告は `cardsim: ` で始まる1行で返し、呼んだ側が示す。
    pub fn load(path: &Path) -> (Self, Vec<String>) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), Vec::new());
            }
            Err(error) => {
                return (
                    Self::default(),
                    vec![format!(
                        "cardsim: cannot read the settings {}: {error}",
                        path.display()
                    )],
                );
            }
        };
        let (settings, warnings) = Self::parse(path, &text);
        let warnings = warnings
            .into_iter()
            .map(|warning| format!("cardsim: {warning}"))
            .collect();
        (settings, warnings)
    }

    /// `path` に書き出す。親のディレクトリが無ければ作る。
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        let text = format!("theme={}\nlang={}\n", self.theme.code(), self.lang.code());
        let text = match &self.data_root {
            Some(root) => format!("{text}data_root={}\n", root.display()),
            None => text,
        };
        std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
    }
}
