//! 公式サイトの効果文のタグの処理とフィンガープリント。
//!
//! 効果文は [`card_text`] が目録の [`CardText`] に変換する。
//! 色のタグは落とし、区切り線（`<hr>`）は段に、進化・超進化の囲み（`<ev>`・`<sev>`）は行の働く形に、選択肢（`<ridx=n>`）は行の番号にする。
//! 認識できないタグは `unknown_tags` が報告し、目録の文からは色のタグと同じく落とす。
//! 目録の型にサイトのタグを入れないため。
//! 印刷された性質を文面から読む処理は開発側に置き、スクリプトの照合に使う。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_data::{CardText, TextLine, TextScope, TextSection};

/// 構造のタグ。行の中に字のまま残ってはいけない。
const STRUCTURE_TAGS: [&str; 7] = [
    "<hr>", "<ev>", "</ev>", "<sev>", "</sev>", "<ridx=", "</ridx>",
];

/// 段の区切り。区切り線は必ず改行の直後に来る。
const SECTION_BREAK: &str = "\n<hr>";

/// 効果文を [`CardText`] にする。
/// [`markup`] で戻した記法が構造のタグだけを残した元と一致しない形（囲みが段をまたぐ、行の途中で開くなど）はエラーにする。
/// 型が表せない形を黙って変えない。
pub fn card_text(markup_text: &str) -> Result<CardText, String> {
    let shown = keep_structure_tags(markup_text);
    if shown.is_empty() {
        return Ok(CardText::default());
    }
    let mut sections = Vec::new();
    for part in shown.split(SECTION_BREAK) {
        let mut lines = Vec::new();
        let mut scope = TextScope::Always;
        for raw in part.split('\n') {
            let mut rest = raw;
            if scope == TextScope::Always {
                if let Some(after) = rest.strip_prefix("<ev>") {
                    scope = TextScope::Evolved;
                    rest = after;
                } else if let Some(after) = rest.strip_prefix("<sev>") {
                    scope = TextScope::SuperEvolved;
                    rest = after;
                }
            }
            let line_scope = scope;
            if let Some(close) = close_tag(scope)
                && let Some(before) = rest.strip_suffix(close)
            {
                rest = before;
                scope = TextScope::Always;
            }
            let mut option = None;
            if let Some(after) = rest.strip_prefix("<ridx=")
                && let Some((number, inner)) = after.split_once('>')
                && let Some(inner) = inner.strip_suffix("</ridx>")
                && let Ok(number) = number.parse::<u8>()
            {
                option = Some(number);
                rest = inner;
            }
            lines.push(TextLine {
                text: rest.to_string(),
                scope: line_scope,
                option,
            });
        }
        sections.push(TextSection { lines });
    }
    let text = CardText { sections };
    // 構造のタグが行に字のまま残るのは、行の途中にある形（型が表せない）。
    let stray = text
        .lines()
        .any(|line| STRUCTURE_TAGS.iter().any(|tag| line.text.contains(tag)));
    if stray || markup(&text) != shown {
        return Err(format!(
            "the text has a structure the card text cannot hold: {}",
            shown.replace('\n', "\\n")
        ));
    }
    Ok(text)
}

/// 構造のタグだけを残し、色のタグと未知のタグを外す。閉じないタグは `<` から末尾までを外す。
fn keep_structure_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after_less = &rest[start..];
        let Some(end) = after_less.find('>') else {
            return out;
        };
        let tag = &after_less[..=end];
        if STRUCTURE_TAGS.iter().any(|known| tag.starts_with(known)) {
            out.push_str(tag);
        }
        rest = &after_less[end + 1..];
    }
    out.push_str(rest);
    out
}

/// [`CardText`] を構造のタグだけの記法に戻す。開発側の照合（記法を読む道具）が使う。
pub fn markup(text: &CardText) -> String {
    text.sections
        .iter()
        .map(|section| {
            let lines = &section.lines;
            lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let mut out = String::new();
                    let opens = i == 0 || lines[i - 1].scope != line.scope;
                    let closes = i + 1 == lines.len() || lines[i + 1].scope != line.scope;
                    if opens && let Some(open) = open_tag(line.scope) {
                        out.push_str(open);
                    }
                    match line.option {
                        Some(n) => out.push_str(&format!("<ridx={n}>{}</ridx>", line.text)),
                        None => out.push_str(&line.text),
                    }
                    if closes && let Some(close) = close_tag(line.scope) {
                        out.push_str(close);
                    }
                    out
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join(SECTION_BREAK)
}

fn open_tag(scope: TextScope) -> Option<&'static str> {
    match scope {
        TextScope::Always => None,
        TextScope::Evolved => Some("<ev>"),
        TextScope::SuperEvolved => Some("<sev>"),
    }
}

fn close_tag(scope: TextScope) -> Option<&'static str> {
    match scope {
        TextScope::Always => None,
        TextScope::Evolved => Some("</ev>"),
        TextScope::SuperEvolved => Some("</sev>"),
    }
}

/// タグと空白を除いた文面の64ビットFNV-1aハッシュ。
/// スクリプトに記録した値と比較して公式文面の変更を検出する。
pub fn fingerprint(markup: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in strip_tags(markup).chars().filter(|c| !c.is_whitespace()) {
        let mut buf = [0u8; 4];
        for &b in c.encode_utf8(&mut buf).as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// 認識する効果文のタグ。
/// 属性値は `…` で表す。
/// `unknown_tags` は一覧に無いタグを報告する。
/// 色のタグは `card_text` が落とし、ほかは目録の型にする。
const KNOWN_TAGS: &[&str] = &[
    "<color=…>",
    "</color>",
    "<ev>",
    "</ev>",
    "<sev>",
    "</sev>",
    "<hr>",
    "<ridx=…>",
    "</ridx>",
];

/// `s` にある未知のタグを出現順に重複なく返す。
/// 閉じないタグは `<` から末尾までをタグとして報告する。
/// カードの処理はスクリプトで定義するため、未知の記法があっても読み込みは続ける。
pub fn unknown_tags(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        let after_less = &rest[start..];
        let (tag, next) = match after_less.find('>') {
            Some(end) => (&after_less[..=end], &after_less[end + 1..]),
            None => (after_less, ""),
        };
        if !is_known_tag(tag) && !out.iter().any(|known| known == tag) {
            out.push(tag.to_string());
        }
        rest = next;
    }
    out
}

fn is_known_tag(tag: &str) -> bool {
    if !tag.ends_with('>') {
        return false;
    }
    // 変わるのは属性の値だけ。読み手が知る必要があるのはタグの名前。
    let without_value = match tag.split_once('=') {
        Some((head, _)) => format!("{head}=…>"),
        None => tag.to_string(),
    };
    KNOWN_TAGS.contains(&without_value.as_str())
}

/// `<…>` の記法のタグをすべて外す。
pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `<color=…>` と `</color>` のタグだけを外す。
pub fn strip_color_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after_less = &rest[start..];
        if let Some(end) = after_less.find('>') {
            let tag = &after_less[..=end];
            if !(tag.starts_with("<color") || tag == "</color>") {
                out.push_str(tag);
            }
            rest = &after_less[end + 1..];
        } else {
            out.push_str(after_less);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}
