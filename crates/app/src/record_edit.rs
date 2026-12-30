//! 原文には触れず、DBにだけ保存する記録の欄を直す。
//!
//! 変更は同じトランザクションで行う。途中で失敗したら何も変わらない。

use std::collections::BTreeMap;
use std::path::Path;

use cardsim_store::{
    ArchetypeId, DeckId, DeckVersionId, MatchKind, PlayerId, RecordId, UserStore, VariantId,
};

use crate::archetype::{
    BuiltinArchetypes, SeatArchetypeEdit, list_archetypes_read, resolve_seat_edit, seat_class,
};
use crate::library::self_seat;
use crate::{Class, RecordPlayer, RecordSummary, Seat};

/// 席のプレイヤーの選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeatPlayer {
    /// 決めない。
    None,
    /// 自分。もう片方の席が自分なら、同じ取引で外す。
    SelfSeat,
    /// プレイヤーのIDで選ぶ。
    Player(PlayerId),
    /// 名前を書く。前後の空白を落とし、同じ名前があればその人を使い、無ければ作る。
    /// 「自分」の行に付けた名前と同じなら「自分」になる。
    Named(String),
}

/// 記録の欄を1つ直すこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordEdit {
    /// 名前。前後の空白を落とし、空なら名前なしに戻す。
    Name(Option<String>),
    /// 対戦の種類。
    MatchKind(MatchKind),
    /// 席のプレイヤー。
    Player { seat: Seat, player: SeatPlayer },
    /// 席に結ぶデッキの版。`None` なら結ぶのをやめる。
    DeckVersion {
        seat: Seat,
        version: Option<cardsim_store::DeckVersionId>,
    },
    /// タグを足す。先頭の `#` は落とす。
    TagAdd(String),
    /// タグを外す。先頭の `#` は落とす。
    TagRemove(String),
    /// メモの全文。
    Memo(String),
    /// 席のアーキタイプを選ぶか、「分からない」「未確認」にする。
    Archetype { seat: Seat, edit: SeatArchetypeEdit },
}

/// 記録の欄を1つ直す。
///
/// DBのファイルが無いとき、記録が無いとき、ごみ箱にあるときは誤り。
/// 途中で失敗したら何も変わらない。
pub fn edit_record(
    db: &Path,
    builtins: &BuiltinArchetypes,
    id: RecordId,
    edit: &RecordEdit,
) -> Result<(), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    let mut store = UserStore::open(db)?;
    let (stored, players, current_tags, infos, archetype_seat_class) = {
        let read = store.read()?;
        let stored = read
            .record(id)?
            .ok_or_else(|| format!("{}: no record {id}", db.display()))?;
        if stored.entry.deleted_at.is_some() {
            return Err(format!(
                "{}: record {id} is in the trash; restore it first",
                db.display()
            ));
        }
        // 書き込み前にプレイヤー一覧を読み、指定した名前が無いときだけ書き込み時に登録する。
        let players = read.players()?;
        let current_tags = stored.entry.tags.clone();
        let infos = list_archetypes_read(&read, builtins)?;
        let archetype_seat_class = match edit {
            RecordEdit::Archetype { seat, .. } => seat_class(&read, &stored.entry, *seat)?,
            _ => None,
        };
        (stored, players, current_tags, infos, archetype_seat_class)
    };
    let mut write = store.write()?;
    match edit {
        RecordEdit::Name(name) => {
            let name = name.as_deref().map(str::trim).unwrap_or_default();
            write.set_record_name(id, name)?;
        }
        RecordEdit::MatchKind(kind) => {
            write.set_record_match_kind(id, *kind)?;
        }
        RecordEdit::Player { seat, player } => {
            let player = match player {
                SeatPlayer::None => None,
                SeatPlayer::SelfSeat => Some(PlayerId::SELF),
                SeatPlayer::Player(player) => Some(*player),
                SeatPlayer::Named(name) => Some(named_player(&mut write, &players, name)?),
            };
            if player == Some(PlayerId::SELF) {
                let other = seat.other();
                // 「自分」を外すのは、もう片方の席が「自分」だったときだけ。
                // 名前を当てただけの席まで消さない。
                if stored.entry.player_ids[other.index()] == Some(PlayerId::SELF) {
                    write.set_record_player(id, other, None)?;
                }
            }
            write.set_record_player(id, *seat, player)?;
        }
        RecordEdit::DeckVersion { seat, version } => {
            write.set_record_deck_version(id, *seat, *version)?;
        }
        RecordEdit::TagAdd(tag) => {
            let mut tags = current_tags.clone();
            tags.push(tag_word(tag)?);
            write.set_record_tags(id, &tags)?;
        }
        RecordEdit::TagRemove(tag) => {
            let mut tags = current_tags.clone();
            let tag = tag_word(tag)?;
            tags.retain(|current| current != &tag);
            write.set_record_tags(id, &tags)?;
        }
        RecordEdit::Memo(memo) => {
            write.set_record_memo(id, memo)?;
        }
        RecordEdit::Archetype { seat, edit } => {
            let state = resolve_seat_edit(&mut write, &infos, archetype_seat_class, edit)?;
            write.set_record_archetype(id, *seat, state)?;
        }
    }
    write.commit()
}

