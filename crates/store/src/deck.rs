//! デッキの表 [arch:user-store.deck] [arch:user-store.format] [arch:user-store.export] [arch:user-store.trash]。

use std::fmt;

use cardsim_core::{CardId, Class};
use cardsim_kamo::{Annotated, Annotations, CardEntry, DeckBody, DeckFile, class_name};
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};
use rusqlite::{OptionalExtension, params};

use crate::open::{StoreWrite, UserStore, unix_seconds};

/// デッキの変わらないID [arch:user-store.deck]。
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

/// 表に書くデッキ1件。
/// 名前・クラス・形式・カードの行は呼んだ側が確定した値 [arch:user-store.format]。
#[derive(Clone, Copy, Debug)]
pub struct NewDeck<'a> {
    /// 取り込むときに確定したデッキ名。空にしない。
    pub name: &'a str,
    /// デッキのクラス。省けない。
    pub class: Class,
    /// 取り込むときに確定した形式。
    /// 形式の語は目当ての形式、環境と一覧の連番は組んだときの環境 [arch:user-store.format]。
    /// 省けない。
    pub format: Format,
    /// カードの行。カードIDの昇順で、同じIDを2度書かない。
    pub cards: &'a [CardEntry],
}

/// DBのデッキ1件。表の1行と、そのカードの行から戻した `.damo` の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredDeck {
    pub id: DeckId,
    /// 名前・クラス・カードと、取り込んだときに確定した `format` を持つ。
    /// `format` は必ずある。
    /// 形式の語は目当ての形式、環境と一覧の連番は組んだときの環境。
    pub file: DeckFile,
}

impl StoredDeck {
    /// 取り込んだときに確定したデッキ名。
    pub fn name(&self) -> &str {
        self.file.deck.name().unwrap_or_default()
    }
}

impl UserStore {
    /// ごみ箱に入っていないデッキを、`id` の昇順で返す。
    pub fn list_decks(&self) -> Result<Vec<StoredDeck>, String> {
        self.decks("deleted_at IS NULL")
    }

    /// ごみ箱のデッキを、`id` の昇順で返す。
    pub fn trashed_decks(&self) -> Result<Vec<StoredDeck>, String> {
        self.decks("deleted_at IS NOT NULL")
    }

