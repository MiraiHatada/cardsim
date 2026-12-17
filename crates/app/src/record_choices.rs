//! 記録の「詳細」で選ぶ欄の選択肢。
//!
//! 画面はここが返したものを並べるだけにする。どの記録にも当たっていないプレイヤーは出さない。
//! デッキの版は、デッキごとに番号の新しい順。

use std::collections::{BTreeMap, BTreeSet};

use cardsim_store::{
    ArchetypeId, DeckId, DeckVersionId, PlayerId, RecordId, StoreRead, UserStore, VariantId,
};

use crate::archetype::{
    ArchetypeAttribute, ArchetypeInfo, ArchetypeRef, BuiltinArchetypes, list_archetypes,
    list_archetypes_read,
};
use crate::{ArchetypeVariant, Class, RecordLibrary, RecordSummary, bulk_summary};

/// 選ぶ欄の選択肢。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordChoices {
    /// 「自分」と、一覧の記録のどれかの席に当たっているプレイヤー（名前の昇順）。
    pub players: Vec<PlayerChoice>,
    /// 先攻・後攻の順に、席のクラスに合うデッキ。
    pub seats: [SeatChoices; 2],
    /// 一覧の記録に付いているタグ（付いている記録の多い順、同じなら文字列の昇順）。
    /// 選んだ記録に付いているタグは除く。
    pub tags: Vec<String>,
}

impl RecordChoices {
    /// 席のデッキの選択肢。
    pub fn deck_choices(&self, seat: usize) -> &[DeckChoice] {
        &self.seats[seat].decks
    }

    /// `id` のデッキ。どちらかの席の選択肢にあれば返す。
    pub fn deck(&self, id: DeckId) -> Option<&DeckChoice> {
        self.seats
            .iter()
            .flat_map(|seat| &seat.decks)
            .find(|deck| deck.id == id)
    }
}

/// 席のクラスに合うデッキの選択肢。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatChoices {
    pub decks: Vec<DeckChoice>,
    /// 席のクラスに合うアーキタイプの候補。
    pub archetypes: Vec<ArchetypeCandidate>,
}

/// 席に付けるアーキタイプの候補。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchetypeCandidate {
    pub target: ArchetypeRef,
    pub name: String,
    pub class: Class,
    pub attributes: Vec<ArchetypeAttribute>,
    pub builtin: bool,
    /// このアーキタイプの細分の候補。
    pub variants: Vec<ArchetypeVariant>,
}

/// プレイヤーの選択肢。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerChoice {
    pub id: PlayerId,
    /// 名前。「自分」の行は `None`（画面は「自分」と出す）。
    pub name: Option<String>,
}

/// デッキの選択肢。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckChoice {
    pub id: DeckId,
    pub name: String,
    pub class: Class,
    /// 版の選択肢。番号の新しい順。
    pub versions: Vec<DeckVersionChoice>,
}

impl DeckChoice {
    /// デッキを選んだときに結ぶ版。最新の版。
    pub fn latest(&self) -> Option<DeckVersionId> {
        self.versions.first().map(|version| version.id)
    }
}

/// デッキの版の選択肢。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckVersionChoice {
    pub id: DeckVersionId,
    pub number: u32,
}

/// 選んだ記録に出す選択肢を読む。
///
/// `selected` の記録が一覧に無ければ、デッキもタグも全部を出す。
pub fn record_choices(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
    library: &RecordLibrary,
    selected: Option<RecordId>,
) -> Result<RecordChoices, String> {
    let selected = selected.and_then(|id| library.records.iter().find(|summary| summary.id == id));
    let read = store.read()?;
    let players = player_choices(&read, library)?;
    let decks = deck_choices(&read)?;
    let infos = list_archetypes_read(&read, builtins)?;
    let usage = Usage::of(library);
    let tags = tag_choices(library, selected);
    let choices_for = |seat: usize| SeatChoices {
        decks: decks
            .iter()
            .filter(|deck| {
                selected.is_none_or(|summary| {
                    summary.players[seat]
                        .deck_class
                        .is_none_or(|class| class == deck.class)
                })
            })
            .cloned()
            .collect(),
        archetypes: selected.map_or_else(Vec::new, |summary| {
            summary.players[seat]
                .seat_class()
                .map_or_else(Vec::new, |class| {
                    candidates(&infos, class, Some(summary.card_set), &usage)
                })
        }),
    };
    Ok(RecordChoices {
        players,
        seats: [choices_for(0), choices_for(1)],
        tags,
    })
}

