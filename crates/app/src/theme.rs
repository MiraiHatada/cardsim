//! 画面のテーマ。
//!
//! 色の値は `crates/gui-parts` が持つ。このクレートは設定としてのテーマだけを持つ。

/// 画面のテーマ。配色名は GitHub の表記のまま使う。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    GitHubDark,
    GitHubDarkDimmed,
    GitHubLight,
}

impl Theme {
    /// メニューに並べる順。
    pub const ALL: [Theme; 3] = [
        Theme::GitHubDark,
        Theme::GitHubDarkDimmed,
        Theme::GitHubLight,
    ];

    /// 設定ファイルと起動の引数に書く値。
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.code() == text)
    }

    /// 設定ファイルに書く値。
    pub fn code(self) -> &'static str {
        match self {
            Theme::GitHubDark => "github-dark",
            Theme::GitHubDarkDimmed => "github-dark-dimmed",
            Theme::GitHubLight => "github-light",
        }
    }

    /// メニューに表示する名前。言語によらず同じ表記を使う。
    pub fn name(self) -> &'static str {
        match self {
            Theme::GitHubDark => "GitHub Dark",
            Theme::GitHubDarkDimmed => "GitHub Dark Dimmed",
            Theme::GitHubLight => "GitHub Light",
        }
    }

    /// 地が暗いテーマか。
    pub fn is_dark(self) -> bool {
        match self {
            Theme::GitHubDark | Theme::GitHubDarkDimmed => true,
            Theme::GitHubLight => false,
        }
    }
}
