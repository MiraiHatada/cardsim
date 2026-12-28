//! カードの文面の型。サイトの記法を持たず、区切り線で分けた段と、その中の行で持つ。
//!
//! 行は、いつ働く能力か（いつも・進化後・超進化後）と、【モード】などの選択肢の番号を持つ。
//! 取得の側がサイトの記法をこの型に変換する。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// カードの文面。区切り線で分けた段の並び。文面が無ければ段も無い。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardText {
    pub sections: Vec<TextSection>,
}

/// 区切り線の間の段。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextSection {
    pub lines: Vec<TextLine>,
}

/// 文面の1行。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextLine {
    pub text: String,
    /// この行の能力が働く形。
    pub scope: TextScope,
    /// 選択肢の行なら、その番号（0から）。
    pub option: Option<u8>,
}

/// 行の能力が働く形。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextScope {
    /// 形を問わない。
    #[default]
    Always,
    /// 進化時・進化後の能力。
    Evolved,
    /// 超進化時・超進化後の能力。
    SuperEvolved,
}

impl CardText {
    /// 1段の文面。行は改行で分ける。印の無い文（テストや自作のカード）に使う。
    pub fn plain_lines(text: &str) -> Self {
        if text.is_empty() {
            return Self::default();
        }
        Self {
            sections: vec![TextSection {
                lines: text
                    .split('\n')
                    .map(|line| TextLine {
                        text: line.to_string(),
                        ..TextLine::default()
                    })
                    .collect(),
            }],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// すべての行。段の順、段の中は行の順。
    pub fn lines(&self) -> impl Iterator<Item = &TextLine> {
        self.sections
            .iter()
            .flat_map(|section| section.lines.iter())
    }

    /// 画面に出す文。行は改行で、段の間は空の行で区切る。
    pub fn display(&self) -> String {
        self.sections
            .iter()
            .map(|section| {
                section
                    .lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// いちばん外側の「」で囲まれた文。出る順に、括弧を除いて返す。内側の「」は外側の文に含む。
    /// 同じ段の中で括弧が閉じない文は除く。
    pub fn quotations(&self) -> Vec<String> {
        let mut out = Vec::new();
        for section in &self.sections {
            let mut depth = 0usize;
            let mut quote = String::new();
            for (index, line) in section.lines.iter().enumerate() {
                if index > 0 && depth > 0 {
                    quote.push('\n');
                }
                for c in line.text.chars() {
                    match c {
                        '「' => {
                            if depth > 0 {
                                quote.push(c);
                            }
                            depth += 1;
                        }
                        '」' if depth == 1 => {
                            depth = 0;
                            out.push(core::mem::take(&mut quote));
                        }
                        '」' if depth > 1 => {
                            depth -= 1;
                            quote.push(c);
                        }
                        _ if depth > 0 => quote.push(c),
                        _ => {}
                    }
                }
            }
        }
        out
    }

    /// 【モード】の選択肢「（1）…」「（2）…」の文面。番号の順に続くものを並べ、無ければ空。
    ///
    /// 【進化時】が別の選択肢を持つカードでは、`evolving` ならそちらを返す。
    /// 「【ファンファーレ】と同じ能力が働く。」のように1組しか無ければ、どちらでもその組を返す。
    pub fn mode_options(&self, evolving: bool) -> Vec<String> {
        let mut groups: Vec<(bool, Vec<String>)> = Vec::new();
        for line in self.lines() {
            let text = line.text.trim();
            if let Some(rest) = text.strip_prefix("（1）") {
                let evolved = line.scope != TextScope::Always;
                groups.push((evolved, vec![rest.to_string()]));
            } else if let Some((_, options)) = groups.last_mut() {
                let next = char::from_digit(options.len() as u32 + 1, 10).unwrap_or('?');
                if let Some(rest) = text.strip_prefix(format!("（{next}）").as_str()) {
                    options.push(rest.to_string());
                }
            }
        }
        if groups.is_empty() {
            return Vec::new();
        }
        let wanted = groups.iter().position(|&(evolved, _)| evolved == evolving);
        groups.swap_remove(wanted.unwrap_or(0)).1
    }
}