/// まとめて付けるときの相手のアーキタイプの候補。対象記録の相手のクラスが揃っているときだけ返す。
pub fn bulk_opponent_archetype_choices(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
    library: &RecordLibrary,
    records: &[&RecordSummary],
) -> Result<Vec<ArchetypeCandidate>, String> {
    let Some(class) = bulk_summary(records).opponent_class else {
        return Ok(Vec::new());
    };
    let infos = list_archetypes(store, builtins)?;
    let usage = Usage::of(library);
    // 対象記録の弾が揃っていればその弾を優先する。弾が混ざっていれば全体の件数で並べる。
    let mut sets = records
        .iter()
        .filter(|summary| summary.self_seat.is_some())
        .map(|summary| summary.card_set);
    let set = sets.next().filter(|first| sets.all(|set| set == *first));
    Ok(candidates(&infos, class, set, &usage))
}

/// アーキタイプと細分を使った記録の件数を弾ごとに数える。両席で同じアーキタイプや細分を使っても1件と数える。
#[derive(Default)]
struct Usage {
    archetypes: BTreeMap<ArchetypeId, BTreeMap<u32, usize>>,
    variants: BTreeMap<VariantId, BTreeMap<u32, usize>>,
}

impl Usage {
    fn of(library: &RecordLibrary) -> Self {
        let mut usage = Self::default();
        for summary in &library.records {
            let mut types = BTreeSet::new();
            let mut variants = BTreeSet::new();
            for player in &summary.players {
                if let Some(tag) = &player.archetype.archetype {
                    types.insert(tag.id);
                }
                if let Some(variant) = &player.archetype.variant {
                    variants.insert(variant.id);
                }
            }
            for id in types {
                *usage
                    .archetypes
                    .entry(id)
                    .or_default()
                    .entry(summary.card_set)
                    .or_default() += 1;
            }
            for id in variants {
                *usage
                    .variants
                    .entry(id)
                    .or_default()
                    .entry(summary.card_set)
                    .or_default() += 1;
            }
        }
        usage
    }
}

