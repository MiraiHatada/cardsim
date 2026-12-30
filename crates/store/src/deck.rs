//! デッキの表と、デッキの版の表。
//!
//! デッキは名前・クラス・メモ・タグを持ち、中身は変えられない版として持つ。
//! 最新の版は、そのデッキの版のうち番号が最大のもの。

use std::collections::BTreeSet;
use std::fmt;

use cardsim_core::{CardId, Class};
use cardsim_kamo::{Annotated, Annotations, CardEntry, DeckBody, DeckFile, class_name};
use cardsim_loadout::{DeckList, Environment, Format, FormatKind, LimitId};
use rusqlite::{Connection, OptionalExtension, params};

use crate::archetype::{ArchetypeId, ArchetypeIds, DeckArchetype, VariantId};
use crate::open::{StoreRead, StoreWrite, UserStore, unix_seconds};

/// デッキの変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeckId(i64);

impl DeckId {
    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for DeckId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// デッキの版の変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeckVersionId(i64);

impl DeckVersionId {
    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for DeckVersionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// 表に書くデッキ1件。
/// 名前・クラス・形式・カードの行は呼んだ側が確定した値。
#[derive(Clone, Copy, Debug)]
pub struct NewDeck<'a> {
    /// 取り込むときに確定したデッキ名。空にしない。
    pub name: &'a str,
    /// デッキのクラス。省けない。
    pub class: Class,
    /// 取り込むときに確定した形式。
    /// 形式の語は目当ての形式、環境と一覧の連番は組んだときの環境。
    /// 省けない。
    pub format: Format,
    /// カードの行。カードIDの昇順で、同じIDを2度書かない。
    pub cards: &'a [CardEntry],
}

/// DBのデッキ1件。表の行と、最新の版の中身から戻した `.damo` の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredDeck {
    pub id: DeckId,
    /// 名前・クラスと、最新の版の中身を持つ。
    /// `format` は必ずある。
    /// 形式の語は目当ての形式、環境と一覧の連番は組んだときの環境。
    pub file: DeckFile,
    /// 最新の版のID。
    pub version_id: DeckVersionId,
    /// 最新の版の番号。1から始まる。
    pub version_number: u32,
    /// 最新の版を保存したUNIX時刻（秒）。
    pub saved_at: i64,
    /// タグ。文字列の昇順。
    pub tags: Vec<String>,
    /// メモ。改行を含んでよい。
    pub memo: String,
    /// 最新の版に付けたアーキタイプ。
    pub archetype: Option<DeckArchetype>,
}

impl StoredDeck {
    /// デッキ名。
    pub fn name(&self) -> &str {
        self.file.deck.name().unwrap_or_default()
    }
}

/// DBのデッキの版1件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckVersion {
    pub id: DeckVersionId,
    pub deck_id: DeckId,
    /// デッキごとの1から始まる連番。
    pub number: u32,
    /// 保存した時刻（UNIXの秒）。
    pub saved_at: i64,
    /// 形式の語は目当ての形式、環境と一覧の連番は組んだときの環境。
    pub format: Format,
    /// カードの行。カードIDの昇順。
    pub cards: Vec<CardEntry>,
    /// この版に付けたアーキタイプ。
    pub archetype: Option<DeckArchetype>,
}

/// 記録の席に結んだデッキの版の、一覧に出す欄。
///
/// デッキの今の名前を持つので、ごみ箱に入れたデッキの版でも名前を出せる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckVersionLink {
    pub version_id: DeckVersionId,
    pub deck_id: DeckId,
    /// 今のデッキ名。
    pub deck_name: String,
    /// デッキのクラス。
    pub deck_class: Class,
    /// デッキごとの1から始まる版の番号。
    pub number: u32,
    /// デッキがごみ箱にあるか。
    pub deleted: bool,
    /// この版に付けたアーキタイプ。
    pub archetype: Option<DeckArchetype>,
}

/// デッキの版の番号だけ。選択肢を作るときに、版の中身を読まずに番号を並べる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeckVersionNumber {
    pub deck_id: DeckId,
    pub version_id: DeckVersionId,
    /// デッキごとの1から始まる連番。
    pub number: u32,
}

/// 版の保存の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckSave {
    /// 最新の版と違う中身だったので、新しい版を保存した。
    Saved(DeckVersionId),
    /// 最新の版と同じ中身だったので、保存しなかった。
    Unchanged(DeckVersionId),
}

impl DeckSave {
    /// 保存した版、または保存しなかった最新の版のID。
    pub const fn version(self) -> DeckVersionId {
        match self {
            Self::Saved(id) | Self::Unchanged(id) => id,
        }
    }
}

/// デッキと最新の版の欄。`SELECT` の並びと [`read_row`] を揃える。
const DECK_COLUMNS: &str = "d.id, d.name, d.class, d.memo, \
     v.id, v.number, v.format, v.created_card_set, v.created_revision, v.created_limits, \
     v.archetype_id, v.variant_id, v.saved_at";

