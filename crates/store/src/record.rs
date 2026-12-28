//! 記録の表。
//! 原文を正として持ち、検索の欄を原文から作る。
//! 仮定のシートは記録に結んで別の表に持つ。

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use cardsim_core::{Class, Seat};
use cardsim_kamo::{
    Hash, Origin, Record, RecordKind, ResultValue, Row, SeatClass, Viewpoint, class_name,
    parse_guess, parse_record, record_hash, write_guess, write_record,
};
use cardsim_loadout::FormatKind;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::archetype::{ArchetypeId, ArchetypeIds, SeatArchetype, VariantId, parse_seat_state};
use crate::deck::{DeckId, DeckVersionId, class_from_word, format_kind, trimmed_tags};
use crate::open::{StoreRead, StoreWrite, UserStore, unix_seconds};
use crate::player::PlayerId;

/// 記録の変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordId(i64);

impl RecordId {
    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for RecordId {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse().map(Self)
    }
}

/// 記録の席の検索の欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSeat {
    /// `seat` の行の `player`。
    pub player: String,
    /// `seat` の行の `agent`。
    pub agent: String,
    /// デッキの区画の `deck-name`。
    pub deck_name: Option<String>,
    /// `seat` の行の `class`。観測の記録は `?`・`!` も持てる。
    pub class: SeatClass,
}

/// 対戦の種類。原文には無く、DBだけが持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
    /// ランクマッチ。
    Ranked,
    /// ルームマッチ。
    Room,
    /// 大会。
    Tournament,
    /// コンピュータとの対戦。
    Cpu,
    /// 分からない。
    Unknown,
}