/// 選んだ記録の欄を、まとめて同じ値に直すこと。ごみ箱へ入れることもできる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BulkEdit {
    /// 全部の記録の対戦の種類を変える。
    MatchKind(MatchKind),
    /// 「自分」の席がある記録だけ、その席のデッキの版を変える。自分の席が無い記録には触れない。
    SelfDeckVersion(Option<DeckVersionId>),
    /// 全部の記録にタグを足す。もう付いている記録には重ねない。
    TagAdd(String),
    /// 全部の記録からタグを外す。
    TagRemove(String),
    /// 選んだ記録をすべてごみ箱へ入れる。
    Trash,
    /// 「自分」の席がある記録だけ、その相手の席のアーキタイプを変える。
    OpponentArchetype(SeatArchetypeEdit),
}

/// `ids` の記録の欄をまとめて直すか、ごみ箱へ入れる。
///
/// 1回の呼び出しは取引1つ。ごみ箱の記録が混ざっていたら誤りで、何も変えない。
pub fn edit_records(
    db: &Path,
    builtins: &BuiltinArchetypes,
    ids: &[RecordId],
    edit: &BulkEdit,
) -> Result<(), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    if ids.is_empty() {
        return Ok(());
    }
    let mut store = UserStore::open(db)?;
    // 取引の前に全部の記録を読み、ごみ箱の記録が混ざっていれば書き込みを始めない。
    let (entries, infos, target_indices, opponent_class) = {
        let read = store.read()?;
        let mut entries = Vec::with_capacity(ids.len());
        for id in ids {
            let stored = read
                .record(*id)?
                .ok_or_else(|| format!("{}: no record {id}", db.display()))?;
            if stored.entry.deleted_at.is_some() {
                return Err(format!(
                    "{}: record {id} is in the trash; restore it first",
                    db.display()
                ));
            }
            entries.push(stored.entry);
        }
        let infos = list_archetypes_read(&read, builtins)?;
        let target_indices: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| self_seat(entry.player_ids).map(|_| index))
            .collect();
        let opponent_class = match edit {
            BulkEdit::OpponentArchetype(edit) if !target_indices.is_empty() => match edit {
                SeatArchetypeEdit::Chosen {
                    archetype: crate::ArchetypeChoice::Named(_),
                    ..
                } => {
                    let mut common_class: Option<Class> = None;
                    for &index in &target_indices {
                        let seat =
                            target_seat(&entries[index]).expect("the target has a self seat");
                        let Some(class) = seat_class(&read, &entries[index], seat)? else {
                            return Err(format!(
                                "{}: record {} has no {seat:?} seat class for a written archetype name",
                                db.display(),
                                ids[index]
                            ));
                        };
                        if let Some(previous) = common_class
                            && previous != class
                        {
                            return Err(
                                "the opponent seats have different classes; refusing the bulk archetype edit"
                                    .to_string(),
                            );
                        }
                        common_class = Some(class);
                    }
                    common_class
                }
                // IDかキーでアーキタイプを選んだ場合、クラスの食い違いは書き込み時に断る。
                _ => None,
            },
            _ => None,
        };
        (entries, infos, target_indices, opponent_class)
    };
    // タグの語の誤りは、取引を始める前に返す。
    let (add_tag, remove_tag) = match edit {
        BulkEdit::TagAdd(tag) => (Some(tag_word(tag)?), None),
        BulkEdit::TagRemove(tag) => (None, Some(tag_word(tag)?)),
        BulkEdit::MatchKind(_)
        | BulkEdit::SelfDeckVersion(_)
        | BulkEdit::Trash
        | BulkEdit::OpponentArchetype(_) => (None, None),
    };
    let mut write = store.write()?;
    let opponent_state = match edit {
        BulkEdit::OpponentArchetype(edit) if !target_indices.is_empty() => {
            Some(resolve_seat_edit(&mut write, &infos, opponent_class, edit)?)
        }
        _ => None,
    };
    for (id, entry) in ids.iter().zip(&entries) {
        match edit {
            BulkEdit::MatchKind(kind) => write.set_record_match_kind(*id, *kind)?,
            BulkEdit::SelfDeckVersion(version) => {
                if let Some(seat) = self_seat(entry.player_ids) {
                    write.set_record_deck_version(*id, seat, *version)?;
                }
            }
            BulkEdit::TagAdd(_) => {
                let mut tags = entry.tags.clone();
                if let Some(tag) = &add_tag
                    && !tags.contains(tag)
                {
                    tags.push(tag.clone());
                }
                write.set_record_tags(*id, &tags)?;
            }
            BulkEdit::TagRemove(_) => {
                let mut tags = entry.tags.clone();
                if let Some(tag) = &remove_tag {
                    tags.retain(|current| current != tag);
                }
                write.set_record_tags(*id, &tags)?;
            }
            BulkEdit::Trash => write.trash_record(*id)?,
            BulkEdit::OpponentArchetype(_) => {
                if let Some(seat) = target_seat(entry) {
                    write.set_record_archetype(*id, seat, opponent_state.expect("resolved"))?;
                }
            }
        }
    }
    write.commit()
}

