//! 目録の検索。条件は省け、与えた条件はANDで重ねる。

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

use cardsim_core::{CardDb, CardId, CardKind, CardSet, Class, Keywords, Rarity, Tribes};

use crate::{CardCatalog, CardMeta, CardText};

/// カードの検索の条件。省いた条件は絞らない。
///
/// 与えた条件はANDで重ねる。名前と文面は部分一致で、英字の大文字と小文字だけを同一視する。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardQuery {
    /// カード名とスタイル名のどれかに含まれる。
    pub name: Option<String>,
    /// 本体の文面と進化後の文面のどちらかに含まれる。行をまたぐ語は当たらない。
    pub text: Option<String>,
    /// カード名、スタイル名、本体の文面、進化後の文面のいずれかに含まれる語。
    /// `name` と `text` はそれぞれ別の条件で、与えれば両方を満たすものに絞る。
    pub name_or_text: Option<String>,
    /// クラス。空なら絞らない。与えたクラスのどれか。
    pub classes: Vec<Class>,
    /// コストの下限。この値を含む。
    pub min_cost: Option<u8>,
    /// コストの上限。この値を含む。
    pub max_cost: Option<u8>,
    /// カードの種類。空なら絞らない。与えた種類のどれか。
    pub kinds: Vec<CardKind>,
    /// タイプ。`Tribes::NONE` なら絞らない。与えたタイプのどれかを持つ。
    pub tribes: Tribes,
    /// キーワード。`Keywords::NONE` なら絞らない。与えたキーワードをすべて持つ。
    pub keywords: Keywords,
    /// レアリティ。空なら絞らない。与えたレアリティのどれか。
    pub rarities: Vec<Rarity>,
    /// 弾。空なら絞らない。与えた弾のどれかで印刷された（再録を含む）。
    pub card_sets: Vec<CardSet>,
    /// 遊ぶ環境で使えるカードの集合。`None` なら絞らない。
    pub legal: Option<BTreeSet<CardId>>,
}

impl CardCatalog {
    /// `query` に適合するカード定義のIDを返す。
    ///
    /// トークンは返さない。スタイル違いは元のカードとして1回だけ返す。
    /// 並びはコストの昇順、同じならカードIDの昇順。
    /// `CardDb` に無いカードは、コスト・種類・タイプ・キーワード・クラスのどれかを与えたときは返さない。
    /// コストを持たないので、コストのあるカードの後ろに置く。
    pub fn search(&self, db: &CardDb, query: &CardQuery) -> Vec<CardId> {
        let mut found: Vec<(Option<u8>, CardId)> = self
            .cards
            .values()
            .filter(|meta| !meta.is_token)
            .filter(|meta| self.matches(db, meta, query))
            .map(|meta| {
                let cost = db.contains(meta.def.id).then(|| db.get(meta.def.id).cost);
                (cost, meta.def.id)
            })
            .collect();
        found.sort_by(|(cost, id), (other_cost, other_id)| {
            compare_cost(*cost, *other_cost).then(id.cmp(other_id))
        });
        found.into_iter().map(|(_, id)| id).collect()
    }

    /// `meta` が `query` に適合するか。
    fn matches(&self, db: &CardDb, meta: &CardMeta, query: &CardQuery) -> bool {
        if let Some(name) = &query.name
            && !name_matches(meta, name)
        {
            return false;
        }
        if let Some(text) = &query.text
            && !body_matches(meta, text)
        {
            return false;
        }
        if let Some(word) = &query.name_or_text
            && !name_matches(meta, word)
            && !body_matches(meta, word)
        {
            return false;
        }
        let reads_definition = !query.classes.is_empty()
            || query.min_cost.is_some()
            || query.max_cost.is_some()
            || !query.kinds.is_empty()
            || query.tribes != Tribes::NONE
            || query.keywords != Keywords::NONE;
        let def = db.contains(meta.def.id).then(|| db.get(meta.def.id));
        if reads_definition && def.is_none() {
            return false;
        }
        if let Some(def) = def {
            if !query.classes.is_empty() && !query.classes.contains(&def.class) {
                return false;
            }
            if query.min_cost.is_some_and(|min| def.cost < min) {
                return false;
            }
            if query.max_cost.is_some_and(|max| def.cost > max) {
                return false;
            }
            if !query.kinds.is_empty() && !query.kinds.contains(&def.kind) {
                return false;
            }
            if !def.tribes.matches(query.tribes) {
                return false;
            }
            if !def.marks().contains(query.keywords) {
                return false;
            }
        }
        if !query.rarities.is_empty()
            && !self
                .rarity(meta.def.id)
                .is_some_and(|rarity| query.rarities.contains(&rarity))
        {
            return false;
        }
        if !query.card_sets.is_empty()
            && !query
                .card_sets
                .iter()
                .any(|&set| self.is_printed_in(meta.def.id, set.card_set_id()))
        {
            return false;
        }
        if let Some(legal) = &query.legal {
            if !legal.contains(&meta.def.id) {
                return false;
            }
        }
        true
    }
}

/// コストの並び。`None` はコストのあるカードの後ろ。
fn compare_cost(cost: Option<u8>, other: Option<u8>) -> Ordering {
    match (cost, other) {
        (Some(cost), Some(other)) => cost.cmp(&other),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// カード名かスタイル名に `needle` が含まれるか。
fn name_matches(meta: &CardMeta, needle: &str) -> bool {
    contains_ignoring_ascii_case(&meta.def.name, needle)
        || meta
            .styles
            .iter()
            .any(|style| contains_ignoring_ascii_case(&style.name, needle))
}

/// 本体か進化後の文面に `needle` が含まれるか。
fn body_matches(meta: &CardMeta, needle: &str) -> bool {
    text_matches(&meta.text, needle)
        || meta
            .evo_text
            .as_ref()
            .is_some_and(|evo| text_matches(evo, needle))
}

/// `text` の行のどれかに `needle` が含まれるか。行をまたぐ語は当たらない。
fn text_matches(text: &CardText, needle: &str) -> bool {
    text.lines()
        .any(|line| contains_ignoring_ascii_case(&line.text, needle))
}

/// `needle` が `haystack` に含まれるか。英字の大文字と小文字だけを同一視する。
pub fn contains_ignoring_ascii_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack.char_indices().any(|(start, _)| {
        let mut chars = haystack[start..].chars();
        needle.chars().all(|expected| {
            chars
                .next()
                .is_some_and(|c| c.eq_ignore_ascii_case(&expected))
        })
    })
}
