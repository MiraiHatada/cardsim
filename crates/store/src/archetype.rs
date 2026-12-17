//! デッキのアーキタイプの表。
//!
//! アーキタイプはクラス・組み込みのキー・利用者が付けた名前だけを持つ。
//! 組み込みのアーキタイプの `name` には利用者が付け替えた名前だけを保存する。
//! `archetype_attributes` に保存するのは利用者が足した属性だけ。細分は `archetype_variants` に保存する。
//! 記録の席とデッキの版は、組み込みのアーキタイプも利用者のアーキタイプも `archetypes.id` で指す。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use cardsim_core::{Class, Seat};
use cardsim_kamo::class_name;
use rusqlite::{Connection, OptionalExtension, params};

use crate::deck::{DeckVersionId, class_from_word, word};
use crate::open::{StoreRead, StoreWrite, UserStore};
use crate::record::RecordId;

/// アーキタイプの変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArchetypeId(i64);

impl ArchetypeId {
    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for ArchetypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// 細分の変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VariantId(i64);

impl VariantId {
    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for VariantId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// 記録の席に保存するアーキタイプの出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchetypeSource {
    None,
    Auto,
    User,
}

impl ArchetypeSource {
    /// 表に書く語。
    pub const fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Auto => "auto",
            Self::User => "user",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word {
            "none" => Some(Self::None),
            "auto" => Some(Self::Auto),
            "user" => Some(Self::User),
            _ => None,
        }
    }
}

/// 記録の席に保存するアーキタイプの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatArchetype {
    /// 未確認。アーキタイプも細分も持たない。
    None,
    /// 自動でアーキタイプを決めた。人は確認していない。
    Auto {
        archetype: ArchetypeId,
        variant: Option<VariantId>,
    },
    /// 人が選んだ。`None` は「人が見ても分からなかった」。
    User { chosen: Option<DeckArchetype> },
}

/// デッキの版に付けたアーキタイプ。細分だけを持つことはない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeckArchetype {
    pub archetype: ArchetypeId,
    pub variant: Option<VariantId>,
}

impl SeatArchetype {
    /// 表に書く出どころとID。
    pub(crate) fn columns(self) -> (ArchetypeSource, Option<ArchetypeId>, Option<VariantId>) {
        match self {
            Self::None => (ArchetypeSource::None, None, None),
            Self::Auto { archetype, variant } => (ArchetypeSource::Auto, Some(archetype), variant),
            Self::User { chosen } => match chosen {
                Some(DeckArchetype { archetype, variant }) => {
                    (ArchetypeSource::User, Some(archetype), variant)
                }
                None => (ArchetypeSource::User, None, None),
            },
        }
    }

    /// 状態が指すアーキタイプのクラス。アーキタイプが無ければ `None`。
    /// 存在しないアーキタイプや細分、別のアーキタイプに属する細分はエラー。
    pub(crate) fn class(self, connection: &Connection, db: &str) -> Result<Option<Class>, String> {
        let (archetype, variant) = match self {
            Self::None => return Ok(None),
            Self::Auto { archetype, variant } => (archetype, variant),
            Self::User { chosen: None } => return Ok(None),
            Self::User {
                chosen: Some(DeckArchetype { archetype, variant }),
            } => (archetype, variant),
        };
        let class: Option<String> = connection
            .query_row(
                "SELECT class FROM archetypes WHERE id = ?1",
                params![archetype.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(class) = class else {
            return Err(format!("{db}: no archetype {archetype}"));
        };
        let class = class_from_word(&class)
            .ok_or_else(|| format!("{db}: archetype {archetype} has an unknown class `{class}`"))?;
        if let Some(variant) = variant {
            let parent: Option<i64> = connection
                .query_row(
                    "SELECT archetype_id FROM archetype_variants WHERE id = ?1",
                    params![variant.0],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("{db}: {error}"))?;
            let Some(parent) = parent else {
                return Err(format!("{db}: no variant {variant}"));
            };
            if parent != archetype.0 {
                return Err(format!(
                    "{db}: variant {variant} belongs to archetype {parent}, not {archetype}"
                ));
            }
        }
        Ok(Some(class))
    }
}

/// DBに保存したアーキタイプ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredArchetype {
    pub id: ArchetypeId,
    pub class: Class,
    /// 組み込みのアーキタイプのキー。利用者のアーキタイプは `None`。
    pub builtin: Option<String>,
    /// 利用者が付けた名前。組み込みのアーキタイプで名前を付け替えていなければ `None`。
    pub name: Option<String>,
    /// 利用者が足した属性。文字列の昇順。
    pub attributes: Vec<String>,
    /// 細分。IDの昇順。
    pub variants: Vec<StoredArchetypeVariant>,
}

/// DBに保存した細分。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredArchetypeVariant {
    pub id: VariantId,
    pub name: String,
}