/// デッキの最新の版を引く結合。`decks` に最新の版の列は持たない。
const LATEST_VERSION: &str = "JOIN deck_versions v ON v.deck_id = d.id \
     AND v.number = (SELECT MAX(number) FROM deck_versions WHERE deck_id = d.id)";

/// 版の欄。`SELECT` の並びと [`read_version_row`] を揃える。
const VERSION_COLUMNS: &str = "id, deck_id, number, format, created_card_set, \
     created_revision, created_limits, saved_at, archetype_id, variant_id";

impl UserStore {
    /// ごみ箱に入っていないデッキを、`id` の昇順で返す。
    pub fn list_decks(&self) -> Result<Vec<StoredDeck>, String> {
        self.read()?.list_decks()
    }

    /// ごみ箱のデッキを、入れた新しい順に返す。同じ秒でも、後から入れたものが先。
    pub fn trashed_decks(&self) -> Result<Vec<StoredDeck>, String> {
        self.read()?.trashed_decks()
    }

    /// 1件のデッキを読む。無ければ `None`。ごみ箱の中のデッキも読める。
    pub fn deck(&self, id: DeckId) -> Result<Option<StoredDeck>, String> {
        self.read()?.deck(id)
    }

    /// デッキの版を、番号の昇順で返す。デッキが無ければエラー。
    pub fn deck_versions(&self, deck: DeckId) -> Result<Vec<DeckVersion>, String> {
        self.read()?.deck_versions(deck)
    }

    /// 1件の版を読む。無ければ `None`。
    pub fn deck_version(&self, id: DeckVersionId) -> Result<Option<DeckVersion>, String> {
        self.read()?.deck_version(id)
    }

    /// 版のIDから、一覧に出すデッキのID・今の名前・版の番号をまとめて読む。
    ///
    /// 版の中身は読まない。ごみ箱に入れたデッキの版も読める。無い版は返さない。
    pub fn deck_version_links(
        &self,
        versions: &[DeckVersionId],
    ) -> Result<Vec<DeckVersionLink>, String> {
        self.read()?.deck_version_links(versions)
    }

    /// 全デッキの版の番号を、デッキごとに番号の新しい順で返す。
    ///
    /// 版の中身は読まない。ごみ箱のデッキの版も含む。
    pub fn deck_version_numbers(&self) -> Result<Vec<DeckVersionNumber>, String> {
        self.read()?.deck_version_numbers()
    }

    /// デッキをごみ箱に入れる。完全に消す口は無い。
    pub fn trash_deck(&mut self, id: DeckId) -> Result<(), String> {
        let mut write = self.write()?;
        write.trash_deck(id)?;
        write.commit()
    }

    /// ごみ箱のデッキを戻す。
    pub fn restore_deck(&mut self, id: DeckId) -> Result<(), String> {
        let mut write = self.write()?;
        write.restore_deck(id)?;
        write.commit()
    }
}

