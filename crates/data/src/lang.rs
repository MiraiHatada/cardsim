//! 取得物（公式のデータ）の言語。
//!
//! 公式がどの言語で何と書いたかは data の概念。
//! サイトに送る値と応答の印はサイトの形なので、この型に持たせず fetch の関数にする。
//! 説明に使う名前とディレクトリ名の接尾辞も fetch が持つ。

/// 取得物の言語。既定は日本語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataLang {
    #[default]
    Ja,
    En,
}

impl DataLang {
    /// すべての取得物の言語。
    pub const ALL: [DataLang; 2] = [DataLang::Ja, DataLang::En];
}