/// 「自分」から見た相手の席。
fn target_seat(entry: &cardsim_store::RecordEntry) -> Option<Seat> {
    self_seat(entry.player_ids).map(Seat::other)
}

/// `ids` の記録をごみ箱から戻す。1回の呼び出しは取引1つ。
///
/// ごみ箱の外の記録が混ざっていたら誤りで、何も変えない。
pub fn restore_records(db: &Path, ids: &[RecordId]) -> Result<(), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    if ids.is_empty() {
        return Ok(());
    }
    let mut store = UserStore::open(db)?;
    {
        let read = store.read()?;
        for id in ids {
            let stored = read
                .record(*id)?
                .ok_or_else(|| format!("{}: no record {id}", db.display()))?;
            if stored.entry.deleted_at.is_none() {
                return Err(format!("{}: record {id} is not in the trash", db.display()));
            }
        }
    }
    let mut write = store.write()?;
    for id in ids {
        write.restore_record(*id)?;
    }
    write.commit()
}

/// ごみ箱の記録を完全に消す。ごみ箱に無い記録は断る。
pub fn delete_record(db: &Path, id: RecordId) -> Result<(), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    UserStore::open(db)?.delete_record(id)
}

/// ごみ箱の記録をすべて完全に削除し、削除した件数を返す。ごみ箱の外の記録は残す。
pub fn empty_trash(db: &Path) -> Result<usize, String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    UserStore::open(db)?.empty_trash()
}

/// まとめて直す欄に出す値。選んだ記録から作る。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkSummary {
    /// 選んだ記録の数。
    pub records: usize,
    /// 「自分」の席がある記録の数。
    pub self_seats: usize,
    /// 選んだ記録の対戦の種類が全部同じなら、その種類。違えば `None`。
    pub kind: Option<MatchKind>,
    /// 「自分」の席がある記録の、その席のデッキが全部同じなら、そのデッキ。
    ///
    /// 自分の席が無ければ `None`。デッキが未設定の記録は未設定という値として数え、別のデッキと混ざれば `None`。
    pub self_deck: Option<DeckId>,
    /// 「自分」の席がある記録の、その席のデッキの版が全部同じなら、その版。数え方は `self_deck` と同じ。
    pub self_version: Option<DeckVersionId>,
    /// 「自分」の席がある記録に共通する相手のクラス。
    pub opponent_class: Option<Class>,
    /// 「自分」の席がある記録に共通する相手のアーキタイプ。
    pub opponent_archetype: Option<ArchetypeId>,
    /// 「自分」の席がある記録に共通する相手の細分。
    pub opponent_variant: Option<VariantId>,
    /// 付いているタグと、そのタグが付いている記録の数。付いている記録の多い順、同じならタグの昇順。
    pub tags: Vec<BulkTag>,
}