impl StoreRead<'_> {
    /// ごみ箱に入っていないデッキを、`id` の昇順で返す。
    pub fn list_decks(&self) -> Result<Vec<StoredDeck>, String> {
        self.decks("d.deleted_at IS NULL", "d.id")
    }

    /// ごみ箱のデッキを、入れた新しい順に返す。同じ秒でも、後から入れたものが先。
    pub fn trashed_decks(&self) -> Result<Vec<StoredDeck>, String> {
        self.decks("d.deleted_at IS NOT NULL", "d.trash_order DESC, d.id DESC")
    }

    /// 1件のデッキを読む。無ければ `None`。ごみ箱の中のデッキも読める。
    pub fn deck(&self, id: DeckId) -> Result<Option<StoredDeck>, String> {
        let db = &self.db;
        let sql = format!("SELECT {DECK_COLUMNS} FROM decks d {LATEST_VERSION} WHERE d.id = ?1");
        let row = self
            .transaction
            .query_row(&sql, params![id.0], read_row)
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        row.map(|row| {
            let ids = ArchetypeIds::read(&self.transaction, db)?;
            self.stored_deck(db, row, &ids)
        })
        .transpose()
    }

    /// デッキの版を、番号の昇順で返す。デッキが無ければエラー。
    pub fn deck_versions(&self, deck: DeckId) -> Result<Vec<DeckVersion>, String> {
        let db = &self.db;
        let exists: Option<i64> = self
            .transaction
            .query_row(
                "SELECT 1 FROM decks WHERE id = ?1",
                params![deck.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        if exists.is_none() {
            return Err(format!("{db}: no deck {deck}"));
        }
        let rows = {
            let mut statement = self
                .transaction
                .prepare(&format!(
                    "SELECT {VERSION_COLUMNS} FROM deck_versions WHERE deck_id = ?1 ORDER BY number"
                ))
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map(params![deck.0], read_version_row)
                .map_err(|error| format!("{db}: {error}"))?;
            rows.collect::<Result<Vec<VersionRow>, _>>()
                .map_err(|error| format!("{db}: {error}"))?
        };
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        rows.into_iter()
            .map(|row| row.into_version(&self.transaction, db, &ids))
            .collect()
    }

    /// 1件の版を読む。無ければ `None`。
    pub fn deck_version(&self, id: DeckVersionId) -> Result<Option<DeckVersion>, String> {
        let db = &self.db;
        let row = self
            .transaction
            .query_row(
                &format!("SELECT {VERSION_COLUMNS} FROM deck_versions WHERE id = ?1"),
                params![id.0],
                read_version_row,
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        row.map(|row| {
            let ids = ArchetypeIds::read(&self.transaction, db)?;
            row.into_version(&self.transaction, db, &ids)
        })
        .transpose()
    }

    /// 版のIDから、一覧に出すデッキのID・今の名前・版の番号をまとめて読む。
    ///
    /// 版の中身は読まない。ごみ箱に入れたデッキの版も読める。無い版は返さない。
    pub fn deck_version_links(
        &self,
        versions: &[DeckVersionId],
    ) -> Result<Vec<DeckVersionLink>, String> {
        let db = &self.db;
        let mut wanted: Vec<i64> = versions.iter().map(|version| version.0).collect();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = std::iter::repeat_n("?", wanted.len())
            .collect::<Vec<_>>()
            .join(", ");
        let mut statement = self
            .transaction
            .prepare(&format!(
                "SELECT v.id, v.deck_id, d.name, d.class, v.number, d.deleted_at IS NOT NULL, \
                 v.archetype_id, v.variant_id \
                 FROM deck_versions v JOIN decks d ON d.id = v.deck_id \
                 WHERE v.id IN ({placeholders}) ORDER BY v.id"
            ))
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(wanted), |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, bool>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                ))
            })
            .map_err(|error| format!("{db}: {error}"))?;
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        let mut links = Vec::new();
        for row in rows {
            let (version, deck, name, class, number, deleted, archetype, variant) =
                row.map_err(|error| format!("{db}: {error}"))?;
            let deck_class = class_from_word(&class).ok_or_else(|| {
                format!("{db}: deck version {version} has an unknown class `{class}`")
            })?;
            let archetype = deck_archetype(
                db,
                &format!("deck version {version}"),
                archetype,
                variant,
                &ids,
            )?;
            links.push(DeckVersionLink {
                version_id: DeckVersionId(version),
                deck_id: DeckId(deck),
                deck_name: name,
                deck_class,
                number: u32::try_from(number)
                    .map_err(|_| format!("{db}: deck version {version} has number {number}"))?,
                deleted,
                archetype,
            });
        }
        Ok(links)
    }

    /// 全デッキの版の番号を、デッキごとに番号の新しい順で返す。
    ///
    /// 版の中身は読まない。ごみ箱のデッキの版も含む。
    pub fn deck_version_numbers(&self) -> Result<Vec<DeckVersionNumber>, String> {
        let db = &self.db;
        let mut statement = self
            .transaction
            .prepare("SELECT deck_id, id, number FROM deck_versions ORDER BY deck_id, number DESC")
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|error| format!("{db}: {error}"))?;
        let mut numbers = Vec::new();
        for row in rows {
            let (deck, version, number) = row.map_err(|error| format!("{db}: {error}"))?;
            numbers.push(DeckVersionNumber {
                deck_id: DeckId(deck),
                version_id: DeckVersionId(version),
                number: u32::try_from(number)
                    .map_err(|_| format!("{db}: deck version {version} has number {number}"))?,
            });
        }
        Ok(numbers)
    }

    /// `order` の順に、`condition` を満たすデッキを返す。
    fn decks(&self, condition: &str, order: &str) -> Result<Vec<StoredDeck>, String> {
        let db = &self.db;
        let sql = format!(
            "SELECT {DECK_COLUMNS} FROM decks d {LATEST_VERSION} WHERE {condition} ORDER BY {order}"
        );
        let rows: Vec<Row> = {
            let mut statement = self
                .transaction
                .prepare(&sql)
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map([], read_row)
                .map_err(|error| format!("{db}: {error}"))?;
            rows.collect::<Result<Vec<Row>, _>>()
                .map_err(|error| format!("{db}: {error}"))?
        };
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        rows.into_iter()
            .map(|row| self.stored_deck(db, row, &ids))
            .collect()
    }

    /// 表の1行と最新の版のカードの行から、デッキ1件を組み立てる。
    fn stored_deck(&self, db: &str, row: Row, ids: &ArchetypeIds) -> Result<StoredDeck, String> {
        let class = class_from_word(&row.class)
            .ok_or_else(|| format!("{db}: deck {} has an unknown class `{}`", row.id, row.class))?;
        if class == Class::Neutral {
            return Err(format!(
                "{db}: deck {} has the neutral class, which a leader cannot have",
                row.id
            ));
        }
        let format = format_of(
            db,
            &format!("deck {}", row.id),
            &row.format,
            row.created_card_set,
            row.created_revision,
            row.created_limits,
        )?;
        let cards = version_cards(&self.transaction, row.version_id)
            .map_err(|error| format!("{db}: {error}"))?;
        let tags =
            deck_tags(&self.transaction, row.id).map_err(|error| format!("{db}: {error}"))?;
        Ok(StoredDeck {
            id: DeckId(row.id),
            file: DeckFile {
                header: Annotations::empty(),
                format: Some(Annotated::new(format)),
                class: Annotated::new(class),
                deck: DeckBody {
                    name: Some(Annotated::new(row.name)),
                    cards: cards.into_iter().map(Annotated::new).collect(),
                },
            },
            version_id: DeckVersionId(row.version_id),
            version_number: u32::try_from(row.number)
                .map_err(|_| format!("{db}: deck {} has version number {}", row.id, row.number))?,
            saved_at: row.saved_at,
            tags,
            memo: row.memo,
            archetype: deck_archetype(
                db,
                &format!("deck version {}", row.version_id),
                row.archetype_id,
                row.variant_id,
                ids,
            )?,
        })
    }
}