fn candidates(
    infos: &[ArchetypeInfo],
    class: Class,
    set: Option<u32>,
    usage: &Usage,
) -> Vec<ArchetypeCandidate> {
    let mut list: Vec<(ArchetypeInfo, SortKey)> = infos
        .iter()
        .filter(|info| info.class == class)
        .map(|info| {
            let id = info.id;
            let key = match id {
                Some(id) => sort_key(usage.archetypes.get(&id), set),
                None => sort_key(None, set),
            };
            (info.clone(), key.plus_name(&info.name))
        })
        .collect();
    list.sort_by(|left, right| left.1.cmp(&right.1));
    list.into_iter()
        .map(|(info, _)| {
            let variants = match info.id {
                Some(_) => {
                    let mut variants: Vec<(ArchetypeVariant, SortKey)> = info
                        .variants
                        .iter()
                        .map(|variant| {
                            let key = sort_key(usage.variants.get(&variant.id), set)
                                .plus_name(&variant.name);
                            (variant.clone(), key)
                        })
                        .collect();
                    variants.sort_by(|left, right| left.1.cmp(&right.1));
                    variants.into_iter().map(|(variant, _)| variant).collect()
                }
                None => Vec::new(),
            };
            ArchetypeCandidate {
                target: info.reference(),
                name: info.name,
                class: info.class,
                attributes: info.attributes,
                builtin: info.builtin,
                variants,
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SortKey {
    bucket: u8,
    count: std::cmp::Reverse<usize>,
    name: String,
}

impl SortKey {
    fn plus_name(mut self, name: &str) -> Self {
        self.name = name.to_string();
        self
    }
}

fn sort_key(by_set: Option<&BTreeMap<u32, usize>>, set: Option<u32>) -> SortKey {
    let total: usize = by_set.map_or(0, |map| map.values().sum());
    let same = set.and_then(|set| by_set?.get(&set).copied()).unwrap_or(0);
    let (bucket, count) = if same > 0 {
        (0, same)
    } else if total > 0 {
        (1, total)
    } else {
        (2, 0)
    };
    SortKey {
        bucket,
        count: std::cmp::Reverse(count),
        name: String::new(),
    }
}

/// まとめて直すときの「自分のデッキ」の選択肢。
///
/// 選んだ記録のうち「自分」の席があるもの全部で、その席のクラスに適合するデッキだけ。
/// 自分の席がある記録が無ければ空。
pub fn bulk_deck_choices(choices: &RecordChoices, records: &[&RecordSummary]) -> Vec<DeckChoice> {
    if records.iter().all(|summary| summary.self_seat.is_none()) {
        return Vec::new();
    }
    let mut decks: Vec<&DeckChoice> = Vec::new();
    for seat in &choices.seats {
        for deck in &seat.decks {
            if !decks.iter().any(|known| known.id == deck.id) {
                decks.push(deck);
            }
        }
    }
    decks
        .into_iter()
        .filter(|deck| {
            records.iter().all(|summary| {
                summary.self_seat.is_none_or(|seat| {
                    summary.players[seat.index()]
                        .deck_class
                        .is_none_or(|class| class == deck.class)
                })
            })
        })
        .cloned()
        .collect()
}

/// 「自分」と、一覧の記録のどれかの席に当たっている名前のあるプレイヤー。
fn player_choices(
    read: &StoreRead<'_>,
    library: &RecordLibrary,
) -> Result<Vec<PlayerChoice>, String> {
    let bound: Vec<PlayerId> = library
        .records
        .iter()
        .flat_map(|summary| {
            summary
                .players
                .iter()
                .filter_map(|player| player.player_id)
                .filter(|id| *id != PlayerId::SELF && *id != PlayerId::UNKNOWN)
        })
        .collect();
    let mut named: Vec<PlayerChoice> = read
        .players()?
        .into_iter()
        .filter(|player| player.id != PlayerId::SELF && player.id != PlayerId::UNKNOWN)
        .filter(|player| bound.contains(&player.id))
        .map(|player| PlayerChoice {
            id: player.id,
            name: player.name,
        })
        .collect();
    named.sort_by(|left, right| left.name.cmp(&right.name));
    let mut choices = vec![PlayerChoice {
        id: PlayerId::SELF,
        name: None,
    }];
    choices.extend(named);
    Ok(choices)
}

/// ごみ箱の外のデッキと、その版。名前の昇順。
fn deck_choices(read: &StoreRead<'_>) -> Result<Vec<DeckChoice>, String> {
    let mut versions: BTreeMap<DeckId, Vec<DeckVersionChoice>> = BTreeMap::new();
    for number in read.deck_version_numbers()? {
        versions
            .entry(number.deck_id)
            .or_default()
            .push(DeckVersionChoice {
                id: number.version_id,
                number: number.number,
            });
    }
    let mut decks: Vec<DeckChoice> = read
        .list_decks()?
        .into_iter()
        .map(|deck| DeckChoice {
            id: deck.id,
            name: deck.name().to_string(),
            class: deck.file.class.value,
            versions: versions.remove(&deck.id).unwrap_or_default(),
        })
        .collect();
    decks.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(decks)
}

/// 一覧の記録に付いているタグ。付いている記録の多い順、同じなら文字列の昇順。
fn tag_choices(library: &RecordLibrary, selected: Option<&RecordSummary>) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for summary in &library.records {
        for tag in &summary.tags {
            *counts.entry(tag.clone()).or_default() += 1;
        }
    }
    let current: Vec<&str> = selected
        .map(|summary| summary.tags.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let mut tags: Vec<(String, usize)> = counts
        .into_iter()
        .filter(|(tag, _)| !current.contains(&tag.as_str()))
        .collect();
    tags.sort_by(|(left_tag, left_count), (right_tag, right_count)| {
        right_count
            .cmp(left_count)
            .then_with(|| left_tag.cmp(right_tag))
    });
    tags.into_iter().map(|(tag, _)| tag).collect()
}
