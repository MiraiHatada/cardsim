//! デッキ一覧の要約と絞り込み。
//!
//! 要約は1回の読み取りでまとめて作る。戦績は含めない。詳細欄では [`deck_win_rate_condition`](crate::deck_win_rate_condition) で集計条件を指定する。

use std::cmp::Reverse;
use std::collections::BTreeMap;

use cardsim_core::{CardDb, Class};
use cardsim_data::contains_ignoring_ascii_case;
use cardsim_deckcheck::play_format_of;
use cardsim_loadout::{Format, FormatWord};
use cardsim_store::{DeckId, LocalTime, StoredDeck, UserStore};

use crate::archetype::{
    ArchetypeTag, ArchetypeVariant, BuiltinArchetypes, deck_archetype_view, infos_by_id,
    list_archetypes_read,
};
use crate::cards::Cards;
use crate::deck_view::DeckJudgment;

/// 一覧の1行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckSummary {
    pub id: DeckId,
    /// 名前。空なら名前を付けていない。
    pub name: String,
    pub class: Class,
    /// 判定に使った形式。形式の語は保存時のまま、環境と制限は最新。
    pub format: Format,
    /// 枚数。
    pub cards: usize,
    pub judgment: DeckJudgment,
    /// 最新の版の型。
    pub archetype: Option<ArchetypeTag>,
    /// 型の細分。
    pub variant: Option<ArchetypeVariant>,
    /// タグ。文字列の昇順。
    pub tags: Vec<String>,
    /// 最新の版を保存した時刻。
    pub saved_at: LocalTime,
    /// [`Self::saved_at`] のUNIX時刻（秒）。
    pub saved_at_seconds: i64,
}

/// ごみ箱に無いデッキの要約を、保存時刻の新しい順に返す。同じ時刻ならIDの大きい順。
///
/// デッキごとに保存時の形式の語に対応する最新の形式で判定する。
/// `cards` の環境が最新でなければ、最新の環境の `CardDb` を一度だけ作る。
pub fn deck_summaries(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
    cards: &Cards,
) -> Result<Vec<DeckSummary>, String> {
    let read = store.read()?;
    let decks = read.list_decks()?;
    let infos = infos_by_id(&list_archetypes_read(&read, builtins)?);
    let formats: Vec<Format> = decks
        .iter()
        .map(|deck| play_format_of(deck.file.format(), cards.table()))
        .collect();
    // 最新の環境は形式の語によらないので、全デッキで `CardDb` を共有できる。
    let rebuilt: Option<CardDb> = match formats.first() {
        Some(format) => {
            cards
                .data_for(Format::rotation(format.environment))
                .map_err(|error| error.to_string())?
                .0
        }
        None => None,
    };
    let db = rebuilt.as_ref().unwrap_or_else(|| cards.db());
    let mut summaries = decks
        .into_iter()
        .zip(formats)
        .map(|(deck, format)| {
            let view = cards.view_in(db, format, deck.name(), &deck.file.deck_list());
            let (archetype, variant) = match deck.archetype {
                Some(chosen) => {
                    let (tag, variant) = deck_archetype_view(chosen, &infos)?;
                    (Some(tag), variant)
                }
                None => (None, None),
            };
            let StoredDeck {
                id,
                file,
                tags,
                saved_at,
                ..
            } = deck;
            Ok(DeckSummary {
                id,
                name: view.name,
                class: file.class(),
                format,
                cards: view.cards,
                judgment: view.judgment,
                archetype,
                variant,
                tags,
                saved_at: read.local_time(saved_at)?,
                saved_at_seconds: saved_at,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    summaries.sort_by_key(|deck| Reverse((deck.saved_at_seconds, deck.id)));
    Ok(summaries)
}

/// 一覧の絞り込み条件。すべての条件を満たすデッキを残す。形式とクラスはそれぞれ選んだどれかに該当すればよい。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeckFilter {
    /// 名前かタグに含まれる語。空白だけなら絞らない。
    pub word: String,
    /// 形式の語。空なら絞らない。
    pub formats: Vec<FormatWord>,
    /// クラス。空なら絞らない。
    pub classes: Vec<Class>,
    /// タグ。`None` なら絞らない。
    pub tag: Option<String>,
}

impl DeckFilter {
    /// `deck` が全部の条件に適合するか。
    pub fn matches(&self, deck: &DeckSummary) -> bool {
        let word = self.word.trim();
        (word.is_empty()
            || contains_ignoring_ascii_case(&deck.name, word)
            || deck
                .tags
                .iter()
                .any(|tag| contains_ignoring_ascii_case(tag, word)))
            && (self.formats.is_empty() || self.formats.contains(&deck.format.kind.word()))
            && (self.classes.is_empty() || self.classes.contains(&deck.class))
            && self
                .tag
                .as_ref()
                .is_none_or(|wanted| deck.tags.contains(wanted))
    }
}

/// 絞り込みの欄に出すタグと、そのタグを持つデッキの数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckTagCount {
    pub tag: String,
    pub decks: usize,
}

/// 絞り込む前の一覧のタグの選択肢。デッキの多い順、同じならタグの昇順。
pub fn deck_tag_choices(decks: &[DeckSummary]) -> Vec<DeckTagCount> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tag in decks.iter().flat_map(|deck| &deck.tags) {
        *counts.entry(tag).or_default() += 1;
    }
    let mut choices: Vec<DeckTagCount> = counts
        .into_iter()
        .map(|(tag, decks)| DeckTagCount {
            tag: tag.to_string(),
            decks,
        })
        .collect();
    // 安定ソートなので、件数が同じタグは元の名前順に並ぶ。
    choices.sort_by_key(|choice| Reverse(choice.decks));
    choices
}
