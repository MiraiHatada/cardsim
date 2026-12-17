//! 組み込みのデッキのアーキタイプの確定枠。
//!
//! `[形式の語 弾.リビジョン]` の行で区切り、続く行に `キー カードID:枚数 …` の形で確定枠を書く。
//! `#` で始まる行と空行は読み飛ばす。
//! 確定枠は形式の語と弾が一致する区切りから引き継ぐ。型ごとに指定リビジョン以下で最も新しい行を使う。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::CardId;

use crate::{BuiltinArchetypes, DeckList, Environment, FormatWord};

const CORE_SLOTS: &str = include_str!("../core_slots.txt");

/// 形式の語と環境が共通する確定枠の行をまとめた区切り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSlotSection {
    pub word: FormatWord,
    pub environment: Environment,
    pub slots: Vec<CoreSlot>,
}

/// 型のキーと確定枠の組。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSlot {
    pub key: String,
    pub cards: Vec<CoreSlotCard>,
}

/// 確定枠のカードと枚数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreSlotCard {
    pub card: CardId,
    /// 同じカードを入れる最低枚数（1〜3枚）。
    pub count: u8,
}

/// 型の候補。型のキーと確定枠との一致枚数・合計枚数を持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSlotCandidate {
    pub key: String,
    /// カードごとに `min(デッキの枚数, 確定枠の枚数)` を足した枚数。
    pub matched: u64,
    /// 確定枠の枚数の合計。
    pub total: u64,
}

/// 確定枠の表。区切りの記述順に並ぶ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreSlots {
    sections: Vec<CoreSlotSection>,
}

/// 埋め込んだ表を読む。不正な行があればパニックする。
pub fn core_slots() -> CoreSlots {
    CoreSlots::parse(CORE_SLOTS, &crate::archetypes()).unwrap_or_else(|error| panic!("{error}"))
}

