//! 記録の、DBだけが持つ欄を直す。
//!
//! 1回の呼び出しは取引1つで、途中で失敗したら何も変わらない。
//! 原文には触れない。直すのは名前・対戦の種類・席のプレイヤー・席のデッキの版・タグ・メモだけ。

use std::path::Path;

use cardsim_store::{MatchKind, PlayerId, RecordId, UserStore};

use crate::Seat;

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
}

/// 記録の欄を1つ直す。
///
/// DBのファイルが無いとき、記録が無いとき、ごみ箱にあるときは誤り。
/// 途中で失敗したら何も変わらない。
pub fn edit_record(db: &Path, id: RecordId, edit: &RecordEdit) -> Result<(), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    let mut store = UserStore::open(db)?;
    let stored = store
        .record(id)?
        .ok_or_else(|| format!("{}: no record {id}", db.display()))?;
    if stored.entry.deleted_at.is_some() {
        return Err(format!(
            "{}: record {id} is in the trash; restore it first",
            db.display()
        ));
    }
    // 名前で選ぶプレイヤーは、取引の前に読んでおく。取引の中で足すのは、見つからない名前だけ。
    let players = store.players()?;
    let current_tags = stored.entry.tags.clone();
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
    }
    write.commit()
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
fn tag_word(tag: &str) -> Result<String, String> {
    let tag = tag.trim().trim_start_matches('#').trim();
    if tag.is_empty() {
        return Err("the tag is empty".to_string());
    }
    Ok(tag.to_string())
}