/// まとめて直す欄に出す、タグとその数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkTag {
    pub tag: String,
    /// そのタグが付いている、選んだ記録の数。
    pub records: usize,
}

/// 選んだ記録の `BulkSummary` を作る。
pub fn bulk_summary(records: &[&RecordSummary]) -> BulkSummary {
    let kind = records
        .first()
        .map(|first| first.match_kind)
        .filter(|kind| records.iter().all(|summary| summary.match_kind == *kind));
    // 自分の席がある記録だけを並べる。席のデッキが未設定の記録は、`None` という値として数える。
    let links = || {
        records.iter().filter_map(|summary| {
            let seat = summary.self_seat?;
            Some(summary.players[seat.index()].deck_version.as_ref())
        })
    };
    let self_deck = common(links().map(|link| link.map(|link| link.deck_id)));
    let self_version = common(links().map(|link| link.map(|link| link.version_id)));
    let opponents = || {
        records.iter().filter_map(|summary| {
            let seat = summary.self_seat?;
            Some(&summary.players[seat.other().index()])
        })
    };
    let opponent_class = common(opponents().map(RecordPlayer::seat_class));
    let opponent_archetype =
        common(opponents().map(|player| player.archetype.archetype.as_ref().map(|tag| tag.id)));
    let opponent_variant = common(
        opponents().map(|player| player.archetype.variant.as_ref().map(|variant| variant.id)),
    );
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for summary in records {
        for tag in &summary.tags {
            *counts.entry(tag.as_str()).or_default() += 1;
        }
    }
    let mut tags: Vec<BulkTag> = counts
        .into_iter()
        .map(|(tag, records)| BulkTag {
            tag: tag.to_string(),
            records,
        })
        .collect();
    tags.sort_by(|left, right| {
        right
            .records
            .cmp(&left.records)
            .then_with(|| left.tag.cmp(&right.tag))
    });
    BulkSummary {
        records: records.len(),
        self_seats: records
            .iter()
            .filter(|summary| summary.self_seat.is_some())
            .count(),
        kind,
        self_deck,
        self_version,
        opponent_class,
        opponent_archetype,
        opponent_variant,
        tags,
    }
}

/// 書いた名前のプレイヤー。前後の空白を落とした名前が空なら誤り。
///
/// 「自分」の行に付けた名前と同じなら「自分」。
/// 決まった行の呼び名（どの言語の「自分」「不明」も）なら、その行。同じ呼び名の別のプレイヤーを作ると、選択肢で見分けられない。
fn named_player(
    write: &mut cardsim_store::StoreWrite<'_>,
    players: &[cardsim_store::Player],
    name: &str,
) -> Result<PlayerId, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("the player name is empty".to_string());
    }
    for locale in crate::Locale::ALL {
        if name == locale.record_self() {
            return Ok(PlayerId::SELF);
        }
        if name == locale.record_player_unknown() {
            return Ok(PlayerId::UNKNOWN);
        }
    }
    if let Some(self_name) = players
        .iter()
        .find(|player| player.id == PlayerId::SELF)
        .and_then(|player| player.name.as_deref())
        && self_name == name
    {
        return Ok(PlayerId::SELF);
    }
    if let Some(player) = players
        .iter()
        .find(|player| player.name.as_deref() == Some(name))
    {
        return Ok(player.id);
    }
    write.insert_player(name)
}

/// タグの語。先頭の `#` を落とし、前後の空白を落とす。
pub(crate) fn tag_word(tag: &str) -> Result<String, String> {
    let tag = tag.trim().trim_start_matches('#').trim();
    if tag.is_empty() {
        return Err("the tag is empty".to_string());
    }
    Ok(tag.to_string())
}

/// 並びの値が全部同じならその値。空か、違う値が混ざれば None。
fn common<T: PartialEq>(mut values: impl Iterator<Item = Option<T>>) -> Option<T> {
    let first = values.next()??;
    values
        .all(|other| other.as_ref() == Some(&first))
        .then_some(first)
}