impl UserStore {
    /// アーキタイプの行をIDの昇順で返す。利用者の属性と細分も合わせて読む。
    pub fn archetypes(&self) -> Result<Vec<StoredArchetype>, String> {
        self.read()?.archetypes()
    }
}

impl StoreRead<'_> {
    /// アーキタイプの行をIDの昇順で返す。利用者の属性と細分も合わせて読む。
    pub fn archetypes(&self) -> Result<Vec<StoredArchetype>, String> {
        let db = &self.db;
        let rows: Vec<(i64, String, Option<String>, Option<String>)> = {
            let mut statement = self
                .transaction
                .prepare("SELECT id, class, builtin, name FROM archetypes ORDER BY id")
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map([], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })
                .map_err(|error| format!("{db}: {error}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("{db}: {error}"))?
        };
        let mut attributes: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        {
            let mut statement = self
                .transaction
                .prepare(
                    "SELECT archetype_id, attribute FROM archetype_attributes \
                     ORDER BY archetype_id, attribute",
                )
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|error| format!("{db}: {error}"))?;
            for row in rows {
                let (id, attribute) = row.map_err(|error| format!("{db}: {error}"))?;
                attributes.entry(id).or_default().push(attribute);
            }
        }
        let mut variants: BTreeMap<i64, Vec<StoredArchetypeVariant>> = BTreeMap::new();
        {
            let mut statement = self
                .transaction
                .prepare("SELECT id, archetype_id, name FROM archetype_variants ORDER BY id")
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(|error| format!("{db}: {error}"))?;
            for row in rows {
                let (id, archetype, name) = row.map_err(|error| format!("{db}: {error}"))?;
                variants
                    .entry(archetype)
                    .or_default()
                    .push(StoredArchetypeVariant {
                        id: VariantId(id),
                        name,
                    });
            }
        }
        rows.into_iter()
            .map(|(id, class, builtin, name)| {
                let class = class_from_word(&class).ok_or_else(|| {
                    format!("{db}: archetype {id} has an unknown class `{class}`")
                })?;
                Ok(StoredArchetype {
                    id: ArchetypeId(id),
                    class,
                    builtin,
                    name,
                    attributes: attributes.remove(&id).unwrap_or_default(),
                    variants: variants.remove(&id).unwrap_or_default(),
                })
            })
            .collect()
    }
}