impl CoreSlots {
    /// 確定枠の表を読む。`builtins` に無いキーなど、不正な行はファイル名と行番号つきのエラーを返す。
    pub fn parse(text: &str, builtins: &BuiltinArchetypes) -> Result<Self, String> {
        let mut sections: Vec<CoreSlotSection> = Vec::new();
        let mut current: Option<usize> = None;
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                let inner = line
                    .strip_prefix('[')
                    .and_then(|rest| rest.strip_suffix(']'))
                    .ok_or_else(|| {
                        format!("core_slots.txt line {number}: malformed header `{line}`")
                    })?
                    .trim();
                let mut fields = inner.split_whitespace();
                let word_word = fields.next().ok_or_else(|| {
                    format!(
                        "core_slots.txt line {number}: a header needs a format word and an environment"
                    )
                })?;
                let environment_word = fields.next().ok_or_else(|| {
                    format!(
                        "core_slots.txt line {number}: a header needs a format word and an environment"
                    )
                })?;
                if fields.next().is_some() {
                    return Err(format!(
                        "core_slots.txt line {number}: a header has extra fields `{line}`"
                    ));
                }
                let word = parse_format_word(word_word).ok_or_else(|| {
                    format!("core_slots.txt line {number}: unknown format word `{word_word}`")
                })?;
                let environment = parse_environment(environment_word).ok_or_else(|| {
                    format!(
                        "core_slots.txt line {number}: unreadable environment `{environment_word}`"
                    )
                })?;
                if sections
                    .iter()
                    .any(|section| section.word == word && section.environment == environment)
                {
                    return Err(format!(
                        "core_slots.txt line {number}: the header for `{word_word} {environment_word}` appears twice"
                    ));
                }
                sections.push(CoreSlotSection {
                    word,
                    environment,
                    slots: Vec::new(),
                });
                current = Some(sections.len() - 1);
                continue;
            }
            let Some(section_index) = current else {
                return Err(format!(
                    "core_slots.txt line {number}: a slot row comes before the first header"
                ));
            };
            let section = &mut sections[section_index];
            let mut fields = line.split_whitespace();
            let key = fields.next().unwrap_or_default();
            if builtins.get(key).is_none() {
                return Err(format!(
                    "core_slots.txt line {number}: key `{key}` is not in the archetype list"
                ));
            }
            if section.slots.iter().any(|slot| slot.key == key) {
                return Err(format!(
                    "core_slots.txt line {number}: key `{key}` appears twice in the same header"
                ));
            }
            let mut cards: Vec<CoreSlotCard> = Vec::new();
            for field in fields {
                let card = parse_card_field(field)
                    .map_err(|message| format!("core_slots.txt line {number}: {message}"))?;
                if cards.iter().any(|existing| existing.card == card.card) {
                    return Err(format!(
                        "core_slots.txt line {number}: card {} appears twice in the row",
                        card.card.raw()
                    ));
                }
                cards.push(card);
            }
            if cards.is_empty() {
                return Err(format!(
                    "core_slots.txt line {number}: key `{key}` has no core slots"
                ));
            }
            section.slots.push(CoreSlot {
                key: key.to_string(),
                cards,
            });
        }
        Ok(Self { sections })
    }

    /// 表の区切りを記述順に返す。
    pub fn sections(&self) -> &[CoreSlotSection] {
        &self.sections
    }

    /// デッキと同じクラスの型を、指定した形式の語と環境の確定枠に照らして候補に挙げる。
    ///
    /// 確定枠を満たす割合が3分の1未満の型は除く。
    /// 割合の高い順、同率なら確定枠の合計枚数が多い順、それも同じなら `builtins` の記述順に並べる。
    pub fn candidates(
        &self,
        builtins: &BuiltinArchetypes,
        deck: &DeckList,
        word: FormatWord,
        environment: Environment,
    ) -> Vec<CoreSlotCandidate> {
        let mut out = Vec::new();
        for archetype in builtins.entries() {
            if archetype.class != deck.class() {
                continue;
            }
            let Some(slot) = self.best_slot(&archetype.key, word, environment) else {
                continue;
            };
            let total: u64 = slot.cards.iter().map(|card| u64::from(card.count)).sum();
            let mut matched = 0u64;
            for card in &slot.cards {
                let deck_count = deck
                    .entries()
                    .find(|(id, _)| *id == card.card)
                    .map(|(_, count)| count)
                    .unwrap_or(0);
                matched += deck_count.min(u64::from(card.count));
            }
            if matched * 3 < total {
                continue;
            }
            out.push(CoreSlotCandidate {
                key: archetype.key.clone(),
                matched,
                total,
            });
        }
        out.sort_by(|a, b| {
            let left = u128::from(a.matched) * u128::from(b.total);
            let right = u128::from(b.matched) * u128::from(a.total);
            right.cmp(&left).then_with(|| b.total.cmp(&a.total))
        });
        out
    }

    /// 形式の語と弾が一致する `key` の行のうち、指定リビジョン以下で最も新しい行。
    fn best_slot(
        &self,
        key: &str,
        word: FormatWord,
        environment: Environment,
    ) -> Option<&CoreSlot> {
        let mut best: Option<(u8, &CoreSlot)> = None;
        for section in &self.sections {
            if section.word != word || section.environment.card_set != environment.card_set {
                continue;
            }
            if section.environment.revision > environment.revision {
                continue;
            }
            let Some(slot) = section.slots.iter().find(|slot| slot.key == key) else {
                continue;
            };
            if best.is_none_or(|(revision, _)| section.environment.revision > revision) {
                best = Some((section.environment.revision, slot));
            }
        }
        best.map(|(_, slot)| slot)
    }
}

fn parse_format_word(word: &str) -> Option<FormatWord> {
    match word {
        "rotation" => Some(FormatWord::Rotation),
        "unlimited" => Some(FormatWord::Unlimited),
        "infinity" => Some(FormatWord::Infinity),
        _ => None,
    }
}

fn parse_environment(text: &str) -> Option<Environment> {
    let (set, revision) = text.split_once('.')?;
    if set.is_empty() || revision.is_empty() || revision.contains('.') {
        return None;
    }
    let set = set.parse::<u8>().ok()?;
    let revision = revision.parse::<u8>().ok()?;
    Environment::try_new(set, revision)
}

fn parse_card_field(field: &str) -> Result<CoreSlotCard, String> {
    let (id_text, count_text) = field
        .split_once(':')
        .ok_or_else(|| format!("card field `{field}` has no `:`"))?;
    if count_text.contains(':') {
        return Err(format!("card field `{field}` has more than one `:`"));
    }
    let id = id_text
        .parse::<u32>()
        .map_err(|_| format!("card ID `{id_text}` is not a number"))?;
    let count = count_text
        .parse::<u8>()
        .map_err(|_| format!("count `{count_text}` is not 1 to 3"))?;
    if !(1..=3).contains(&count) {
        return Err(format!("count `{count_text}` is not 1 to 3"));
    }
    Ok(CoreSlotCard {
        card: CardId::new(id),
        count,
    })
}
