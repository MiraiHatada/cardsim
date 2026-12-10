//! 画面の明暗のテーマ。
//!
//! 色の値は `crates/gui-parts` が持つ。このクレートは設定としてのテーマだけを持つ。

/// 画面のテーマ。既定は明。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 2] = [Theme::Light, Theme::Dark];

    /// 設定ファイルと起動の引数に書く値。
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }

    /// 設定ファイルに書く値。
    pub fn code(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
}
