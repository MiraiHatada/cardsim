//! `check` で報告対象から除く既知の構造差。
//!
//! 許可リスト（`FILE`）にカードIDと理由を1行ずつ記録し、ビルド時に埋め込む。
//! 意味が同じで文法だけでは解決できない構造差に限る。
//! パーサーの誤りは文法で直す。スクリプトの誤りの疑いは載せず、スクリプトを直す。

use cardsim_core::CardId;

/// 許可リストのファイル（リポジトリのルートから）。報告の文に出す。
pub(crate) const FILE: &str = "crates/parser/allowlist.txt";

pub(crate) struct Entry {
    pub id: CardId,
    pub reason: String,
}

pub(crate) struct Allowlist {
    entries: Vec<Entry>,
}

impl Allowlist {
    pub(crate) fn load() -> Result<Self, String> {
        parse(include_str!("../allowlist.txt"))
    }

    pub(crate) fn get(&self, id: CardId) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }
}

pub(crate) fn parse(text: &str) -> Result<Allowlist, String> {
    let mut entries: Vec<Entry> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((id, reason)) = line.split_once(char::is_whitespace) else {
            return Err(format!("line {number}: expected `<card id> <reason>`"));
        };
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(format!("line {number}: the reason is empty"));
        }
        if id.len() != 8 || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err(format!("line {number}: `{id}` is not an 8-digit card id"));
        }
        let id = CardId::new(
            id.parse()
                .map_err(|_| format!("line {number}: `{id}` is not a card id that fits in u32"))?,
        );
        if entries.iter().any(|entry| entry.id == id) {
            return Err(format!("line {number}: {id:?} is listed twice"));
        }
        entries.push(Entry {
            id,
            reason: reason.to_string(),
        });
    }
    Ok(Allowlist { entries })
}