    /// 1件のデッキを読む。無ければ `None`。ごみ箱の中のデッキも読める。
    pub fn deck(&self, id: DeckId) -> Result<Option<StoredDeck>, String> {
        let db = self.path.display().to_string();
        let row = self
            .connection
            .query_row(
                "SELECT id, name, class, format, created_card_set, created_revision, created_limits FROM decks WHERE id = ?1",
                params![id.0],
                |row| {
                    Ok(Row {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        class: row.get(2)?,
                        format: row.get(3)?,
                        created_card_set: row.get(4)?,
                        created_revision: row.get(5)?,
                        created_limits: row.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        row.map(|row| self.stored_deck(row)).transpose()
    }

    /// デッキをごみ箱に入れる [arch:user-store.trash]。完全に消す口は無い。
    pub fn trash_deck(&mut self, id: DeckId) -> Result<(), String> {
        let db = self.path.display().to_string();
        let changed = self
            .connection
            .execute(
                "UPDATE decks SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
                params![unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        if changed == 0 {
            return Err(format!("{db}: no deck {id}"));
        }
        Ok(())
    }

    /// ごみ箱のデッキを戻す [arch:user-store.trash]。
    pub fn restore_deck(&mut self, id: DeckId) -> Result<(), String> {
        let db = self.path.display().to_string();
        let changed = self
            .connection
            .execute(
                "UPDATE decks SET deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
                params![unix_seconds(), id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        if changed == 0 {
            return Err(format!("{db}: no deck {id}"));
        }
        Ok(())
    }

    /// `condition` を満たすデッキを `id` の昇順で返す。
    fn decks(&self, condition: &str) -> Result<Vec<StoredDeck>, String> {
        let db = self.path.display().to_string();
        let sql = format!(
            "SELECT id, name, class, format, created_card_set, created_revision, created_limits FROM decks \
             WHERE {condition} ORDER BY id"
        );
        let rows: Vec<Row> = {
            let mut statement = self
                .connection
                .prepare(&sql)
                .map_err(|error| format!("{db}: {error}"))?;
            let rows = statement
                .query_map([], |row| {
                    Ok(Row {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        class: row.get(2)?,
                        format: row.get(3)?,
                        created_card_set: row.get(4)?,
                        created_revision: row.get(5)?,
                        created_limits: row.get(6)?,
                    })
                })
                .map_err(|error| format!("{db}: {error}"))?;
            rows.collect::<Result<Vec<Row>, _>>()
                .map_err(|error| format!("{db}: {error}"))?
        };
        rows.into_iter().map(|row| self.stored_deck(row)).collect()
    }

    /// 表の1行とカードの行から、デッキ1件を組み立てる。
    fn stored_deck(&self, row: Row) -> Result<StoredDeck, String> {
        let db = self.path.display().to_string();
        let class = class_from_word(&row.class)
            .ok_or_else(|| format!("{db}: deck {} has an unknown class `{}`", row.id, row.class))?;
        if class == Class::Neutral {
            return Err(format!(
                "{db}: deck {} has the neutral class, which a leader cannot have",
                row.id
            ));
        }
        let kind = format_kind(&row.format, row.created_limits).ok_or_else(|| {
            format!(
                "{db}: deck {} has an unknown format `{}`",
                row.id, row.format
            )
        })?;
        let card_set = u8::try_from(row.created_card_set).map_err(|_| {
            format!(
                "{db}: deck {} has card set {}",
                row.id, row.created_card_set
            )
        })?;
        let revision = u8::try_from(row.created_revision).map_err(|_| {
            format!(
                "{db}: deck {} has revision {}",
                row.id, row.created_revision
            )
        })?;
        let environment = Environment::try_new(card_set, revision).ok_or_else(|| {
            format!(
                "{db}: deck {} has card set {card_set} outside the card ID digits",
                row.id
            )
        })?;
        let mut statement = self
            .connection
            .prepare("SELECT card_id, count FROM deck_cards WHERE deck_id = ?1 ORDER BY card_id")
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map(params![row.id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(|error| format!("{db}: {error}"))?;
        let mut cards = Vec::new();
        for card in rows {
            let (card, count) = card.map_err(|error| format!("{db}: {error}"))?;
            let card = u32::try_from(card)
                .map_err(|_| format!("{db}: deck {} has card id {card}", row.id))?;
            let count = u32::try_from(count)
                .map_err(|_| format!("{db}: deck {} has count {count}", row.id))?;
            cards.push(Annotated::new(CardEntry {
                id: CardId::new(card),
                count,
            }));
        }
        Ok(StoredDeck {
            id: DeckId(row.id),
            file: DeckFile {
                header: Annotations::empty(),
                format: Some(Annotated::new(Format::new(kind, environment))),
                class: Annotated::new(class),
                deck: DeckBody {
                    name: Some(Annotated::new(row.name)),
                    cards,
                },
            },
        })
    }
}

impl StoreWrite<'_> {
    /// デッキ1件を表に入れる。カードは組（カードID・枚数）で1行。
    pub fn insert_deck(&mut self, deck: &NewDeck<'_>) -> Result<DeckId, String> {
        let result = self.insert(deck);
        if result.is_err() {
            self.broken = true;
        }
        result
    }

    fn insert(&mut self, deck: &NewDeck<'_>) -> Result<DeckId, String> {
        let db = &self.db;
        let now = unix_seconds();
        self.transaction
            .execute(
                "INSERT INTO decks (name, class, format, created_card_set, created_revision, created_limits, added_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![
                    deck.name,
                    class_name(deck.class),
                    deck.format.kind.as_str(),
                    i64::from(deck.format.environment.card_set.number()),
                    i64::from(deck.format.environment.revision),
                    deck.format.limits().map(|limits| i64::from(limits.serial)),
                    now,
                ],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        let id = self.transaction.last_insert_rowid();
        {
            let mut insert = self
                .transaction
                .prepare("INSERT INTO deck_cards (deck_id, card_id, count) VALUES (?1, ?2, ?3)")
                .map_err(|error| format!("{db}: {error}"))?;
            for card in deck.cards {
                insert
                    .execute(params![id, i64::from(card.id.raw()), i64::from(card.count)])
                    .map_err(|error| format!("{db}: {error}"))?;
            }
        }
        Ok(DeckId(id))
    }
}

/// 表の1行。
struct Row {
    id: i64,
    name: String,
    class: String,
    format: String,
    created_card_set: i64,
    created_revision: i64,
    created_limits: Option<i64>,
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
/// 一覧を持つのはアンリミテッドだけ [arch:user-store.format]。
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