impl MatchKind {
    /// 表に書く語。
    pub const fn word(self) -> &'static str {
        match self {
            Self::Ranked => "ranked",
            Self::Room => "room",
            Self::Tournament => "tournament",
            Self::Cpu => "cpu",
            Self::Unknown => "unknown",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word {
            "ranked" => Some(Self::Ranked),
            "room" => Some(Self::Room),
            "tournament" => Some(Self::Tournament),
            "cpu" => Some(Self::Cpu),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

/// 記録の表の1行の、原文を除いた欄。
/// 原文に書いてある事柄の欄は、すべて原文から作る。
/// 原文に無い事柄の欄は、DBだけが持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordEntry {
    pub id: RecordId,
    /// 記録のハッシュ [kamo:hash]。
    pub hash: Hash,
    /// `full` か `observed`。
    pub kind: RecordKind,
    /// 記録を書いた形式。
    pub format: FormatKind,
    pub card_set: u32,
    pub revision: u32,
    /// 先攻・後攻の順。
    pub seats: [RecordSeat; 2],
    /// 席ごとのプレイヤー（先攻・後攻の順）。当てていなければ `None`。
    pub player_ids: [Option<PlayerId>; 2],
    /// 席ごとに結んだデッキの版（先攻・後攻の順）。結んでいなければ `None`。
    pub deck_version_ids: [Option<DeckVersionId>; 2],
    /// 記録に保存した席のアーキタイプの状態（先攻・後攻の順）。
    pub seat_archetypes: [SeatArchetype; 2],
    /// 対戦の種類。
    pub match_kind: MatchKind,
    /// 対戦した時刻（UNIXの秒）。分からなければ `None`。
    pub played_at: Option<i64>,
    /// タグ。文字列の昇順。
    pub tags: Vec<String>,
    /// メモ。改行を含んでよい。
    pub memo: String,
    /// 名前。空なら名前なし。原文には無く、DBだけが持つ。
    pub name: String,
    pub viewpoint: Viewpoint,
    pub result: ResultValue,
    /// 手数。選択とエクストラPPの有効化・解除は数えない。
    pub steps: u32,
    /// `turn` の行の数（両者の通算）。
    pub turns: u32,
    /// 分岐元の記録のハッシュと、共有する指し手の数（選択も数える）。
    pub from: Option<Origin>,
    pub added_at: i64,
    pub updated_at: i64,
    /// ごみ箱の印。無ければ `None`。
    pub deleted_at: Option<i64>,
}

/// DBの記録1件。表の1行と、その正である `.kamo` の原文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredRecord {
    pub entry: RecordEntry,
    /// 正規形の `.kamo` の原文。
    pub text: String,
    /// 最初の書き換えの前の原文。書き換えたことが無ければ `None`。
    pub original_text: Option<String>,
}

/// 仮定のシートの変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct GuessId(i64);

impl GuessId {
    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for GuessId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// DBの仮定のシート1件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredGuess {
    pub id: GuessId,
    /// 結んだ記録。
    pub record_id: RecordId,
    /// 正規形の原文。
    pub text: String,
    pub added_at: i64,
}

/// 版0のファイルと、版1のファイルに足す記録の表。
///
/// 移行の手順を保つため、ここでは `records.id` に `AUTOINCREMENT` を付けない。
/// 版12から版13へ移すときに表を作り直して付ける。
pub(crate) const RECORDS_SCHEMA: &str = "
CREATE TABLE records (
    id INTEGER PRIMARY KEY,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    first_player TEXT NOT NULL,
    first_agent TEXT NOT NULL,
    first_deck_name TEXT,
    first_class TEXT,
    second_player TEXT NOT NULL,
    second_agent TEXT NOT NULL,
    second_deck_name TEXT,
    second_class TEXT,
    viewpoint TEXT NOT NULL,
    result TEXT NOT NULL,
    steps INTEGER NOT NULL,
    turns INTEGER NOT NULL,
    from_hash TEXT,
    from_step INTEGER
);
CREATE TABLE guesses (
    id INTEGER PRIMARY KEY,
    record_id INTEGER NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
";

/// 記録の表の、原文を除いた欄。`SELECT` の並びと下の読み取りを揃える。
const SEARCH_COLUMNS: &str = "id, added_at, updated_at, deleted_at, hash, kind, format, \
     card_set, revision, limits, first_player, first_agent, first_deck_name, first_class, \
     second_player, second_agent, second_deck_name, second_class, viewpoint, result, steps, \
     turns, from_hash, from_step, first_player_id, second_player_id, first_deck_version_id, \
     second_deck_version_id, match_kind, played_at, memo, name, first_archetype_id, \
     first_variant_id, first_archetype_source, second_archetype_id, second_variant_id, \
     second_archetype_source";

impl UserStore {
    /// 1件の記録を読む。無ければ `None`。ごみ箱の中の記録も読める。
    pub fn record(&self, id: RecordId) -> Result<Option<StoredRecord>, String> {
        self.read()?.record(id)
    }

    /// ハッシュが `hash` の記録の、原文を除いた欄を返す。無ければ `None`。ごみ箱の中の記録も探す。
    /// 同じハッシュの記録が複数あれば、ごみ箱の記録も含めて `id` の小さい方。
    pub fn record_by_hash(&self, hash: Hash) -> Result<Option<RecordEntry>, String> {
        self.read()?.record_by_hash(hash)
    }

    /// ごみ箱の外に、ハッシュが `hash` の記録があるか。あれば、そのうちいちばん小さい `id` を返す。
    ///
    /// ごみ箱の中にだけ同じハッシュの記録があるときは `None`。
    pub fn live_record_by_hash(&self, hash: Hash) -> Result<Option<RecordId>, String> {
        self.read()?.live_record_by_hash(hash)
    }

    /// ごみ箱に入っていない記録を、対戦した時刻（無ければ入れた時刻）の新しい順に返す。
    /// 時刻が同じなら `id` の大きい順。原文は読まない。
    pub fn list_records(&self) -> Result<Vec<RecordEntry>, String> {
        self.read()?.list_records()
    }

    /// デッキごとの最終使用日時。集計方法は [`StoreRead::deck_last_played`] を参照。
    pub fn deck_last_played(&self) -> Result<BTreeMap<DeckId, i64>, String> {
        self.read()?.deck_last_played()
    }

    /// ごみ箱の記録を、入れた新しい順に返す。同じ秒でも、後から入れたものが先。
    /// 原文は読まない。
    pub fn trashed_records(&self) -> Result<Vec<RecordEntry>, String> {
        self.read()?.trashed_records()
    }

    /// 記録の原文を書き換える。
    /// 最初の書き換えのときだけ、書き換える前の原文を `original_text` に写す。
    /// 読めない原文は入れない。
    /// 仮定のシートを結んだ記録は、記録のハッシュが変わる書き換えを断る。
    pub fn update_record_text(&mut self, id: RecordId, text: &str) -> Result<(), String> {
        let (record, canonical) = canonical_record(text)?;
        let values = SearchValues::of(&record)?;
        let db = self.path.display().to_string();
        let transaction = self
            .write_transaction()
            .map_err(|error| format!("{db}: {error}"))?;
        let current: Option<(String, Option<String>, String)> = transaction
            .query_row(
                "SELECT text, original_text, hash FROM records WHERE id = ?1",
                params![id.0],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some((current_text, original_text, current_hash)) = current else {
            return Err(format!("{db}: no record {id}"));
        };
        if current_hash != values.hash.to_string() {
            let bound: i64 = transaction
                .query_row(
                    "SELECT COUNT(*) FROM guesses WHERE record_id = ?1",
                    params![id.0],
                    |row| row.get(0),
                )
                .map_err(|error| format!("{db}: {error}"))?;
            if bound > 0 {
                return Err(format!(
                    "{db}: record {id} has guess sheets bound to hash {current_hash}; \
                     refusing an edit that changes it to {}",
                    values.hash
                ));
            }
        }
        // 結んだデッキの版のクラスと食い違う原文には書き換えない。
        check_bound_deck_classes(&db, &transaction, id, &values)?;
        let original_text = original_text.unwrap_or(current_text);
        update_row(&transaction, id, &canonical, &original_text, &values)
            .map_err(|error| format!("{db}: {error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    /// 記録をごみ箱に入れる。
    pub fn trash_record(&mut self, id: RecordId) -> Result<(), String> {
        let mut write = self.write()?;
        write.trash_record(id)?;
        write.commit()
    }

    /// ごみ箱の記録を戻す。
    pub fn restore_record(&mut self, id: RecordId) -> Result<(), String> {
        let mut write = self.write()?;
        write.restore_record(id)?;
        write.commit()
    }

    /// ごみ箱の記録を完全に消す。ごみ箱に無い記録は断る。
    pub fn delete_record(&mut self, id: RecordId) -> Result<(), String> {
        let mut write = self.write()?;
        write.delete_record(id)?;
        write.commit()
    }

    /// ごみ箱の記録をすべて完全に削除し、削除した件数を返す。ごみ箱の外の記録は残す。
    pub fn empty_trash(&mut self) -> Result<usize, String> {
        let mut write = self.write()?;
        let deleted = write.empty_trash()?;
        write.commit()?;
        Ok(deleted)
    }

    /// 仮定のシートを、その `record` のハッシュが指す記録に結んで入れる [kamo:guess]。
    /// 同じハッシュの記録が複数あれば、ごみ箱の外の記録を先に選び、その中で `id` の小さい方に結ぶ。
    /// ごみ箱の外に無ければ、ごみ箱の記録の `id` の小さい方に結ぶ。
    /// 結んだ記録のIDも返す。
    /// 結ぶ記録が無ければ入れない。
    pub fn insert_guess(&mut self, text: &str) -> Result<(GuessId, RecordId), String> {
        let guess = parse_guess(text).map_err(|error| error.to_string())?;
        let canonical = write_guess(&guess);
        let hash = guess.record.value;
        let db = self.path.display().to_string();
        let transaction = self
            .write_transaction()
            .map_err(|error| format!("{db}: {error}"))?;
        let record_id: Option<i64> = transaction
            .query_row(
                "SELECT id FROM records WHERE hash = ?1 \
                 ORDER BY deleted_at IS NOT NULL, id LIMIT 1",
                params![hash.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(record_id) = record_id else {
            return Err(format!("{db}: no record with hash {hash}"));
        };
        transaction
            .execute(
                "INSERT INTO guesses (record_id, text, added_at) VALUES (?1, ?2, ?3)",
                params![record_id, canonical, unix_seconds()],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        let id = transaction.last_insert_rowid();
        transaction
            .commit()
            .map_err(|error| format!("{db}: {error}"))?;
        Ok((GuessId(id), RecordId(record_id)))
    }

    /// 記録に結ばれた仮定のシートを `id` の昇順で返す。
    pub fn guesses(&self, record: RecordId) -> Result<Vec<StoredGuess>, String> {
        self.read()?.guesses(record)
    }
}

impl StoreRead<'_> {
    /// 1件の記録を読む。無ければ `None`。ごみ箱の中の記録も読める。
    pub fn record(&self, id: RecordId) -> Result<Option<StoredRecord>, String> {
        let db = &self.db;
        let raw = self
            .transaction
            .query_row(
                &format!("SELECT {SEARCH_COLUMNS}, text, original_text FROM records WHERE id = ?1"),
                params![id.0],
                RawRecord::read_full,
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(raw) = raw else {
            return Ok(None);
        };
        let text = raw.text.clone();
        let original_text = raw.original_text.clone();
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        let mut entry = raw.entry(db, &ids)?;
        entry.tags = record_tags(&self.transaction, entry.id.raw())
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(Some(StoredRecord {
            entry,
            text,
            original_text,
        }))
    }

    /// ハッシュが `hash` の記録の、原文を除いた欄を返す。無ければ `None`。ごみ箱の中の記録も探す。
    /// 同じハッシュの記録が複数あれば、ごみ箱の記録も含めて `id` の小さい方。
    pub fn record_by_hash(&self, hash: Hash) -> Result<Option<RecordEntry>, String> {
        let db = &self.db;
        let raw = self
            .transaction
            .query_row(
                &format!(
                    "SELECT {SEARCH_COLUMNS} FROM records WHERE hash = ?1 ORDER BY id LIMIT 1"
                ),
                params![hash.to_string()],
                RawRecord::read_search,
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(raw) = raw else {
            return Ok(None);
        };
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        let mut entry = raw.entry(db, &ids)?;
        entry.tags = record_tags(&self.transaction, entry.id.raw())
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(Some(entry))
    }

    /// ごみ箱の外に、ハッシュが `hash` の記録があるか。あれば、そのうちいちばん小さい `id` を返す。
    ///
    /// ごみ箱の中にだけ同じハッシュの記録があるときは `None`。
    pub fn live_record_by_hash(&self, hash: Hash) -> Result<Option<RecordId>, String> {
        let db = &self.db;
        self.transaction
            .query_row(
                "SELECT id FROM records WHERE hash = ?1 AND deleted_at IS NULL ORDER BY id LIMIT 1",
                params![hash.to_string()],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map(|id| id.map(RecordId))
            .map_err(|error| format!("{db}: {error}"))
    }

    /// ごみ箱に入っていない記録を、対戦した時刻（無ければ入れた時刻）の新しい順に返す。
    /// 時刻が同じなら `id` の大きい順。原文は読まない。
    pub fn list_records(&self) -> Result<Vec<RecordEntry>, String> {
        self.records(
            "deleted_at IS NULL",
            "COALESCE(played_at, added_at) DESC, id DESC",
        )
    }

    /// ごみ箱の記録を、入れた新しい順に返す。同じ秒でも、後から入れたものが先。
    /// 原文は読まない。
    pub fn trashed_records(&self) -> Result<Vec<RecordEntry>, String> {
        self.records("deleted_at IS NOT NULL", "trash_order DESC, id DESC")
    }

    /// デッキの全版を通じて最も新しい対戦日時を返す。対戦日時の無い記録には登録日時を使う。
    /// ごみ箱の記録は数えず、記録の無いデッキは表に含めない。
    pub fn deck_last_played(&self) -> Result<BTreeMap<DeckId, i64>, String> {
        let db = &self.db;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT v.deck_id, MAX(COALESCE(r.played_at, r.added_at)) \
                 FROM records r JOIN deck_versions v \
                 ON v.id = r.first_deck_version_id OR v.id = r.second_deck_version_id \
                 WHERE r.deleted_at IS NULL GROUP BY v.deck_id",
            )
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))
            .map_err(|error| format!("{db}: {error}"))?;
        rows.map(|row| {
            row.map(|(deck, time)| (DeckId::new(deck), time))
                .map_err(|error| format!("{db}: {error}"))
        })
        .collect()
    }

    /// 記録に結ばれた仮定のシートを `id` の昇順で返す。
    pub fn guesses(&self, record: RecordId) -> Result<Vec<StoredGuess>, String> {
        let db = &self.db;
        let mut statement = self
            .transaction
            .prepare(
                "SELECT id, record_id, text, added_at FROM guesses \
                 WHERE record_id = ?1 ORDER BY id",
            )
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map(params![record.0], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(|error| format!("{db}: {error}"))?;
        let mut guesses = Vec::new();
        for row in rows {
            let (id, record_id, text, added_at) = row.map_err(|error| format!("{db}: {error}"))?;
            guesses.push(StoredGuess {
                id: GuessId(id),
                record_id: RecordId(record_id),
                text,
                added_at,
            });
        }
        Ok(guesses)
    }

    /// `condition` を満たす記録を `order` の順に返す。該当する記録のタグは1回の問い合わせでまとめて読む。
    fn records(&self, condition: &str, order: &str) -> Result<Vec<RecordEntry>, String> {
        let db = &self.db;
        let sql =
            format!("SELECT {SEARCH_COLUMNS} FROM records WHERE {condition} ORDER BY {order}");
        let mut statement = self
            .transaction
            .prepare(&sql)
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map([], RawRecord::read_search)
            .map_err(|error| format!("{db}: {error}"))?;
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        let mut records = Vec::new();
        for row in rows {
            let raw = row.map_err(|error| format!("{db}: {error}"))?;
            records.push(raw.entry(db, &ids)?);
        }
        let mut tags = record_tags_by_record(&self.transaction, condition)
            .map_err(|error| format!("{db}: {error}"))?;
        for record in &mut records {
            record.tags = tags.remove(&record.id.raw()).unwrap_or_default();
        }
        Ok(records)
    }
}

impl StoreWrite<'_> {
    /// 記録を入れる。
    /// 原文を読んで正規形に直し、検索の欄を作ってから書く。
    /// 読めない原文は入れない。
    /// 原文に無い欄は書き込まない。同じ取引の中で `set_record_*` で続けて書き込める。
    pub fn insert_record(&mut self, text: &str) -> Result<RecordId, String> {
        let result = self.insert_record_row(text);
        self.finish(result)
    }

    /// 記録をごみ箱に入れる。無い記録は断る。
    pub fn trash_record(&mut self, id: RecordId) -> Result<(), String> {
        let result = self.set_deleted_at_row(id, Some(unix_seconds()));
        self.finish(result)
    }

    /// ごみ箱の記録を戻す。無い記録は断る。
    pub fn restore_record(&mut self, id: RecordId) -> Result<(), String> {
        let result = self.set_deleted_at_row(id, None);
        self.finish(result)
    }

    /// ごみ箱の記録を完全に消す。ごみ箱に無い記録は断る。
    ///
    /// 記録を指す行（仮定のシート・タグ）も同じ取引で消す。プレイヤーとデッキは残す。
    pub fn delete_record(&mut self, id: RecordId) -> Result<(), String> {
        let result = self.delete_record_row(id);
        self.finish(result)
    }

    /// ごみ箱の記録をすべて完全に削除し、削除した件数を返す。ごみ箱の外の記録は残す。
    ///
    /// 記録を指す行（仮定のシート・タグ）も同じ取引で消す。プレイヤーとデッキは残す。
    pub fn empty_trash(&mut self) -> Result<usize, String> {
        let result = self.empty_trash_rows();
        self.finish(result)
    }

    fn set_deleted_at_row(&mut self, id: RecordId, deleted_at: Option<i64>) -> Result<(), String> {
        let db = &self.db;
        // ごみ箱に入れた順番は、今のいちばん大きい値の次にする。秒が同じでも前後が決まる。
        let changed = self
            .transaction
            .execute(
                "UPDATE records SET deleted_at = ?1, updated_at = ?2, \
                 trash_order = CASE WHEN ?1 IS NULL THEN NULL \
                 ELSE (SELECT COALESCE(MAX(trash_order), 0) + 1 FROM records) END \
                 WHERE id = ?3",
                params![deleted_at, unix_seconds(), id.raw()],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        if changed == 0 {
            return Err(format!("{db}: no record {id}"));
        }
        Ok(())
    }

    fn delete_record_row(&mut self, id: RecordId) -> Result<(), String> {
        let db = &self.db;
        let deleted: Option<Option<i64>> = self
            .transaction
            .query_row(
                "SELECT deleted_at FROM records WHERE id = ?1",
                params![id.raw()],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        match deleted {
            None => return Err(format!("{db}: no record {id}")),
            Some(None) => {
                return Err(format!("{db}: record {id} is not in the trash"));
            }
            Some(Some(_)) => {}
        }
        delete_record_rows(&self.transaction, db, Some(id))?;
        self.transaction
            .execute("DELETE FROM records WHERE id = ?1", params![id.raw()])
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn empty_trash_rows(&mut self) -> Result<usize, String> {
        let db = &self.db;
        delete_record_rows(&self.transaction, db, None)?;
        self.transaction
            .execute("DELETE FROM records WHERE deleted_at IS NOT NULL", [])
            .map_err(|error| format!("{db}: {error}"))
    }

    /// 記録の席のプレイヤーを変える。`None` なら当てるのをやめる。
    /// 無いプレイヤーは断る。同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_player(
        &mut self,
        id: RecordId,
        seat: Seat,
        player: Option<PlayerId>,
    ) -> Result<(), String> {
        let result = self.set_player_row(id, seat, player);
        self.finish(result)
    }

    /// 記録の席のアーキタイプの状態を変える。
    /// 無い記録、ごみ箱の記録、無いアーキタイプ、別のアーキタイプの細分、ほかのクラスのアーキタイプは断る。
    /// 同じ状態なら成功にして `updated_at` を変えない。
    pub fn set_record_archetype(
        &mut self,
        id: RecordId,
        seat: Seat,
        state: SeatArchetype,
    ) -> Result<(), String> {
        let result = self.set_archetype_row(id, seat, state);
        self.finish(result)
    }

    /// 記録の席にデッキの版を結ぶ。`None` なら結び付けを外す。
    /// 存在しない版、原文の席や付けたアーキタイプとクラスが食い違う版は断る。
    /// 同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_deck_version(
        &mut self,
        id: RecordId,
        seat: Seat,
        version: Option<DeckVersionId>,
    ) -> Result<(), String> {
        let result = self.set_deck_version_row(id, seat, version);
        self.finish(result)
    }

    /// 記録の対戦の種類を変える。同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_match_kind(&mut self, id: RecordId, kind: MatchKind) -> Result<(), String> {
        let result = self.set_match_kind_row(id, kind);
        self.finish(result)
    }

    /// 記録の対戦の時刻を変える。`None` なら分からない状態に戻す。
    /// 同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_played_at(
        &mut self,
        id: RecordId,
        played_at: Option<i64>,
    ) -> Result<(), String> {
        let result = self.set_played_at_row(id, played_at);
        self.finish(result)
    }

    /// 記録のメモを変える。デッキのメモと同じく、前後の空白を落とさず改行もそのまま持つ。
    /// 同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_memo(&mut self, id: RecordId, memo: &str) -> Result<(), String> {
        let result = self.set_memo_row(id, memo);
        self.finish(result)
    }

    /// 記録の名前を変える。空にすると名前なしに戻る。
    /// 同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_name(&mut self, id: RecordId, name: &str) -> Result<(), String> {
        let result = self.set_name_row(id, name);
        self.finish(result)
    }

    /// 記録のタグをすべて置き換える。重なったタグは1つにまとめる。デッキのタグと同じ規則。
    /// 同じ値なら成功にして `updated_at` を変えない。
    pub fn set_record_tags(&mut self, id: RecordId, tags: &[String]) -> Result<(), String> {
        let result = self.set_tags_row(id, tags);
        self.finish(result)
    }

    fn insert_record_row(&mut self, text: &str) -> Result<RecordId, String> {
        let db = &self.db;
        let (record, canonical) = canonical_record(text)?;
        let values = SearchValues::of(&record)?;
        insert_row(&self.transaction, &canonical, &values).map_err(|error| {
            if error.starts_with(db) {
                error
            } else {
                format!("{db}: {error}")
            }
        })
    }

    fn set_player_row(
        &mut self,
        id: RecordId,
        seat: Seat,
        player: Option<PlayerId>,
    ) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        let current = match seat {
            Seat::First => head.first_player_id,
            Seat::Second => head.second_player_id,
        };
        if current == player.map(PlayerId::raw) {
            return Ok(());
        }
        if let Some(player) = player {
            let found: Option<i64> = self
                .transaction
                .query_row(
                    "SELECT id FROM players WHERE id = ?1",
                    params![player.raw()],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("{db}: {error}"))?;
            if found.is_none() {
                return Err(format!("{db}: no player {player}"));
            }
        }
        let column = match seat {
            Seat::First => "first_player_id",
            Seat::Second => "second_player_id",
        };
        self.transaction
            .execute(
                &format!("UPDATE records SET {column} = ?1, updated_at = ?2 WHERE id = ?3"),
                params![player.map(PlayerId::raw), unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_deck_version_row(
        &mut self,
        id: RecordId,
        seat: Seat,
        version: Option<DeckVersionId>,
    ) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        let current = match seat {
            Seat::First => head.first_deck_version_id,
            Seat::Second => head.second_deck_version_id,
        };
        if current == version.map(DeckVersionId::raw) {
            return Ok(());
        }
        if let Some(version) = version {
            let deck_class = version_class(&self.transaction, db, version)?;
            let written = seat_class(match seat {
                Seat::First => head.first_class.as_deref(),
                Seat::Second => head.second_class.as_deref(),
            });
            let state = head.seat_state(&self.transaction, db, id, seat)?;
            let chosen = state.class(&self.transaction, db)?;
            ensure_same_class(db, id, seat, written, Some(deck_class), chosen)?;
        }
        let column = match seat {
            Seat::First => "first_deck_version_id",
            Seat::Second => "second_deck_version_id",
        };
        self.transaction
            .execute(
                &format!("UPDATE records SET {column} = ?1, updated_at = ?2 WHERE id = ?3"),
                params![version.map(DeckVersionId::raw), unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_archetype_row(
        &mut self,
        id: RecordId,
        seat: Seat,
        state: SeatArchetype,
    ) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        let current = head.seat_state(&self.transaction, db, id, seat)?;
        if current == state {
            return Ok(());
        }
        let chosen = state.class(&self.transaction, db)?;
        let written = seat_class(match seat {
            Seat::First => head.first_class.as_deref(),
            Seat::Second => head.second_class.as_deref(),
        });
        let bound = match seat {
            Seat::First => head.first_deck_version_id,
            Seat::Second => head.second_deck_version_id,
        }
        .map(|version| version_class(&self.transaction, db, DeckVersionId::new(version)))
        .transpose()?;
        ensure_same_class(db, id, seat, written, bound, chosen)?;
        let (source, archetype, variant) = state.columns();
        let (archetype_col, variant_col, source_col) = match seat {
            Seat::First => (
                "first_archetype_id",
                "first_variant_id",
                "first_archetype_source",
            ),
            Seat::Second => (
                "second_archetype_id",
                "second_variant_id",
                "second_archetype_source",
            ),
        };
        self.transaction
            .execute(
                &format!(
                    "UPDATE records SET {archetype_col} = ?1, {variant_col} = ?2, \
                     {source_col} = ?3, updated_at = ?4 WHERE id = ?5"
                ),
                params![
                    archetype.map(ArchetypeId::raw),
                    variant.map(VariantId::raw),
                    source.word(),
                    unix_seconds(),
                    id.0
                ],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_match_kind_row(&mut self, id: RecordId, kind: MatchKind) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        let current = MatchKind::from_word(&head.match_kind).ok_or_else(|| {
            format!(
                "{db}: record {id} has an unknown match kind `{}`",
                head.match_kind
            )
        })?;
        if current == kind {
            return Ok(());
        }
        self.transaction
            .execute(
                "UPDATE records SET match_kind = ?1, updated_at = ?2 WHERE id = ?3",
                params![kind.word(), unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_played_at_row(&mut self, id: RecordId, played_at: Option<i64>) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        if head.played_at == played_at {
            return Ok(());
        }
        self.transaction
            .execute(
                "UPDATE records SET played_at = ?1, updated_at = ?2 WHERE id = ?3",
                params![played_at, unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_memo_row(&mut self, id: RecordId, memo: &str) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        if head.memo == memo {
            return Ok(());
        }
        self.transaction
            .execute(
                "UPDATE records SET memo = ?1, updated_at = ?2 WHERE id = ?3",
                params![memo, unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_name_row(&mut self, id: RecordId, name: &str) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        if head.name == name {
            return Ok(());
        }
        self.transaction
            .execute(
                "UPDATE records SET name = ?1, updated_at = ?2 WHERE id = ?3",
                params![name, unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_tags_row(&mut self, id: RecordId, tags: &[String]) -> Result<(), String> {
        let db = &self.db;
        let head = record_head(&self.transaction, db, id)?;
        live_record(db, id, &head)?;
        let tags = trimmed_tags(tags).map_err(|error| format!("{db}: {error}"))?;
        let current =
            record_tags(&self.transaction, id.raw()).map_err(|error| format!("{db}: {error}"))?;
        if current == tags {
            return Ok(());
        }
        self.transaction
            .execute(
                "DELETE FROM record_tags WHERE record_id = ?1",
                params![id.raw()],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        {
            let mut insert = self
                .transaction
                .prepare("INSERT INTO record_tags (record_id, tag) VALUES (?1, ?2)")
                .map_err(|error| format!("{db}: {error}"))?;
            for tag in &tags {
                insert
                    .execute(params![id.raw(), tag])
                    .map_err(|error| format!("{db}: {error}"))?;
            }
        }
        self.transaction
            .execute(
                "UPDATE records SET updated_at = ?1 WHERE id = ?2",
                params![unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }
}

/// 書き換える記録の今の欄。
struct RecordHead {
    deleted_at: Option<i64>,
    first_player_id: Option<i64>,
    second_player_id: Option<i64>,
    first_deck_version_id: Option<i64>,
    second_deck_version_id: Option<i64>,
    first_class: Option<String>,
    second_class: Option<String>,
    match_kind: String,
    played_at: Option<i64>,
    memo: String,
    name: String,
    first_archetype_id: Option<i64>,
    first_variant_id: Option<i64>,
    first_archetype_source: String,
    second_archetype_id: Option<i64>,
    second_variant_id: Option<i64>,
    second_archetype_source: String,
}

impl RecordHead {
    /// 席のアーキタイプの今の状態。表に合わない組はエラー。
    fn seat_state(
        &self,
        connection: &Connection,
        db: &str,
        id: RecordId,
        seat: Seat,
    ) -> Result<SeatArchetype, String> {
        let ids = ArchetypeIds::read(connection, db)?;
        let (source, archetype, variant) = match seat {
            Seat::First => (
                &self.first_archetype_source,
                self.first_archetype_id,
                self.first_variant_id,
            ),
            Seat::Second => (
                &self.second_archetype_source,
                self.second_archetype_id,
                self.second_variant_id,
            ),
        };
        parse_seat_state(db, id, seat, source, archetype, variant, &ids)
    }
}

/// 記録の今の欄を読む。無ければエラー。
fn record_head(connection: &Connection, db: &str, id: RecordId) -> Result<RecordHead, String> {
    connection
        .query_row(
            "SELECT deleted_at, first_player_id, second_player_id, first_deck_version_id, \
             second_deck_version_id, first_class, second_class, match_kind, played_at, memo, name, \
             first_archetype_id, first_variant_id, first_archetype_source, second_archetype_id, \
             second_variant_id, second_archetype_source \
             FROM records WHERE id = ?1",
            params![id.raw()],
            |row| {
                Ok(RecordHead {
                    deleted_at: row.get(0)?,
                    first_player_id: row.get(1)?,
                    second_player_id: row.get(2)?,
                    first_deck_version_id: row.get(3)?,
                    second_deck_version_id: row.get(4)?,
                    first_class: row.get(5)?,
                    second_class: row.get(6)?,
                    match_kind: row.get(7)?,
                    played_at: row.get(8)?,
                    memo: row.get(9)?,
                    name: row.get(10)?,
                    first_archetype_id: row.get(11)?,
                    first_variant_id: row.get(12)?,
                    first_archetype_source: row.get(13)?,
                    second_archetype_id: row.get(14)?,
                    second_variant_id: row.get(15)?,
                    second_archetype_source: row.get(16)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("{db}: {error}"))?
        .ok_or_else(|| format!("{db}: no record {id}"))
}

/// ごみ箱の記録への書き込みを断る。
fn live_record(db: &str, id: RecordId, head: &RecordHead) -> Result<(), String> {
    if head.deleted_at.is_some() {
        return Err(format!(
            "{db}: record {id} is in the trash; restore it first"
        ));
    }
    Ok(())
}

/// 席のクラスの語を `Class` に戻す。`?`・`!` と空は `None`。
fn seat_class(word: Option<&str>) -> Option<Class> {
    word.and_then(class_from_word)
}

/// 席の語。
fn seat_word(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "first",
        Seat::Second => "second",
    }
}

/// 結んだデッキの版が属するデッキのクラス。無い版と知らない語はエラー。
fn version_class(
    connection: &Connection,
    db: &str,
    version: DeckVersionId,
) -> Result<Class, String> {
    let class: Option<String> = connection
        .query_row(
            "SELECT d.class FROM deck_versions v JOIN decks d ON d.id = v.deck_id \
             WHERE v.id = ?1",
            params![version.raw()],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("{db}: {error}"))?;
    let Some(class) = class else {
        return Err(format!("{db}: no deck version {version}"));
    };
    class_from_word(&class)
        .ok_or_else(|| format!("{db}: deck version {version} has an unknown class `{class}`"))
}

/// 書き換え後の原文、結んだデッキ、席に付けたアーキタイプのクラスに食い違いがあれば断る。
/// 原文の席のクラスが `?`・`!` なら、デッキとアーキタイプのクラスだけを比べる。
fn check_bound_deck_classes(
    db: &str,
    connection: &Connection,
    id: RecordId,
    values: &SearchValues,
) -> Result<(), String> {
    let head = record_head(connection, db, id)?;
    for seat in [Seat::First, Seat::Second] {
        let written = seat_class_of(values.seats[seat.index()].class);
        let version = match seat {
            Seat::First => head.first_deck_version_id,
            Seat::Second => head.second_deck_version_id,
        };
        let bound = version
            .map(|version| version_class(connection, db, DeckVersionId::new(version)))
            .transpose()?;
        let chosen = head
            .seat_state(connection, db, id, seat)?
            .class(connection, db)?;
        ensure_same_class(db, id, seat, written, bound, chosen)?;
    }
    Ok(())
}

/// 原文の席のクラス・結んだデッキのクラス・席に書いたアーキタイプのクラスは、分かっているものが全部一致する。
fn ensure_same_class(
    db: &str,
    id: RecordId,
    seat: Seat,
    written: Option<Class>,
    bound: Option<Class>,
    chosen: Option<Class>,
) -> Result<(), String> {
    let known: Vec<Class> = [written, bound, chosen].into_iter().flatten().collect();
    let Some(&first) = known.first() else {
        return Ok(());
    };
    if known.iter().all(|&class| class == first) {
        return Ok(());
    }
    let names: Vec<&str> = known.iter().map(|&class| class_name(class)).collect();
    Err(format!(
        "{db}: record {id} has conflicting classes for its {} seat: `{}`",
        seat_word(seat),
        names.join("`, `")
    ))
}

/// 検索の欄の席のクラスが具体的なら、そのクラス。
fn seat_class_of(class: SeatClass) -> Option<Class> {
    match class {
        SeatClass::Class(class) => Some(class),
        SeatClass::Hidden | SeatClass::Unread => None,
    }
}

/// 原文を読み、正規形に直す。読めなければエラー。
fn canonical_record(text: &str) -> Result<(Record, String), String> {
    let record = parse_record(text).map_err(|error| error.to_string())?;
    let canonical = write_record(&record);
    Ok((record, canonical))
}

/// 検索の欄。原文から作る。作り方を変えたら版を上げる。
struct SearchValues {
    hash: Hash,
    kind: RecordKind,
    format: FormatKind,
    card_set: u32,
    revision: u32,
    seats: [RecordSeat; 2],
    viewpoint: Viewpoint,
    result: ResultValue,
    steps: u32,
    turns: u32,
    from: Option<Origin>,
}

impl SearchValues {
    fn of(record: &Record) -> Result<Self, String> {
        let mut turns = 0usize;
        for line in &record.body {
            if matches!(line.row, Row::Turn(_)) {
                turns += 1;
            }
        }
        let steps = u32::try_from(cardsim_record::move_count(record))
            .map_err(|_| "the record has too many steps".to_string())?;
        let turns =
            u32::try_from(turns).map_err(|_| "the record has too many turns".to_string())?;
        let seat = |index: usize| RecordSeat {
            player: record.seats[index].value.player.clone(),
            agent: record.seats[index].value.agent.clone(),
            deck_name: record.decks[index].deck.name().map(str::to_string),
            class: record.seats[index].value.class,
        };
        Ok(Self {
            hash: record_hash(record),
            kind: record.kind,
            format: record.format.value.kind,
            card_set: u32::from(record.format.value.environment.card_set.number()),
            revision: u32::from(record.format.value.environment.revision),
            seats: [seat(0), seat(1)],
            viewpoint: record.viewpoint.value,
            result: record.result.value.value,
            steps,
            turns,
            from: record.from.as_ref().map(|origin| origin.value),
        })
    }
}

/// 版2の記録と仮定のシートを、見出しの `format` の行と新しい検索の欄に作り直す。
///
/// 版2の記録はどれもローテーションで、見出しは形式の語を持たない。
/// 見出しを `format rotation environment:<弾>.<リビジョン>` に直す。
/// 記録のハッシュは見出しが変わるので変わりうる。
/// `from` と仮定のシートの `record` は、直した後のハッシュに書き換える。
///
/// この段の後には必ず版3から4の段が続くので、この段で読む原文は先に席のクラスの形へ直す [`move_class_to_seat`]。
/// 済んだ段の原文を今の文法で読むための前処理で、この段の出力は続く段を当てても変わらない。
pub(crate) fn upgrade_records(transaction: &rusqlite::Transaction<'_>) -> Result<(), String> {
    let (rows, old_hash_by_id) = record_rows(transaction)?;
    let mut base = Vec::with_capacity(rows.len());
    for (id, text, _) in &rows {
        base.push(move_class_to_seat(&upgrade_header(text), Some(*id))?);
    }
    let (texts, hashes) = settle_from_hashes(&rows, &base)?;
    for ((id, _, old_hash), text) in rows.iter().zip(&texts) {
        let record = parse_record(text).map_err(|error| format!("record {old_hash}: {error}"))?;
        let canonical = write_record(&record);
        let values = SearchValues::of(&record)?;
        update_migrated_row(transaction, *id, &canonical, &values, "environment")?;
    }
    update_guess_hashes(transaction, &old_hash_by_id, &hashes, |text| {
        move_class_to_seat(&upgrade_header(text), None)
    })
}

/// 版3の記録と仮定のシートを、区画の `class` を席のクラスに移した形にし、検索の欄を作り直す。
///
/// 区画に `class` の無い記録は、観測の記録なら `?` にし、再現できる記録ならその記録のIDを出してエラーにする。
/// 見出しが変わってハッシュが変わるので、`from` と仮定のシートの `record` も、版2から3の段と同じやり方で書き換える。
pub(crate) fn upgrade_seat_classes(transaction: &rusqlite::Transaction<'_>) -> Result<(), String> {
    let (rows, old_hash_by_id) = record_rows(transaction)?;
    let mut base = Vec::with_capacity(rows.len());
    for (id, text, _) in &rows {
        base.push(move_class_to_seat(&upgrade_format_line(text), Some(*id))?);
    }
    let (texts, hashes) = settle_from_hashes(&rows, &base)?;
    for ((id, _, old_hash), text) in rows.iter().zip(&texts) {
        let record = parse_record(text).map_err(|error| format!("record {old_hash}: {error}"))?;
        let canonical = write_record(&record);
        let values = SearchValues::of(&record)?;
        update_migrated_row(transaction, *id, &canonical, &values, "environment")?;
    }
    update_guess_hashes(transaction, &old_hash_by_id, &hashes, |text| {
        move_class_to_seat(&upgrade_format_line(text), None)
    })
}

/// 版5の記録と仮定のシートの `format` の行を `environment:<弾>.<リビジョン>` に直し、検索の欄を作り直す。
///
/// 見出しが変わってハッシュが変わるので、`from` と仮定のシートの `record` も書き換える。
pub(crate) fn upgrade_environments(transaction: &rusqlite::Transaction<'_>) -> Result<(), String> {
    let (rows, old_hash_by_id) = record_rows(transaction)?;
    let mut base = Vec::with_capacity(rows.len());
    for (_, text, _) in &rows {
        base.push(upgrade_format_line(text));
    }
    let (texts, hashes) = settle_from_hashes(&rows, &base)?;
    for ((id, _, old_hash), text) in rows.iter().zip(&texts) {
        let record = parse_record(text).map_err(|error| format!("record {old_hash}: {error}"))?;
        let canonical = write_record(&record);
        let values = SearchValues::of(&record)?;
        update_migrated_row(transaction, *id, &canonical, &values, "card_set")?;
    }
    update_guess_hashes(transaction, &old_hash_by_id, &hashes, |text| {
        Ok(upgrade_format_line(text))
    })
}

/// 版10の記録の `steps` を、原文から選択とエクストラPPの有効化を数えない手数に数え直す。
///
/// 原文は変えず、検索の欄の `steps` だけを書き換える。
/// 読めない原文があれば、その記録のIDを出して段を止める。
pub(crate) fn upgrade_move_counts(transaction: &rusqlite::Transaction<'_>) -> Result<(), String> {
    let rows: Vec<(i64, String)> = {
        let mut statement = transaction
            .prepare("SELECT id, text FROM records ORDER BY id")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?
    };
    for (id, text) in rows {
        let record = parse_record(&text).map_err(|error| format!("record {id}: {error}"))?;
        let steps = u32::try_from(cardsim_record::move_count(&record))
            .map_err(|_| format!("record {id} has too many steps"))?;
        transaction
            .execute(
                "UPDATE records SET steps = ?1 WHERE id = ?2",
                params![steps, id],
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// 移行する記録の並び：`(id, 原文, 保存してあるハッシュ)`。
type RecordRows = Vec<(i64, String, String)>;

/// 保存してあるハッシュから、直した後のハッシュへの対応。
type SettledHashes = BTreeMap<String, String>;

/// 移行する記録の `RecordRows` と、IDから保存してあるハッシュへの対応。
fn record_rows(
    transaction: &rusqlite::Transaction<'_>,
) -> Result<(RecordRows, BTreeMap<i64, String>), String> {
    let rows: RecordRows = {
        let mut statement = transaction
            .prepare("SELECT id, text, hash FROM records ORDER BY id")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?
    };
    let mut old_hash_by_id = BTreeMap::new();
    for (id, _, old_hash) in &rows {
        old_hash_by_id.insert(*id, old_hash.clone());
    }
    Ok((rows, old_hash_by_id))
}

/// 直した原文のハッシュを、`from` の指す先が落ち着くまで直す。
///
/// 戻り値は、直した原文の並びと、保存してあったハッシュから直した後のハッシュへの対応。
fn settle_from_hashes(
    rows: &RecordRows,
    base: &[String],
) -> Result<(Vec<String>, SettledHashes), String> {
    // 見出しと席を直したハッシュから始め、`from` の指す先のハッシュが落ち着くまで直す。
    // `from` は直しただけの原文に毎回当てる（前の回に直したハッシュを引き継がない）。
    let mut hashes: SettledHashes = BTreeMap::new();
    for ((_, _, old_hash), text) in rows.iter().zip(base) {
        let record = parse_record(text).map_err(|error| format!("record {old_hash}: {error}"))?;
        hashes.insert(old_hash.clone(), record_hash(&record).to_string());
    }
    let mut texts = base.to_vec();
    for _ in 0..=rows.len() {
        let mut next = BTreeMap::new();
        let mut replaced = Vec::with_capacity(base.len());
        for ((_, _, old_hash), text) in rows.iter().zip(base) {
            let text = replace_from(text, &hashes);
            let record =
                parse_record(&text).map_err(|error| format!("record {old_hash}: {error}"))?;
            next.insert(old_hash.clone(), record_hash(&record).to_string());
            replaced.push(text);
        }
        texts = replaced;
        if next == hashes {
            break;
        }
        hashes = next;
    }
    // 直した原文のハッシュに揃える。
    hashes.clear();
    for ((_, _, old_hash), text) in rows.iter().zip(&texts) {
        let record = parse_record(text).map_err(|error| format!("record {old_hash}: {error}"))?;
        hashes.insert(old_hash.clone(), record_hash(&record).to_string());
    }
    Ok((texts, hashes))
}

/// 仮定のシートの `record` を、結んだ記録の直した後のハッシュに合わせる。
/// `upgrade` は仮定のシートの原文を先に今の形へ直す関数。
fn update_guess_hashes(
    transaction: &rusqlite::Transaction<'_>,
    old_hash_by_id: &BTreeMap<i64, String>,
    hashes: &BTreeMap<String, String>,
    upgrade: impl Fn(&str) -> Result<String, String>,
) -> Result<(), String> {
    let guesses: Vec<(i64, i64, String)> = {
        let mut statement = transaction
            .prepare("SELECT id, record_id, text FROM guesses ORDER BY id")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?
    };
    for (id, record_id, text) in guesses {
        let Some(old_hash) = old_hash_by_id.get(&record_id) else {
            return Err(format!("guess {id} names a missing record {record_id}"));
        };
        let Some(new_hash) = hashes.get(old_hash) else {
            return Err(format!("record {record_id} has no hash"));
        };
        let text = replace_guess_record(&upgrade(&text)?, new_hash);
        let guess = parse_guess(&text).map_err(|error| format!("guess {id}: {error}"))?;
        let canonical = write_guess(&guess);
        transaction
            .execute(
                "UPDATE guesses SET text = ?1 WHERE id = ?2",
                params![canonical, id],
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// 記録と仮定のシートのデッキの区画にある `class` の行を、席の `class` に移す。
///
/// 版3の原文は席に `class` を持たず、区画に `class` を持つ。
/// 席の行に `class:` が既にあればそのままにし、区画の行だけを落とす（前の段で移した原文に当てても変わらない）。
/// 区画に `class` の無い席は、観測の記録なら `?` にし、再現できる記録ならエラーにする。
/// 仮定のシートは席を持たないので、区画の行を落とすだけ。
/// `record` は記録のIDで、仮定のシートは `None`。
fn move_class_to_seat(text: &str, record: Option<i64>) -> Result<String, String> {
    let kind = old_record_kind(text).ok_or_else(|| {
        let name = record.map_or_else(|| "the guess".to_string(), |id| format!("record {id}"));
        format!("{name} has no known header")
    })?;
    let mut classes: [Option<Class>; 2] = [None, None];
    let mut section = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("deck ") {
            section = section_of(rest);
        } else if line == "end-deck" {
            section = None;
        } else if let Some(seat) = section {
            if let Some(class) = class_word_of(line).and_then(class_of_word) {
                classes[seat] = Some(class);
            }
        }
    }
    let mut out = String::new();
    let mut section = None;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if let Some(rest) = line.strip_prefix("deck ") {
            section = section_of(rest);
            out.push_str(line);
            continue;
        }
        if section.is_some() && class_word_of(line).is_some() {
            continue;
        }
        if line == "end-deck" {
            section = None;
            out.push_str(line);
            continue;
        }
        let seat = if line.starts_with("seat first ") {
            Some(Seat::First)
        } else if line.starts_with("seat second ") {
            Some(Seat::Second)
        } else {
            None
        };
        let Some(seat) = seat else {
            out.push_str(line);
            continue;
        };
        if words(line).iter().any(|word| word.starts_with("class:")) {
            out.push_str(line);
            continue;
        }
        let word = match (kind, classes[seat.index()]) {
            (_, Some(class)) => class_name(class).to_string(),
            (OldRecordKind::Observed, None) => "?".to_string(),
            (OldRecordKind::Full, None) => {
                let id = record.expect("a concrete record has an id");
                let seat = if seat == Seat::First {
                    "first"
                } else {
                    "second"
                };
                return Err(format!("record {id} has no class for its {seat} seat"));
            }
            (OldRecordKind::Guess, None) => {
                return Err("a guess sheet has no seat".to_string());
            }
        };
        out.push_str(&append_word(line, &format!("class:{word}")));
    }
    Ok(out)
}

/// 原文の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OldRecordKind {
    Full,
    Observed,
    Guess,
}

/// `kamo` の行の語から原文の種類を読む。注釈だけの行が前に置けるので、行の名前で探す。
fn old_record_kind(text: &str) -> Option<OldRecordKind> {
    for line in text.lines() {
        let parts: Vec<&str> = line.split(' ').collect();
        if parts.first() != Some(&"kamo") {
            continue;
        }
        return match (parts.get(2), parts.get(3)) {
            (Some(&"record"), Some(&"full")) => Some(OldRecordKind::Full),
            (Some(&"record"), Some(&"observed")) => Some(OldRecordKind::Observed),
            (Some(&"guess"), _) => Some(OldRecordKind::Guess),
            _ => None,
        };
    }
    None
}

/// `deck <席> source:<出どころ>` の席。
fn section_of(rest: &str) -> Option<usize> {
    match rest.split(' ').next()? {
        "first" => Some(Seat::First.index()),
        "second" => Some(Seat::Second.index()),
        _ => None,
    }
}

/// 区画の `class` の行の語。`class` の行でなければ `None`。
fn class_word_of(line: &str) -> Option<&str> {
    line.strip_prefix("class ")?.split(' ').next()
}

/// 区画の `class` の語をクラスに直す。ニュートラル（リーダーになれない）と知らない語は `None`。
fn class_of_word(word: &str) -> Option<Class> {
    class_from_word(word).filter(|class| *class != Class::Neutral)
}

/// 行の自由な注釈より前を語に分ける。文字列と生成の注釈の中では区切らない。
fn words(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut index = 0;
    let mut state = WordState::Normal;
    while index < bytes.len() {
        match state {
            WordState::Normal => match bytes[index] {
                b' ' => {
                    if start < index {
                        out.push(&line[start..index]);
                    }
                    start = index + 1;
                }
                b'"' => state = WordState::String,
                b'[' => state = WordState::Annotation,
                b';' => {
                    if start < index {
                        out.push(&line[start..index]);
                    }
                    return out;
                }
                _ => {}
            },
            WordState::String => match bytes[index] {
                b'\\' => index += 1,
                b'"' => state = WordState::Normal,
                _ => {}
            },
            WordState::Annotation => match bytes[index] {
                b'\\' => index += 1,
                b']' => state = WordState::Normal,
                _ => {}
            },
        }
        index += 1;
    }
    if start < bytes.len() {
        out.push(&line[start..]);
    }
    out
}

/// 語を分けるときの、字句の状態。
#[derive(Clone, Copy)]
enum WordState {
    Normal,
    String,
    Annotation,
}

/// 行の終わりの自由な注釈の前に語を足す。注釈が無ければ行の終わりに足す。
fn append_word(line: &str, word: &str) -> String {
    match comment_start(line) {
        Some(index) => format!("{} {} {}", line[..index].trim_end(), word, &line[index..]),
        None => format!("{} {}", line.trim_end(), word),
    }
}

/// 自由な注釈の `;` の位置。文字列と生成の注釈の中の `;` は数えない。
fn comment_start(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut index = 0;
    let mut state = WordState::Normal;
    while index < bytes.len() {
        match state {
            WordState::Normal => match bytes[index] {
                b'"' => state = WordState::String,
                b'[' => state = WordState::Annotation,
                b';' => return Some(index),
                _ => {}
            },
            WordState::String => match bytes[index] {
                b'\\' => index += 1,
                b'"' => state = WordState::Normal,
                _ => {}
            },
            WordState::Annotation => match bytes[index] {
                b'\\' => index += 1,
                b']' => state = WordState::Normal,
                _ => {}
            },
        }
        index += 1;
    }
    None
}

/// 見出しの `version` の行を `format rotation` に直す。ほかの行は変えない。
///
/// `version` の行の前には注釈だけの行が置けるので、行の番号ではなく行の名前で探す。
/// 語と注釈は `cardsim-kamo` の字句の読み手に任せ、`format` の行と同じ規則で直す。
fn upgrade_header(text: &str) -> String {
    let mut out = String::new();
    let mut upgraded = false;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if !upgraded && let Some(rest) = line.strip_prefix("version ") {
            let line = format!("format rotation {rest}");
            match cardsim_kamo::rewrite_old_format_line(&line) {
                Some(rewritten) => out.push_str(&rewritten),
                None => {
                    out.push_str("format rotation ");
                    out.push_str(rest);
                }
            }
            upgraded = true;
        } else {
            out.push_str(line);
        }
    }
    out
}

/// `format` の行を `environment:<弾>.<リビジョン>` に直す。ほかの行は変えない。
///
/// 版5→6の段の書き換えで、版3→4の段が原文を今の文法で読む前処理にも使う。もう一度当てても変わらない。
/// 語と注釈は `cardsim-kamo` の字句の読み手に任せ、注釈の中の字は変えない。
fn upgrade_format_line(text: &str) -> String {
    let mut out = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        match cardsim_kamo::rewrite_old_format_line(line) {
            Some(rewritten) => out.push_str(&rewritten),
            None => out.push_str(line),
        }
    }
    out
}

/// `from` の行の `record:<ハッシュ>` を、直した後のハッシュに置き換える。
fn replace_from(text: &str, hashes: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if line.starts_with("from ") {
            for (index, word) in line.split(' ').enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                match word
                    .strip_prefix("record:")
                    .and_then(|hash| hashes.get(hash))
                {
                    Some(hash) => {
                        out.push_str("record:");
                        out.push_str(hash);
                    }
                    None => out.push_str(word),
                }
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// 仮定のシートの `record` の行のハッシュを、直した後のハッシュに置き換える。
///
/// `record` の行の前にも注釈だけの行が置けるので、行の番号ではなく行の名前で探す。
fn replace_guess_record(text: &str, hash: &str) -> String {
    let mut out = String::new();
    let mut replaced = false;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if !replaced && let Some(rest) = line.strip_prefix("record ") {
            out.push_str("record ");
            out.push_str(hash);
            if let Some((_, tail)) = rest.split_once(' ') {
                out.push(' ');
                out.push_str(tail);
            }
            replaced = true;
        } else {
            out.push_str(line);
        }
    }
    out
}

/// 移行した記録の検索の欄を書き直す。`original_text` と時刻は変えない。
///
/// `card_set_column` はこの段の時点の弾の列の名前（列を変える前は `environment`、後は `card_set`）。
fn update_migrated_row(
    transaction: &rusqlite::Transaction<'_>,
    id: i64,
    text: &str,
    values: &SearchValues,
    card_set_column: &str,
) -> Result<(), String> {
    let [first, second] = &values.seats;
    let sql = format!(
        "UPDATE records SET
             text = ?1, hash = ?2, kind = ?3, format = ?4, {card_set_column} = ?5, revision = ?6,
             limits = ?7, first_player = ?8, first_agent = ?9, first_deck_name = ?10,
             first_class = ?11, second_player = ?12, second_agent = ?13,
             second_deck_name = ?14, second_class = ?15, viewpoint = ?16, result = ?17,
             steps = ?18, turns = ?19, from_hash = ?20, from_step = ?21
         WHERE id = ?22"
    );
    transaction
        .execute(
            &sql,
            params![
                text,
                values.hash.to_string(),
                values.kind.word(),
                values.format.as_str(),
                i64::from(values.card_set),
                i64::from(values.revision),
                values
                    .format
                    .limits()
                    .map(|limits| i64::from(limits.serial)),
                first.player,
                first.agent,
                first.deck_name,
                first.class.word(),
                second.player,
                second.agent,
                second.deck_name,
                second.class.word(),
                viewpoint_word(values.viewpoint),
                result_word(values.result),
                i64::from(values.steps),
                i64::from(values.turns),
                values.from.map(|origin| origin.record.to_string()),
                values.from.map(|origin| i64::from(origin.step)),
                id,
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// 記録を指す行（仮定のシート・タグ）を消す。`record` が `None` なら、ごみ箱の記録の分を全部消す。
///
/// `records` の行は呼ぶ側が消す。プレイヤーとデッキは記録の行が指す先で、消さない。
fn delete_record_rows(
    transaction: &Transaction<'_>,
    db: &str,
    record: Option<RecordId>,
) -> Result<(), String> {
    let condition = match record {
        Some(_) => "record_id = ?1",
        None => "record_id IN (SELECT id FROM records WHERE deleted_at IS NOT NULL)",
    };
    for table in ["guesses", "record_tags"] {
        let sql = format!("DELETE FROM {table} WHERE {condition}");
        let result = match record {
            Some(id) => transaction.execute(&sql, params![id.raw()]),
            None => transaction.execute(&sql, []),
        };
        result.map_err(|error| format!("{db}: {error}"))?;
    }
    Ok(())
}

/// 表に記録の行を1つ入れる。
fn insert_row(
    transaction: &rusqlite::Transaction<'_>,
    text: &str,
    values: &SearchValues,
) -> Result<RecordId, String> {
    let now = unix_seconds();
    let [first, second] = &values.seats;
    transaction
        .execute(
            "INSERT INTO records (
                 text, original_text, added_at, updated_at, hash, kind, format, card_set,
                 revision, limits, first_player, first_agent, first_deck_name, first_class,
                 second_player, second_agent, second_deck_name, second_class, viewpoint, result,
                 steps, turns, from_hash, from_step
             ) VALUES (
                 ?1, NULL, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                 ?16, ?17, ?18, ?19, ?20, ?21, ?22
             )",
            params![
                text,
                now,
                values.hash.to_string(),
                values.kind.word(),
                values.format.as_str(),
                i64::from(values.card_set),
                i64::from(values.revision),
                values
                    .format
                    .limits()
                    .map(|limits| i64::from(limits.serial)),
                first.player,
                first.agent,
                first.deck_name,
                first.class.word(),
                second.player,
                second.agent,
                second.deck_name,
                second.class.word(),
                viewpoint_word(values.viewpoint),
                result_word(values.result),
                i64::from(values.steps),
                i64::from(values.turns),
                values.from.map(|origin| origin.record.to_string()),
                values.from.map(|origin| i64::from(origin.step)),
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(RecordId(transaction.last_insert_rowid()))
}

/// 表の記録の行を書き換える。検索の欄も作り直す。
fn update_row(
    transaction: &rusqlite::Transaction<'_>,
    id: RecordId,
    text: &str,
    original_text: &str,
    values: &SearchValues,
) -> Result<(), String> {
    let [first, second] = &values.seats;
    transaction
        .execute(
            "UPDATE records SET
                 text = ?1, original_text = ?2, updated_at = ?3, hash = ?4, kind = ?5,
                 format = ?6, card_set = ?7, revision = ?8, limits = ?9, first_player = ?10,
                 first_agent = ?11, first_deck_name = ?12, first_class = ?13,
                 second_player = ?14, second_agent = ?15, second_deck_name = ?16,
                 second_class = ?17, viewpoint = ?18, result = ?19, steps = ?20, turns = ?21,
                 from_hash = ?22, from_step = ?23
             WHERE id = ?24",
            params![
                text,
                original_text,
                unix_seconds(),
                values.hash.to_string(),
                values.kind.word(),
                values.format.as_str(),
                i64::from(values.card_set),
                i64::from(values.revision),
                values
                    .format
                    .limits()
                    .map(|limits| i64::from(limits.serial)),
                first.player,
                first.agent,
                first.deck_name,
                first.class.word(),
                second.player,
                second.agent,
                second.deck_name,
                second.class.word(),
                viewpoint_word(values.viewpoint),
                result_word(values.result),
                i64::from(values.steps),
                i64::from(values.turns),
                values.from.map(|origin| origin.record.to_string()),
                values.from.map(|origin| i64::from(origin.step)),
                id.0,
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// 表の1行を読んだ値。
struct RawRecord {
    id: i64,
    added_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
    hash: String,
    kind: String,
    format: String,
    card_set: i64,
    revision: i64,
    limits: Option<i64>,
    first_player: String,
    first_agent: String,
    first_deck_name: Option<String>,
    first_class: Option<String>,
    second_player: String,
    second_agent: String,
    second_deck_name: Option<String>,
    second_class: Option<String>,
    viewpoint: String,
    result: String,
    steps: i64,
    turns: i64,
    from_hash: Option<String>,
    from_step: Option<i64>,
    first_player_id: Option<i64>,
    second_player_id: Option<i64>,
    first_deck_version_id: Option<i64>,
    second_deck_version_id: Option<i64>,
    match_kind: String,
    played_at: Option<i64>,
    memo: String,
    name: String,
    first_archetype_id: Option<i64>,
    first_variant_id: Option<i64>,
    first_archetype_source: String,
    second_archetype_id: Option<i64>,
    second_variant_id: Option<i64>,
    second_archetype_source: String,
    text: String,
    original_text: Option<String>,
}

impl RawRecord {
    /// `SEARCH_COLUMNS` を読む。
    fn read_search(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let mut record = Self::read(row)?;
        record.text = String::new();
        Ok(record)
    }

    /// `SEARCH_COLUMNS` と、それに続く `text`・`original_text` を読む。
    fn read_full(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let mut record = Self::read(row)?;
        record.text = row.get(38)?;
        record.original_text = row.get(39)?;
        Ok(record)
    }

    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            added_at: row.get(1)?,
            updated_at: row.get(2)?,
            deleted_at: row.get(3)?,
            hash: row.get(4)?,
            kind: row.get(5)?,
            format: row.get(6)?,
            card_set: row.get(7)?,
            revision: row.get(8)?,
            limits: row.get(9)?,
            first_player: row.get(10)?,
            first_agent: row.get(11)?,
            first_deck_name: row.get(12)?,
            first_class: row.get(13)?,
            second_player: row.get(14)?,
            second_agent: row.get(15)?,
            second_deck_name: row.get(16)?,
            second_class: row.get(17)?,
            viewpoint: row.get(18)?,
            result: row.get(19)?,
            steps: row.get(20)?,
            turns: row.get(21)?,
            from_hash: row.get(22)?,
            from_step: row.get(23)?,
            first_player_id: row.get(24)?,
            second_player_id: row.get(25)?,
            first_deck_version_id: row.get(26)?,
            second_deck_version_id: row.get(27)?,
            match_kind: row.get(28)?,
            played_at: row.get(29)?,
            memo: row.get(30)?,
            name: row.get(31)?,
            first_archetype_id: row.get(32)?,
            first_variant_id: row.get(33)?,
            first_archetype_source: row.get(34)?,
            second_archetype_id: row.get(35)?,
            second_variant_id: row.get(36)?,
            second_archetype_source: row.get(37)?,
            text: String::new(),
            original_text: None,
        })
    }

    fn entry(self, db: &str, ids: &ArchetypeIds) -> Result<RecordEntry, String> {
        let error =
            |field: &str, value: &str| format!("{db}: record {} has {field} `{value}`", self.id);
        let hash = parse_hash(&self.hash).ok_or_else(|| error("hash", &self.hash))?;
        let kind = record_kind(&self.kind).ok_or_else(|| error("kind", &self.kind))?;
        let format =
            format_kind(&self.format, self.limits).ok_or_else(|| error("format", &self.format))?;
        let card_set = u32::try_from(self.card_set)
            .map_err(|_| format!("{db}: record {} has card set {}", self.id, self.card_set))?;
        let revision = u32::try_from(self.revision)
            .map_err(|_| format!("{db}: record {} has revision {}", self.id, self.revision))?;
        let class = |word: Option<&str>| -> Result<SeatClass, String> {
            let word = word.ok_or_else(|| format!("{db}: record {} has no class", self.id))?;
            match word {
                "?" => Ok(SeatClass::Hidden),
                "!" => Ok(SeatClass::Unread),
                _ => match class_from_word(word) {
                    Some(Class::Neutral) => Err(format!(
                        "{db}: record {} has the neutral class, which a leader cannot have",
                        self.id
                    )),
                    Some(class) => Ok(SeatClass::Class(class)),
                    None => Err(format!("{db}: record {} has class `{word}`", self.id)),
                },
            }
        };
        let steps = u32::try_from(self.steps)
            .map_err(|_| format!("{db}: record {} has steps {}", self.id, self.steps))?;
        let turns = u32::try_from(self.turns)
            .map_err(|_| format!("{db}: record {} has turns {}", self.id, self.turns))?;
        let match_kind = MatchKind::from_word(&self.match_kind)
            .ok_or_else(|| error("match kind", &self.match_kind))?;
        let from = match (self.from_hash.as_deref(), self.from_step) {
            (Some(hash), Some(step)) => {
                let record = parse_hash(hash).ok_or_else(|| error("from hash", hash))?;
                let step = u32::try_from(step)
                    .map_err(|_| format!("{db}: record {} has from step {step}", self.id))?;
                Some(Origin { record, step })
            }
            (None, None) => None,
            _ => {
                return Err(format!(
                    "{db}: record {} has only one of from hash and from step",
                    self.id
                ));
            }
        };
        let seat_archetypes = [
            parse_seat_state(
                db,
                RecordId(self.id),
                Seat::First,
                &self.first_archetype_source,
                self.first_archetype_id,
                self.first_variant_id,
                ids,
            )?,
            parse_seat_state(
                db,
                RecordId(self.id),
                Seat::Second,
                &self.second_archetype_source,
                self.second_archetype_id,
                self.second_variant_id,
                ids,
            )?,
        ];
        Ok(RecordEntry {
            id: RecordId(self.id),
            hash,
            kind,
            format,
            card_set,
            revision,
            seats: [
                RecordSeat {
                    player: self.first_player,
                    agent: self.first_agent,
                    deck_name: self.first_deck_name,
                    class: class(self.first_class.as_deref())?,
                },
                RecordSeat {
                    player: self.second_player,
                    agent: self.second_agent,
                    deck_name: self.second_deck_name,
                    class: class(self.second_class.as_deref())?,
                },
            ],
            player_ids: [
                self.first_player_id.map(PlayerId::new),
                self.second_player_id.map(PlayerId::new),
            ],
            deck_version_ids: [
                self.first_deck_version_id.map(DeckVersionId::new),
                self.second_deck_version_id.map(DeckVersionId::new),
            ],
            seat_archetypes,
            match_kind,
            played_at: self.played_at,
            tags: Vec::new(),
            memo: self.memo,
            name: self.name,
            viewpoint: viewpoint_from_word(&self.viewpoint)
                .ok_or_else(|| error("viewpoint", &self.viewpoint))?,
            result: result_from_word(&self.result).ok_or_else(|| error("result", &self.result))?,
            steps,
            turns,
            from,
            added_at: self.added_at,
            updated_at: self.updated_at,
            deleted_at: self.deleted_at,
        })
    }
}

/// 16桁の16進の記録のハッシュ。
fn parse_hash(word: &str) -> Option<Hash> {
    if word.len() != 16 {
        return None;
    }
    u64::from_str_radix(word, 16).ok().map(Hash::new)
}

fn record_kind(word: &str) -> Option<RecordKind> {
    match word {
        "full" => Some(RecordKind::Full),
        "observed" => Some(RecordKind::Observed),
        _ => None,
    }
}

fn viewpoint_word(value: Viewpoint) -> &'static str {
    match value {
        Viewpoint::Nobody => "none",
        Viewpoint::First => "first",
        Viewpoint::Second => "second",
    }
}

fn viewpoint_from_word(word: &str) -> Option<Viewpoint> {
    match word {
        "none" => Some(Viewpoint::Nobody),
        "first" => Some(Viewpoint::First),
        "second" => Some(Viewpoint::Second),
        _ => None,
    }
}

fn result_word(value: ResultValue) -> &'static str {
    match value {
        ResultValue::FirstWins => "first-wins",
        ResultValue::SecondWins => "second-wins",
        ResultValue::Draw => "draw",
        ResultValue::Unfinished => "unfinished",
        ResultValue::Unknown => "unknown",
    }
}

fn result_from_word(word: &str) -> Option<ResultValue> {
    match word {
        "first-wins" => Some(ResultValue::FirstWins),
        "second-wins" => Some(ResultValue::SecondWins),
        "draw" => Some(ResultValue::Draw),
        "unfinished" => Some(ResultValue::Unfinished),
        "unknown" => Some(ResultValue::Unknown),
        _ => None,
    }
}

/// 記録のタグ。文字列の昇順。
fn record_tags(connection: &Connection, record: i64) -> Result<Vec<String>, String> {
    let mut statement = connection
        .prepare("SELECT tag FROM record_tags WHERE record_id = ?1 ORDER BY tag")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![record], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    let mut tags = Vec::new();
    for tag in rows {
        tags.push(tag.map_err(|error| error.to_string())?);
    }
    Ok(tags)
}

/// `condition` を満たす記録のタグをまとめて読み、記録IDごとに束ねる。
fn record_tags_by_record(
    connection: &Connection,
    condition: &str,
) -> Result<BTreeMap<i64, Vec<String>>, String> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT t.record_id, t.tag FROM record_tags t \
             JOIN records r ON r.id = t.record_id WHERE {condition} ORDER BY t.record_id, t.tag"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut tags: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for row in rows {
        let (record, tag) = row.map_err(|error| error.to_string())?;
        tags.entry(record).or_default().push(tag);
    }
    Ok(tags)
}