impl StoreWrite<'_> {
    /// 利用者のアーキタイプを追加する。名前の前後の空白を落とし、同じクラスに同名の行があれば断る。
    pub fn insert_archetype(&mut self, class: Class, name: &str) -> Result<ArchetypeId, String> {
        let result = self.insert_archetype_row(class, name);
        self.finish(result)
    }

    /// 組み込みのアーキタイプのキーから行のIDを返す。行が無ければ指定のクラスで作る。
    /// 既存の行のクラスは変えない。
    pub fn ensure_builtin_archetype(
        &mut self,
        key: &str,
        class: Class,
    ) -> Result<ArchetypeId, String> {
        let result = self.ensure_builtin_row(key, class);
        self.finish(result)
    }

    /// アーキタイプの名前を変える。組み込みのアーキタイプは空にして付け替えた名前を消せる。利用者のアーキタイプは空にできない。
    pub fn set_archetype_name(&mut self, id: ArchetypeId, name: &str) -> Result<(), String> {
        let result = self.set_archetype_name_row(id, name);
        self.finish(result)
    }

    /// 利用者が足した属性をすべて置き換える。重なりは1つにまとめ、昇順に並べる。
    pub fn set_archetype_attributes(
        &mut self,
        id: ArchetypeId,
        attributes: &[String],
    ) -> Result<(), String> {
        let result = self.set_archetype_attributes_row(id, attributes);
        self.finish(result)
    }

    /// アーキタイプに細分を足す。
    pub fn insert_archetype_variant(
        &mut self,
        archetype: ArchetypeId,
        name: &str,
    ) -> Result<VariantId, String> {
        let result = self.insert_variant_row(archetype, name);
        self.finish(result)
    }

    /// 細分の名前を変える。
    pub fn rename_archetype_variant(&mut self, id: VariantId, name: &str) -> Result<(), String> {
        let result = self.rename_variant_row(id, name);
        self.finish(result)
    }

    /// 利用者のアーキタイプを属性・細分ごと消す。記録やデッキの版が指しているアーキタイプは消せない（ごみ箱も含む）。
    /// 組み込みのアーキタイプは消せない。
    pub fn delete_archetype(&mut self, id: ArchetypeId) -> Result<(), String> {
        let result = self.delete_archetype_row(id);
        self.finish(result)
    }

    /// 細分を消す。記録やデッキの版が指している細分は消せない（ごみ箱も含む）。
    pub fn delete_archetype_variant(&mut self, id: VariantId) -> Result<(), String> {
        let result = self.delete_variant_row(id);
        self.finish(result)
    }

    /// 利用者のアーキタイプ `from` を同じクラスのアーキタイプ `into` へまとめる。
    /// 記録とデッキの版（ごみ箱も含む）の指す先を移し、細分も移す。同じ名前の細分は1つにする。
    /// `from` の属性は捨て、`into` の属性だけが残る。席の出どころは変えない。`from` の行は消える。
    pub fn merge_archetypes(&mut self, from: ArchetypeId, into: ArchetypeId) -> Result<(), String> {
        let result = self.merge_archetypes_row(from, into);
        self.finish(result)
    }

    /// 同じアーキタイプの細分 `from` を `into` へまとめる。記録とデッキの版の参照先も `into` に変える。
    pub fn merge_archetype_variants(
        &mut self,
        from: VariantId,
        into: VariantId,
    ) -> Result<(), String> {
        let result = self.merge_variants_row(from, into);
        self.finish(result)
    }

    /// 複数のデッキの版にアーキタイプと細分を付ける。`None` で外す。新しい版は作らない。
    /// 無い版、別のクラスのデッキの版、別のアーキタイプの細分は断る。
    pub fn set_deck_versions_archetype(
        &mut self,
        versions: &[DeckVersionId],
        archetype: Option<DeckArchetype>,
    ) -> Result<(), String> {
        let result = self.set_deck_versions_archetype_row(versions, archetype);
        self.finish(result)
    }

    fn insert_archetype_row(&mut self, class: Class, name: &str) -> Result<ArchetypeId, String> {
        let db = &self.db;
        let name = word("archetype name", name).map_err(|error| format!("{db}: {error}"))?;
        if let Some(taken) = self.archetype_named(db, class, &name, None)? {
            return Err(format!(
                "{db}: an archetype named \"{name}\" already exists for {} (id {taken})",
                class_name(class)
            ));
        }
        self.transaction
            .execute(
                "INSERT INTO archetypes (class, builtin, name) VALUES (?1, NULL, ?2)",
                params![class_name(class), name],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(ArchetypeId(self.transaction.last_insert_rowid()))
    }

    fn ensure_builtin_row(&mut self, key: &str, class: Class) -> Result<ArchetypeId, String> {
        let db = &self.db;
        let found: Option<i64> = self
            .transaction
            .query_row(
                "SELECT id FROM archetypes WHERE builtin = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        if let Some(id) = found {
            return Ok(ArchetypeId(id));
        }
        self.transaction
            .execute(
                "INSERT INTO archetypes (class, builtin, name) VALUES (?1, ?2, NULL)",
                params![class_name(class), key],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(ArchetypeId(self.transaction.last_insert_rowid()))
    }

    fn set_archetype_name_row(&mut self, id: ArchetypeId, name: &str) -> Result<(), String> {
        let db = &self.db;
        let row: Option<(String, Option<String>)> = self
            .transaction
            .query_row(
                "SELECT class, builtin FROM archetypes WHERE id = ?1",
                params![id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some((class, builtin)) = row else {
            return Err(format!("{db}: no archetype {id}"));
        };
        let trimmed = name.trim();
        if trimmed.is_empty() {
            if builtin.is_none() {
                return Err(format!("{db}: the archetype name is empty"));
            }
            self.transaction
                .execute(
                    "UPDATE archetypes SET name = NULL WHERE id = ?1",
                    params![id.0],
                )
                .map_err(|error| format!("{db}: {error}"))?;
            return Ok(());
        }
        let name = word("archetype name", trimmed).map_err(|error| format!("{db}: {error}"))?;
        let class_value = class_from_word(&class)
            .ok_or_else(|| format!("{db}: archetype {id} has an unknown class `{class}`"))?;
        if let Some(taken) = self.archetype_named(db, class_value, &name, Some(id))? {
            return Err(format!(
                "{db}: an archetype named \"{name}\" already exists for {class} (id {taken})"
            ));
        }
        self.transaction
            .execute(
                "UPDATE archetypes SET name = ?1 WHERE id = ?2",
                params![name, id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_archetype_attributes_row(
        &mut self,
        id: ArchetypeId,
        attributes: &[String],
    ) -> Result<(), String> {
        let db = &self.db;
        self.require_archetype(db, id)?;
        let attributes =
            trimmed_words("attribute", attributes).map_err(|error| format!("{db}: {error}"))?;
        self.transaction
            .execute(
                "DELETE FROM archetype_attributes WHERE archetype_id = ?1",
                params![id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        {
            let mut insert = self
                .transaction
                .prepare(
                    "INSERT INTO archetype_attributes (archetype_id, attribute) VALUES (?1, ?2)",
                )
                .map_err(|error| format!("{db}: {error}"))?;
            for attribute in &attributes {
                insert
                    .execute(params![id.0, attribute])
                    .map_err(|error| format!("{db}: {error}"))?;
            }
        }
        Ok(())
    }

    fn insert_variant_row(
        &mut self,
        archetype: ArchetypeId,
        name: &str,
    ) -> Result<VariantId, String> {
        let db = &self.db;
        self.require_archetype(db, archetype)?;
        let name = word("variant name", name).map_err(|error| format!("{db}: {error}"))?;
        if let Some(taken) = self.variant_named(db, archetype, &name, None)? {
            return Err(format!(
                "{db}: archetype {archetype} already has a variant named \"{name}\" (id {taken})"
            ));
        }
        self.transaction
            .execute(
                "INSERT INTO archetype_variants (archetype_id, name) VALUES (?1, ?2)",
                params![archetype.0, name],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(VariantId(self.transaction.last_insert_rowid()))
    }

    fn rename_variant_row(&mut self, id: VariantId, name: &str) -> Result<(), String> {
        let db = &self.db;
        let archetype = self.variant_parent(db, id)?;
        let name = word("variant name", name).map_err(|error| format!("{db}: {error}"))?;
        if let Some(taken) = self.variant_named(db, archetype, &name, Some(id))? {
            return Err(format!(
                "{db}: archetype {archetype} already has a variant named \"{name}\" (id {taken})"
            ));
        }
        self.transaction
            .execute(
                "UPDATE archetype_variants SET name = ?1 WHERE id = ?2",
                params![name, id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn delete_archetype_row(&mut self, id: ArchetypeId) -> Result<(), String> {
        let db = &self.db;
        let builtin: Option<Option<String>> = self
            .transaction
            .query_row(
                "SELECT builtin FROM archetypes WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(builtin) = builtin else {
            return Err(format!("{db}: no archetype {id}"));
        };
        if builtin.is_some() {
            return Err(format!(
                "{db}: archetype {id} is built in and cannot be deleted"
            ));
        }
        let references = self.archetype_references(id)?;
        if references > 0 {
            return Err(format!(
                "{db}: archetype {id} is referenced by {references} records or deck versions"
            ));
        }
        self.transaction
            .execute(
                "DELETE FROM archetype_attributes WHERE archetype_id = ?1",
                params![id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        self.transaction
            .execute(
                "DELETE FROM archetype_variants WHERE archetype_id = ?1",
                params![id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        self.transaction
            .execute("DELETE FROM archetypes WHERE id = ?1", params![id.0])
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn delete_variant_row(&mut self, id: VariantId) -> Result<(), String> {
        let db = &self.db;
        self.variant_parent(db, id)?;
        let references = self.variant_references(id)?;
        if references > 0 {
            return Err(format!(
                "{db}: variant {id} is referenced by {references} records or deck versions"
            ));
        }
        self.transaction
            .execute(
                "DELETE FROM archetype_variants WHERE id = ?1",
                params![id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn merge_archetypes_row(&mut self, from: ArchetypeId, into: ArchetypeId) -> Result<(), String> {
        let db = self.db.clone();
        let db = db.as_str();
        let from_row: Option<(String, Option<String>)> = self
            .transaction
            .query_row(
                "SELECT class, builtin FROM archetypes WHERE id = ?1",
                params![from.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some((from_class, from_builtin)) = from_row else {
            return Err(format!("{db}: no archetype {from}"));
        };
        if from_builtin.is_some() {
            return Err(format!(
                "{db}: archetype {from} is built in and cannot be merged away"
            ));
        }
        let into_row: Option<String> = self
            .transaction
            .query_row(
                "SELECT class FROM archetypes WHERE id = ?1",
                params![into.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(into_class) = into_row else {
            return Err(format!("{db}: no archetype {into}"));
        };
        if from == into {
            return Err(format!(
                "{db}: archetype {from} cannot be merged into itself"
            ));
        }
        if from_class != into_class {
            return Err(format!(
                "{db}: archetype {from} is `{from_class}`, not `{into_class}`"
            ));
        }
        let variants: Vec<(i64, String)> = {
            let mut statement = self
                .transaction
                .prepare(
                    "SELECT id, name FROM archetype_variants WHERE archetype_id = ?1 ORDER BY id",
                )
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map(params![from.0], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(|error| format!("{db}: {error}"))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("{db}: {error}"))?
        };
        for (variant_id, name) in variants {
            let existing: Option<i64> = self
                .transaction
                .query_row(
                    "SELECT id FROM archetype_variants WHERE archetype_id = ?1 AND name = ?2",
                    params![into.0, name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|error| format!("{db}: {error}"))?;
            if let Some(target) = existing {
                self.move_variant_references(variant_id, target)?;
                self.transaction
                    .execute(
                        "DELETE FROM archetype_variants WHERE id = ?1",
                        params![variant_id],
                    )
                    .map_err(|error| format!("{db}: {error}"))?;
            } else {
                self.transaction
                    .execute(
                        "UPDATE archetype_variants SET archetype_id = ?1 WHERE id = ?2",
                        params![into.0, variant_id],
                    )
                    .map_err(|error| format!("{db}: {error}"))?;
            }
        }
        self.move_archetype_references(from, into)?;
        self.transaction
            .execute(
                "DELETE FROM archetype_attributes WHERE archetype_id = ?1",
                params![from.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        self.transaction
            .execute("DELETE FROM archetypes WHERE id = ?1", params![from.0])
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn merge_variants_row(&mut self, from: VariantId, into: VariantId) -> Result<(), String> {
        let db = self.db.clone();
        let db = db.as_str();
        let from_parent = self.variant_parent(db, from)?;
        let into_parent = self.variant_parent(db, into)?;
        if from == into {
            return Err(format!("{db}: variant {from} cannot be merged into itself"));
        }
        if from_parent != into_parent {
            return Err(format!(
                "{db}: variant {from} belongs to archetype {from_parent}, not {into_parent}"
            ));
        }
        self.move_variant_references(from.raw(), into.raw())?;
        self.transaction
            .execute(
                "DELETE FROM archetype_variants WHERE id = ?1",
                params![from.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn set_deck_versions_archetype_row(
        &mut self,
        versions: &[DeckVersionId],
        archetype: Option<DeckArchetype>,
    ) -> Result<(), String> {
        let db = &self.db;
        if let Some(chosen) = archetype {
            self.validate_deck_archetype(db, chosen)?;
        }
        for version in versions {
            let class: Option<String> = self
                .transaction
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
            if let Some(chosen) = archetype {
                let deck_class = class_from_word(&class).ok_or_else(|| {
                    format!("{db}: deck version {version} has an unknown class `{class}`")
                })?;
                let chosen_class = self.archetype_class(db, chosen.archetype)?;
                if chosen_class != deck_class {
                    return Err(format!(
                        "{db}: deck version {version} has class `{class}`, but archetype {} is `{}`",
                        chosen.archetype,
                        class_name(chosen_class)
                    ));
                }
            }
            self.transaction
                .execute(
                    "UPDATE deck_versions SET archetype_id = ?1, variant_id = ?2 WHERE id = ?3",
                    params![
                        archetype.map(|chosen| chosen.archetype.raw()),
                        archetype.and_then(|chosen| chosen.variant.map(VariantId::raw)),
                        version.raw()
                    ],
                )
                .map_err(|error| format!("{db}: {error}"))?;
        }
        Ok(())
    }

    /// アーキタイプが存在し、細分を指定していればそのアーキタイプに属することを確かめる。
    fn validate_deck_archetype(&self, db: &str, chosen: DeckArchetype) -> Result<(), String> {
        self.archetype_class_query(db, chosen.archetype)?;
        if let Some(variant) = chosen.variant {
            let actual = self.variant_parent_query(db, variant)?;
            if actual != chosen.archetype {
                return Err(format!(
                    "{db}: variant {variant} belongs to archetype {actual}, not {}",
                    chosen.archetype
                ));
            }
        }
        Ok(())
    }

    fn require_archetype(&self, db: &str, id: ArchetypeId) -> Result<(), String> {
        let exists: Option<i64> = self
            .transaction
            .query_row(
                "SELECT id FROM archetypes WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        if exists.is_none() {
            return Err(format!("{db}: no archetype {id}"));
        }
        Ok(())
    }

    fn archetype_named(
        &self,
        db: &str,
        class: Class,
        name: &str,
        except: Option<ArchetypeId>,
    ) -> Result<Option<i64>, String> {
        let found = match except {
            Some(except) => self.transaction.query_row(
                "SELECT id FROM archetypes WHERE class = ?1 AND name = ?2 AND id != ?3",
                params![class_name(class), name, except.0],
                |row| row.get(0),
            ),
            None => self.transaction.query_row(
                "SELECT id FROM archetypes WHERE class = ?1 AND name = ?2",
                params![class_name(class), name],
                |row| row.get(0),
            ),
        };
        found.optional().map_err(|error| format!("{db}: {error}"))
    }

    fn variant_named(
        &self,
        db: &str,
        archetype: ArchetypeId,
        name: &str,
        except: Option<VariantId>,
    ) -> Result<Option<i64>, String> {
        let found = match except {
            Some(except) => self.transaction.query_row(
                "SELECT id FROM archetype_variants WHERE archetype_id = ?1 AND name = ?2 AND id != ?3",
                params![archetype.0, name, except.0],
                |row| row.get(0),
            ),
            None => self.transaction.query_row(
                "SELECT id FROM archetype_variants WHERE archetype_id = ?1 AND name = ?2",
                params![archetype.0, name],
                |row| row.get(0),
            ),
        };
        found.optional().map_err(|error| format!("{db}: {error}"))
    }

    pub(crate) fn variant_parent(&self, db: &str, id: VariantId) -> Result<ArchetypeId, String> {
        self.variant_parent_query(db, id)
    }

    fn variant_parent_query(&self, db: &str, id: VariantId) -> Result<ArchetypeId, String> {
        let parent: Option<i64> = self
            .transaction
            .query_row(
                "SELECT archetype_id FROM archetype_variants WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        parent
            .map(ArchetypeId)
            .ok_or_else(|| format!("{db}: no variant {id}"))
    }

    pub(crate) fn archetype_class(&self, db: &str, id: ArchetypeId) -> Result<Class, String> {
        self.archetype_class_query(db, id)
    }

    fn archetype_class_query(&self, db: &str, id: ArchetypeId) -> Result<Class, String> {
        let class: Option<String> = self
            .transaction
            .query_row(
                "SELECT class FROM archetypes WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(class) = class else {
            return Err(format!("{db}: no archetype {id}"));
        };
        class_from_word(&class)
            .ok_or_else(|| format!("{db}: archetype {id} has an unknown class `{class}`"))
    }

    fn archetype_references(&self, id: ArchetypeId) -> Result<i64, String> {
        let db = &self.db;
        self.transaction
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM records
                     WHERE first_archetype_id = ?1 OR second_archetype_id = ?1)
                  + (SELECT COUNT(*) FROM deck_versions WHERE archetype_id = ?1)
                  + (SELECT COUNT(*) FROM records r
                     WHERE r.first_variant_id IN
                         (SELECT id FROM archetype_variants WHERE archetype_id = ?1)
                        OR r.second_variant_id IN
                         (SELECT id FROM archetype_variants WHERE archetype_id = ?1))
                  + (SELECT COUNT(*) FROM deck_versions d
                     WHERE d.variant_id IN
                         (SELECT id FROM archetype_variants WHERE archetype_id = ?1))",
                params![id.0],
                |row| row.get(0),
            )
            .map_err(|error| format!("{db}: {error}"))
    }

    fn variant_references(&self, id: VariantId) -> Result<i64, String> {
        let db = &self.db;
        self.transaction
            .query_row(
                "SELECT
                    (SELECT COUNT(*) FROM records
                     WHERE first_variant_id = ?1 OR second_variant_id = ?1)
                  + (SELECT COUNT(*) FROM deck_versions WHERE variant_id = ?1)",
                params![id.0],
                |row| row.get(0),
            )
            .map_err(|error| format!("{db}: {error}"))
    }

    fn move_variant_references(&mut self, from: i64, into: i64) -> Result<(), String> {
        let db = &self.db;
        self.transaction
            .execute(
                "UPDATE records SET
                     first_variant_id = CASE WHEN first_variant_id = ?1 THEN ?2 ELSE first_variant_id END,
                     second_variant_id = CASE WHEN second_variant_id = ?1 THEN ?2 ELSE second_variant_id END
                 WHERE first_variant_id = ?1 OR second_variant_id = ?1",
                params![from, into],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        self.transaction
            .execute(
                "UPDATE deck_versions SET variant_id = ?1 WHERE variant_id = ?2",
                params![into, from],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn move_archetype_references(
        &mut self,
        from: ArchetypeId,
        into: ArchetypeId,
    ) -> Result<(), String> {
        let db = &self.db;
        self.transaction
            .execute(
                "UPDATE records SET
                     first_archetype_id = CASE WHEN first_archetype_id = ?1 THEN ?2 ELSE first_archetype_id END,
                     second_archetype_id = CASE WHEN second_archetype_id = ?1 THEN ?2 ELSE second_archetype_id END
                 WHERE first_archetype_id = ?1 OR second_archetype_id = ?1",
                params![from.0, into.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        self.transaction
            .execute(
                "UPDATE deck_versions SET archetype_id = ?1 WHERE archetype_id = ?2",
                params![into.0, from.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }
}

/// 属性の前後の空白を落として検査する。重複を除き、昇順に並べる。
pub(crate) fn trimmed_words(kind: &str, words: &[String]) -> Result<Vec<String>, String> {
    let mut set = BTreeSet::new();
    for text in words {
        set.insert(word(kind, text)?);
    }
    Ok(set.into_iter().collect())
}

/// 記録の席やデッキの版に付けたアーキタイプと細分の参照先を検査する索引。一覧の各行で共有する。
pub(crate) struct ArchetypeIds {
    pub(crate) archetypes: BTreeSet<i64>,
    /// 細分IDと親のアーキタイプのIDの対応。
    pub(crate) variants: BTreeMap<i64, i64>,
}

impl ArchetypeIds {
    pub(crate) fn read(connection: &Connection, db: &str) -> Result<Self, String> {
        let read = || -> rusqlite::Result<Self> {
            let archetypes = connection
                .prepare("SELECT id FROM archetypes")?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            let variants = connection
                .prepare("SELECT id, archetype_id FROM archetype_variants")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<_, _>>()?;
            Ok(Self {
                archetypes,
                variants,
            })
        };
        read().map_err(|error| format!("{db}: {error}"))
    }
}

/// 席のアーキタイプの列を状態に戻す。表に合わない組と知らない語はエラー。
pub(crate) fn parse_seat_state(
    db: &str,
    record: RecordId,
    seat: Seat,
    source: &str,
    archetype: Option<i64>,
    variant: Option<i64>,
    ids: &ArchetypeIds,
) -> Result<SeatArchetype, String> {
    let seat = match seat {
        Seat::First => "first",
        Seat::Second => "second",
    };
    let source = ArchetypeSource::from_word(source).ok_or_else(|| {
        format!("{db}: record {record} {seat} seat has unknown archetype source `{source}`")
    })?;
    let check_variant = |archetype: i64,
                         variant: Option<i64>|
     -> Result<Option<VariantId>, String> {
        if !ids.archetypes.contains(&archetype) {
            return Err(format!(
                "{db}: record {record} {seat} seat names missing archetype {archetype}"
            ));
        }
        match variant {
            None => Ok(None),
            Some(variant) => {
                let parent = ids.variants.get(&variant).copied().ok_or_else(|| {
                    format!("{db}: record {record} {seat} seat names missing variant {variant}")
                })?;
                if parent != archetype {
                    return Err(format!(
                        "{db}: record {record} {seat} seat variant {variant} belongs to archetype {parent}, not {archetype}"
                    ));
                }
                Ok(Some(VariantId(variant)))
            }
        }
    };
    match source {
        ArchetypeSource::None => {
            if archetype.is_some() || variant.is_some() {
                return Err(format!(
                    "{db}: record {record} {seat} seat is unconfirmed but has a type or variant"
                ));
            }
            Ok(SeatArchetype::None)
        }
        ArchetypeSource::Auto => {
            let Some(archetype) = archetype else {
                return Err(format!(
                    "{db}: record {record} {seat} seat is auto but has no type"
                ));
            };
            let variant = check_variant(archetype, variant)?;
            Ok(SeatArchetype::Auto {
                archetype: ArchetypeId(archetype),
                variant,
            })
        }
        ArchetypeSource::User => {
            let Some(archetype) = archetype else {
                if variant.is_some() {
                    return Err(format!(
                        "{db}: record {record} {seat} seat has a variant without a type"
                    ));
                }
                return Ok(SeatArchetype::User { chosen: None });
            };
            let variant = check_variant(archetype, variant)?;
            Ok(SeatArchetype::User {
                chosen: Some(DeckArchetype {
                    archetype: ArchetypeId(archetype),
                    variant,
                }),
            })
        }
    }
}