impl StoreWrite<'_> {
    /// デッキのタグを、このトランザクションの中で読む。文字列の昇順。デッキが無ければ空。
    pub fn deck_tags(&self, id: DeckId) -> Result<Vec<String>, String> {
        deck_tags(&self.transaction, id.0).map_err(|error| format!("{}: {error}", self.db))
    }

    /// デッキがごみ箱にあるかを、このトランザクションの中で読む。デッキが無ければエラー。
    pub fn deck_in_trash(&self, id: DeckId) -> Result<bool, String> {
        let head =
            deck_head(&self.transaction, id.0).map_err(|error| format!("{}: {error}", self.db))?;
        Ok(head.deleted_at.is_some())
    }

    /// デッキをごみ箱に入れる。完全に削除するAPIは無い。
    pub fn trash_deck(&mut self, id: DeckId) -> Result<(), String> {
        let result = self.trash(id);
        self.finish(result)
    }

    /// ごみ箱のデッキを戻す。
    pub fn restore_deck(&mut self, id: DeckId) -> Result<(), String> {
        let result = self.untrash(id);
        self.finish(result)
    }

    /// デッキ1件と版1を表に入れる。
    pub fn insert_deck(&mut self, deck: &NewDeck<'_>) -> Result<DeckId, String> {
        let result = self.insert(deck);
        self.finish(result)
    }

    /// デッキの中身を、新しい版として保存する。
    /// 最新の版と形式の語とカードが同じなら、版を作らずにその版を返す。
    /// クラスがデッキと違えばエラーにして何も書かない。
    pub fn save_deck(
        &mut self,
        id: DeckId,
        deck: &DeckList,
        format: Format,
    ) -> Result<DeckSave, String> {
        let result = self.save(id, deck, format);
        self.finish(result)
    }

    /// 版の中身を、そのデッキの新しい版として保存する。
    /// 組んだときの環境も写す。
    /// 最新の版と同じ中身なら版を作らず、最新の版のアーキタイプも変えない。
    pub fn restore_deck_version(&mut self, id: DeckVersionId) -> Result<DeckSave, String> {
        let result = self.restore(id);
        self.finish(result)
    }

    /// デッキを複製する。
    /// 新しいデッキは最新の版の中身とタグ・メモを写し、版を1つだけ持つ。
    pub fn duplicate_deck(&mut self, id: DeckId, name: &str) -> Result<DeckId, String> {
        let result = self.duplicate(id, name);
        self.finish(result)
    }

    /// デッキの名前を変える。版は作らない。
    pub fn rename_deck(&mut self, id: DeckId, name: &str) -> Result<(), String> {
        let result = self.rename(id, name);
        self.finish(result)
    }

    /// デッキのメモを変える。版は作らない。
    pub fn set_deck_memo(&mut self, id: DeckId, memo: &str) -> Result<(), String> {
        let result = self.set_memo(id, memo);
        self.finish(result)
    }

    /// デッキのタグをすべて置き換える。重なったタグは1つにまとめる。版は作らない。
    pub fn set_deck_tags(&mut self, id: DeckId, tags: &[String]) -> Result<(), String> {
        let result = self.set_tags(id, tags);
        self.finish(result)
    }

    fn trash(&mut self, id: DeckId) -> Result<(), String> {
        let db = &self.db;
        // ごみ箱に入れた順番は、今のいちばん大きい値の次にする。秒が同じでも前後が決まる。
        let changed = self
            .transaction
            .execute(
                "UPDATE decks SET deleted_at = ?1, updated_at = ?1, \
                 trash_order = (SELECT COALESCE(MAX(trash_order), 0) + 1 FROM decks) \
                 WHERE id = ?2",
                params![unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        if changed == 0 {
            return Err(format!("{db}: no deck {id}"));
        }
        Ok(())
    }

    fn untrash(&mut self, id: DeckId) -> Result<(), String> {
        let db = &self.db;
        let changed = self
            .transaction
            .execute(
                "UPDATE decks SET deleted_at = NULL, trash_order = NULL, updated_at = ?1 \
                 WHERE id = ?2",
                params![unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        if changed == 0 {
            return Err(format!("{db}: no deck {id}"));
        }
        Ok(())
    }

    fn insert(&mut self, deck: &NewDeck<'_>) -> Result<DeckId, String> {
        let db = &self.db;
        let now = unix_seconds();
        self.transaction
            .execute(
                "INSERT INTO decks (name, class, memo, added_at, updated_at) \
                 VALUES (?1, ?2, '', ?3, ?3)",
                params![deck.name, class_name(deck.class), now],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        let id = self.transaction.last_insert_rowid();
        insert_version(&self.transaction, id, 1, deck.format, deck.cards, now, None)
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(DeckId(id))
    }

    fn save(&mut self, id: DeckId, deck: &DeckList, format: Format) -> Result<DeckSave, String> {
        let db = &self.db;
        let class = deck.class();
        let cards = card_rows(deck).map_err(|error| format!("{db}: {error}"))?;
        let head = deck_head(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        live_deck(db, id, &head)?;
        if head.class != class_name(class) {
            return Err(format!(
                "{db}: deck {id} has the class `{}`, not `{}`",
                head.class,
                class_name(class)
            ));
        }
        let latest =
            latest_version(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        if same_contents(&latest, format, &cards) {
            return Ok(DeckSave::Unchanged(DeckVersionId(latest.row.id)));
        }
        let number = next_number(db, id, &latest)?;
        let archetype = latest
            .row
            .archetype(db, &ArchetypeIds::read(&self.transaction, db)?)?;
        let now = unix_seconds();
        let version = insert_version(
            &self.transaction,
            id.0,
            number,
            format,
            &cards,
            now,
            archetype,
        )
        .map_err(|error| format!("{db}: {error}"))?;
        touch_deck(&self.transaction, id.0, now).map_err(|error| format!("{db}: {error}"))?;
        Ok(DeckSave::Saved(DeckVersionId(version)))
    }

    fn restore(&mut self, id: DeckVersionId) -> Result<DeckSave, String> {
        let db = &self.db;
        let version = self
            .transaction
            .query_row(
                &format!("SELECT {VERSION_COLUMNS} FROM deck_versions WHERE id = ?1"),
                params![id.0],
                read_version_row,
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?
            .ok_or_else(|| format!("{db}: no deck version {id}"))?;
        let deck = DeckId(version.deck_id);
        let head = deck_head(&self.transaction, version.deck_id)
            .map_err(|error| format!("{db}: {error}"))?;
        live_deck(db, deck, &head)?;
        let ids = ArchetypeIds::read(&self.transaction, db)?;
        let saved = version.into_version(&self.transaction, db, &ids)?;
        let latest =
            latest_version(&self.transaction, deck.0).map_err(|error| format!("{db}: {error}"))?;
        if same_contents(&latest, saved.format, &saved.cards) {
            return Ok(DeckSave::Unchanged(DeckVersionId(latest.row.id)));
        }
        let number = next_number(db, deck, &latest)?;
        let now = unix_seconds();
        let version = insert_version(
            &self.transaction,
            deck.0,
            number,
            saved.format,
            &saved.cards,
            now,
            saved.archetype,
        )
        .map_err(|error| format!("{db}: {error}"))?;
        touch_deck(&self.transaction, deck.0, now).map_err(|error| format!("{db}: {error}"))?;
        Ok(DeckSave::Saved(DeckVersionId(version)))
    }

    fn duplicate(&mut self, id: DeckId, name: &str) -> Result<DeckId, String> {
        let db = &self.db;
        let head = deck_head(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        live_deck(db, id, &head)?;
        let name = word("deck name", name).map_err(|error| format!("{db}: {error}"))?;
        let latest =
            latest_version(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        let format = latest.row.format_of(db)?;
        let now = unix_seconds();
        self.transaction
            .execute(
                "INSERT INTO decks (name, class, memo, added_at, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                params![name, head.class, head.memo, now],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        let new_id = self.transaction.last_insert_rowid();
        let archetype = latest
            .row
            .archetype(db, &ArchetypeIds::read(&self.transaction, db)?)?;
        insert_version(
            &self.transaction,
            new_id,
            1,
            format,
            &latest.cards,
            now,
            archetype,
        )
        .map_err(|error| format!("{db}: {error}"))?;
        let tags = deck_tags(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        {
            let mut insert = self
                .transaction
                .prepare("INSERT INTO deck_tags (deck_id, tag) VALUES (?1, ?2)")
                .map_err(|error| format!("{db}: {error}"))?;
            for tag in tags {
                insert
                    .execute(params![new_id, tag])
                    .map_err(|error| format!("{db}: {error}"))?;
            }
        }
        Ok(DeckId(new_id))
    }

    fn rename(&mut self, id: DeckId, name: &str) -> Result<(), String> {
        let db = &self.db;
        let head = deck_head(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        live_deck(db, id, &head)?;
        let name = word("deck name", name).map_err(|error| format!("{db}: {error}"))?;
        if head.name == name {
            return Ok(());
        }
        let now = unix_seconds();
        self.transaction
            .execute(
                "UPDATE decks SET name = ?1, updated_at = ?2 WHERE id = ?3",
                params![name, now, id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_memo(&mut self, id: DeckId, memo: &str) -> Result<(), String> {
        let db = &self.db;
        let head = deck_head(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        live_deck(db, id, &head)?;
        if head.memo == memo {
            return Ok(());
        }
        let now = unix_seconds();
        self.transaction
            .execute(
                "UPDATE decks SET memo = ?1, updated_at = ?2 WHERE id = ?3",
                params![memo, now, id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_tags(&mut self, id: DeckId, tags: &[String]) -> Result<(), String> {
        let db = &self.db;
        let head = deck_head(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        live_deck(db, id, &head)?;
        let tags = trimmed_tags(tags).map_err(|error| format!("{db}: {error}"))?;
        let current =
            deck_tags(&self.transaction, id.0).map_err(|error| format!("{db}: {error}"))?;
        if current == tags {
            return Ok(());
        }
        let now = unix_seconds();
        self.transaction
            .execute("DELETE FROM deck_tags WHERE deck_id = ?1", params![id.0])
            .map_err(|error| format!("{db}: {error}"))?;
        {
            let mut insert = self
                .transaction
                .prepare("INSERT INTO deck_tags (deck_id, tag) VALUES (?1, ?2)")
                .map_err(|error| format!("{db}: {error}"))?;
            for tag in &tags {
                insert
                    .execute(params![id.0, tag])
                    .map_err(|error| format!("{db}: {error}"))?;
            }
        }
        touch_deck(&self.transaction, id.0, now).map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }
}

/// `decks` の1行と、その最新の版の欄。
struct Row {
    id: i64,
    name: String,
    class: String,
    memo: String,
    version_id: i64,
    number: i64,
    format: String,
    created_card_set: i64,
    created_revision: i64,
    created_limits: Option<i64>,
    archetype_id: Option<i64>,
    variant_id: Option<i64>,
    saved_at: i64,
}

/// [`DECK_COLUMNS`] を読む。
fn read_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    Ok(Row {
        id: row.get(0)?,
        name: row.get(1)?,
        class: row.get(2)?,
        memo: row.get(3)?,
        version_id: row.get(4)?,
        number: row.get(5)?,
        format: row.get(6)?,
        created_card_set: row.get(7)?,
        created_revision: row.get(8)?,
        created_limits: row.get(9)?,
        archetype_id: row.get(10)?,
        variant_id: row.get(11)?,
        saved_at: row.get(12)?,
    })
}

/// `decks` の1行の、版によらない欄。
struct DeckHead {
    name: String,
    class: String,
    memo: String,
    deleted_at: Option<i64>,
}

/// デッキの行を読む。無ければエラー。
fn deck_head(connection: &Connection, deck: i64) -> Result<DeckHead, String> {
    connection
        .query_row(
            "SELECT name, class, memo, deleted_at FROM decks WHERE id = ?1",
            params![deck],
            |row| {
                Ok(DeckHead {
                    name: row.get(0)?,
                    class: row.get(1)?,
                    memo: row.get(2)?,
                    deleted_at: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("no deck {deck}"))
}

/// ごみ箱のデッキへの書き込みを断る。
fn live_deck(db: &str, id: DeckId, head: &DeckHead) -> Result<(), String> {
    if head.deleted_at.is_some() {
        return Err(format!("{db}: deck {id} is in the trash; restore it first"));
    }
    Ok(())
}

/// `deck_versions` の1行。
struct VersionRow {
    id: i64,
    deck_id: i64,
    number: i64,
    format: String,
    created_card_set: i64,
    created_revision: i64,
    created_limits: Option<i64>,
    saved_at: i64,
    archetype_id: Option<i64>,
    variant_id: Option<i64>,
}

/// [`VERSION_COLUMNS`] を読む。
fn read_version_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<VersionRow> {
    Ok(VersionRow {
        id: row.get(0)?,
        deck_id: row.get(1)?,
        number: row.get(2)?,
        format: row.get(3)?,
        created_card_set: row.get(4)?,
        created_revision: row.get(5)?,
        created_limits: row.get(6)?,
        saved_at: row.get(7)?,
        archetype_id: row.get(8)?,
        variant_id: row.get(9)?,
    })
}

impl VersionRow {
    /// 行を `DeckVersion` にする。カードは `connection` から読む。
    fn into_version(
        self,
        connection: &Connection,
        db: &str,
        ids: &ArchetypeIds,
    ) -> Result<DeckVersion, String> {
        let number = u32::try_from(self.number)
            .map_err(|_| format!("{db}: deck version {} has number {}", self.id, self.number))?;
        let format = self.format_of(db)?;
        let cards = version_cards(connection, self.id).map_err(|error| format!("{db}: {error}"))?;
        let archetype = self.archetype(db, ids)?;
        Ok(DeckVersion {
            id: DeckVersionId(self.id),
            deck_id: DeckId(self.deck_id),
            number,
            saved_at: self.saved_at,
            format,
            cards,
            archetype,
        })
    }

    /// 版に付けたアーキタイプ。
    fn archetype(&self, db: &str, ids: &ArchetypeIds) -> Result<Option<DeckArchetype>, String> {
        deck_archetype(
            db,
            &format!("deck version {}", self.id),
            self.archetype_id,
            self.variant_id,
            ids,
        )
    }

    /// 版の形式。
    fn format_of(&self, db: &str) -> Result<Format, String> {
        format_of(
            db,
            &format!("deck version {}", self.id),
            &self.format,
            self.created_card_set,
            self.created_revision,
            self.created_limits,
        )
    }
}

/// 最新の版の行とカード。
struct LatestVersion {
    row: VersionRow,
    cards: Vec<CardEntry>,
}

/// デッキの最新の版を読む。版が無ければエラー。
fn latest_version(connection: &Connection, deck: i64) -> Result<LatestVersion, String> {
    let row = connection
        .query_row(
            &format!(
                "SELECT {VERSION_COLUMNS} FROM deck_versions \
                 WHERE deck_id = ?1 ORDER BY number DESC LIMIT 1"
            ),
            params![deck],
            read_version_row,
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("deck {deck} has no version"))?;
    let cards = version_cards(connection, row.id)?;
    Ok(LatestVersion { row, cards })
}

/// 最新の版と、保存しようとする中身が同じか。
/// 比べるのは形式の語とカードだけで、組んだときの環境と一覧の連番は比べない。
fn same_contents(latest: &LatestVersion, format: Format, cards: &[CardEntry]) -> bool {
    latest.row.format == format.kind.as_str() && latest.cards.as_slice() == cards
}

/// 版に書くカードの行。カードIDの昇順。
fn card_rows(deck: &DeckList) -> Result<Vec<CardEntry>, String> {
    deck.entries()
        .map(|(id, count)| {
            let count =
                u32::try_from(count).map_err(|_| format!("card {id} has too many copies"))?;
            Ok(CardEntry { id, count })
        })
        .collect()
}

/// 次に保存する版の番号。
fn next_number(db: &str, id: DeckId, latest: &LatestVersion) -> Result<i64, String> {
    latest
        .row
        .number
        .checked_add(1)
        .ok_or_else(|| format!("{db}: deck {id} has too many versions"))
}

/// 版を1つ入れる。カードは組（カードID・枚数）で1行。
fn insert_version(
    connection: &Connection,
    deck: i64,
    number: i64,
    format: Format,
    cards: &[CardEntry],
    saved_at: i64,
    archetype: Option<DeckArchetype>,
) -> Result<i64, String> {
    connection
        .execute(
            "INSERT INTO deck_versions \
                 (deck_id, number, format, created_card_set, created_revision, created_limits, saved_at, archetype_id, variant_id) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                deck,
                number,
                format.kind.as_str(),
                i64::from(format.environment.card_set.number()),
                i64::from(format.environment.revision),
                format.limits().map(|limits| i64::from(limits.serial)),
                saved_at,
                archetype.map(|chosen| chosen.archetype.raw()),
                archetype.and_then(|chosen| chosen.variant.map(VariantId::raw)),
            ],
        )
        .map_err(|error| error.to_string())?;
    let version = connection.last_insert_rowid();
    {
        let mut insert = connection
            .prepare(
                "INSERT INTO deck_version_cards (version_id, card_id, count) VALUES (?1, ?2, ?3)",
            )
            .map_err(|error| error.to_string())?;
        for card in cards {
            insert
                .execute(params![
                    version,
                    i64::from(card.id.raw()),
                    i64::from(card.count)
                ])
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(version)
}

/// 版のカードの行。カードIDの昇順。
fn version_cards(connection: &Connection, version: i64) -> Result<Vec<CardEntry>, String> {
    let mut statement = connection
        .prepare(
            "SELECT card_id, count FROM deck_version_cards WHERE version_id = ?1 ORDER BY card_id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![version], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut cards = Vec::new();
    for row in rows {
        let (card, count) = row.map_err(|error| error.to_string())?;
        let id = u32::try_from(card)
            .map_err(|_| format!("deck version {version} has card id {card}"))?;
        let count = u32::try_from(count)
            .map_err(|_| format!("deck version {version} has count {count}"))?;
        cards.push(CardEntry {
            id: CardId::new(id),
            count,
        });
    }
    Ok(cards)
}

/// デッキのタグ。文字列の昇順。
fn deck_tags(connection: &Connection, deck: i64) -> Result<Vec<String>, String> {
    let mut statement = connection
        .prepare("SELECT tag FROM deck_tags WHERE deck_id = ?1 ORDER BY tag")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![deck], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    let mut tags = Vec::new();
    for tag in rows {
        tags.push(tag.map_err(|error| error.to_string())?);
    }
    Ok(tags)
}

/// デッキの `updated_at` を `now` にする。
fn touch_deck(connection: &Connection, deck: i64, now: i64) -> Result<(), String> {
    connection
        .execute(
            "UPDATE decks SET updated_at = ?1 WHERE id = ?2",
            params![now, deck],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// 表の形式の欄から形式を作る。知らない語と範囲の外の値はエラー。
fn format_of(
    db: &str,
    name: &str,
    word: &str,
    card_set: i64,
    revision: i64,
    limits: Option<i64>,
) -> Result<Format, String> {
    let kind = format_kind(word, limits)
        .ok_or_else(|| format!("{db}: {name} has an unknown format `{word}`"))?;
    let card_set =
        u8::try_from(card_set).map_err(|_| format!("{db}: {name} has card set {card_set}"))?;
    let revision =
        u8::try_from(revision).map_err(|_| format!("{db}: {name} has revision {revision}"))?;
    let environment = Environment::try_new(card_set, revision).ok_or_else(|| {
        format!("{db}: {name} has card set {card_set} outside the card ID digits")
    })?;
    Ok(Format::new(kind, environment))
}

/// 名前かタグを、前後の空白を落として確かめる。
/// 空になるものと、制御文字を含むものは断る。
pub(crate) fn word(kind: &str, text: &str) -> Result<String, String> {
    let word = text.trim();
    if word.is_empty() {
        return Err(format!("the {kind} is empty"));
    }
    if word.chars().any(char::is_control) {
        return Err(format!("the {kind} has a control character: `{word}`"));
    }
    Ok(word.to_string())
}

/// タグを前後の空白を落として確かめ、重なりを1つにまとめて昇順に並べる。
pub(crate) fn trimmed_tags(tags: &[String]) -> Result<Vec<String>, String> {
    let mut trimmed = BTreeSet::new();
    for tag in tags {
        trimmed.insert(word("tag", tag)?);
    }
    Ok(trimmed.into_iter().collect())
}

/// クラスの語を `Class` に戻す。語は `cardsim_kamo` の書き手と同じものを使う。
pub(crate) fn class_from_word(word: &str) -> Option<Class> {
    [
        Class::Neutral,
        Class::Forest,
        Class::Sword,
        Class::Rune,
        Class::Dragon,
        Class::Abyss,
        Class::Haven,
        Class::Portal,
    ]
    .into_iter()
    .find(|&class| class_name(class) == word)
}

/// `format` の語と、禁止・制限の一覧の連番から `FormatKind` に戻す。
/// 一覧を持つのはアンリミテッドだけ。
pub(crate) fn format_kind(word: &str, limits: Option<i64>) -> Option<FormatKind> {
    let limits = limits.map(u8::try_from).transpose().ok()?;
    match (word, limits) {
        ("rotation", None) => Some(FormatKind::Rotation),
        ("unlimited", Some(limits)) => Some(FormatKind::Unlimited {
            limits: LimitId::new(limits),
        }),
        ("infinity", None) => Some(FormatKind::Infinity),
        _ => None,
    }
}

/// 版に付けたアーキタイプと細分を復元する。存在しないアーキタイプや細分、親と一致しない細分、アーキタイプの無い細分はエラー。
fn deck_archetype(
    db: &str,
    name: &str,
    archetype: Option<i64>,
    variant: Option<i64>,
    ids: &ArchetypeIds,
) -> Result<Option<DeckArchetype>, String> {
    let Some(archetype) = archetype else {
        if variant.is_some() {
            return Err(format!("{db}: {name} has a variant without a type"));
        }
        return Ok(None);
    };
    if !ids.archetypes.contains(&archetype) {
        return Err(format!("{db}: {name} names missing archetype {archetype}"));
    }
    let variant = match variant {
        None => None,
        Some(variant) => {
            let Some(parent) = ids.variants.get(&variant).copied() else {
                return Err(format!("{db}: {name} names missing variant {variant}"));
            };
            if parent != archetype {
                return Err(format!(
                    "{db}: {name} variant {variant} belongs to archetype {parent}, not {archetype}"
                ));
            }
            Some(VariantId::new(variant))
        }
    };
    Ok(Some(DeckArchetype {
        archetype: ArchetypeId::new(archetype),
        variant,
    }))
}
