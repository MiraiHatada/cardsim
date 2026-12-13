//! 記録の「詳細」で選ぶ欄の選択肢。
//!
//! 画面はここが返したものを並べるだけにする。どの記録にも当たっていないプレイヤーは出さない。
//! デッキの版は、デッキごとに番号の新しい順。

use std::collections::BTreeMap;

use cardsim_store::{DeckId, DeckVersionId, PlayerId, RecordId, UserStore};

use crate::{Class, RecordLibrary, RecordSummary};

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
    library: &RecordLibrary,
    selected: Option<RecordId>,
) -> Result<RecordChoices, String> {
    let selected = selected.and_then(|id| library.records.iter().find(|summary| summary.id == id));
    let players = player_choices(store, library)?;
    let decks = deck_choices(store)?;
    let tags = tag_choices(library, selected);
    let decks_for = |seat: usize| SeatChoices {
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
    };
    Ok(RecordChoices {
        players,
        seats: [decks_for(0), decks_for(1)],
        tags,
    })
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
fn player_choices(store: &UserStore, library: &RecordLibrary) -> Result<Vec<PlayerChoice>, String> {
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
    let mut named: Vec<PlayerChoice> = store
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
fn deck_choices(store: &UserStore) -> Result<Vec<DeckChoice>, String> {
    let mut versions: BTreeMap<DeckId, Vec<DeckVersionChoice>> = BTreeMap::new();
    for number in store.deck_version_numbers()? {
        versions
            .entry(number.deck_id)
            .or_default()
            .push(DeckVersionChoice {
                id: number.version_id,
                number: number.number,
            });
    }
    let mut decks: Vec<DeckChoice> = store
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
