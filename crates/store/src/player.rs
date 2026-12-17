//! プレイヤーの表。
//!
//! 記録の席に当てるプレイヤーの一覧。「自分」は決まったID 1の行で、名前は空から始まる。
//! 「不明」も決まった行で、名前を持たず、名前を付けられず、消せない。
//! 名前は重ならず、どの記録にも当たっていなければ消せる。

use std::fmt;

use rusqlite::{OptionalExtension, params};

use crate::deck::word;
use crate::open::{StoreRead, StoreWrite, UserStore};

/// プレイヤーの変わらないID。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlayerId(i64);

impl PlayerId {
    /// 利用者自身の行。消せない。
    pub const SELF: Self = Self(1);

    /// 不明。名前を持たず、名前を付けられず、消せない。
    /// 利用者が足す行には SQLite が正の rowid を振るので、負の値はどの利用者の行とも重ならない。
    pub const UNKNOWN: Self = Self(-1);

    /// 表の `id` の値から作る。
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /// 表の `id` の値。
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// プレイヤーの表の1行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub id: PlayerId,
    /// 名前。利用者がまだ付けていなければ `None`（「自分」と「不明」の行だけが空でありうる）。
    pub name: Option<String>,
}

impl UserStore {
    /// プレイヤーを `id` の昇順で返す。
    pub fn players(&self) -> Result<Vec<Player>, String> {
        self.read()?.players()
    }
}

impl StoreRead<'_> {
    /// プレイヤーを `id` の昇順で返す。
    pub fn players(&self) -> Result<Vec<Player>, String> {
        let db = &self.db;
        let mut statement = self
            .transaction
            .prepare("SELECT id, name FROM players ORDER BY id")
            .map_err(|error| format!("{db}: {error}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok(Player {
                    id: PlayerId(row.get(0)?),
                    name: row.get(1)?,
                })
            })
            .map_err(|error| format!("{db}: {error}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("{db}: {error}"))
    }
}

impl StoreWrite<'_> {
    /// プレイヤーを足す。名前は前後の空白を落とし、空と制御文字と重なる名前を断る。
    pub fn insert_player(&mut self, name: &str) -> Result<PlayerId, String> {
        let result = self.insert_player_row(name);
        self.finish(result)
    }

    /// プレイヤーの名前を変える。「自分」も変えられる。「不明」は変えられない。
    /// 同じ名前なら成功にして何もしない。
    pub fn rename_player(&mut self, id: PlayerId, name: &str) -> Result<(), String> {
        let result = self.rename_player_row(id, name);
        self.finish(result)
    }

    /// プレイヤーを消す。「自分」と「不明」、いずれかの記録の席に当てたプレイヤー（ごみ箱の記録も数える）は消せない。
    pub fn delete_player(&mut self, id: PlayerId) -> Result<(), String> {
        let result = self.delete_player_row(id);
        self.finish(result)
    }

    fn insert_player_row(&mut self, name: &str) -> Result<PlayerId, String> {
        let db = &self.db;
        let name = word("player name", name).map_err(|error| format!("{db}: {error}"))?;
        if let Some(taken) = self.named_player(&name, None)? {
            return Err(format!(
                "{db}: a player named \"{name}\" already exists (id {taken})"
            ));
        }
        self.transaction
            .execute("INSERT INTO players (name) VALUES (?1)", params![name])
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(PlayerId(self.transaction.last_insert_rowid()))
    }

    fn rename_player_row(&mut self, id: PlayerId, name: &str) -> Result<(), String> {
        let db = &self.db;
        if id == PlayerId::UNKNOWN {
            return Err(format!(
                "{db}: player {id} is the unnamed player and cannot be renamed"
            ));
        }
        let current: Option<Option<String>> = self
            .transaction
            .query_row(
                "SELECT name FROM players WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        let Some(current) = current else {
            return Err(format!("{db}: no player {id}"));
        };
        let name = word("player name", name).map_err(|error| format!("{db}: {error}"))?;
        if current.as_deref() == Some(name.as_str()) {
            return Ok(());
        }
        if let Some(taken) = self.named_player(&name, Some(id))? {
            return Err(format!(
                "{db}: a player named \"{name}\" already exists (id {taken})"
            ));
        }
        self.transaction
            .execute(
                "UPDATE players SET name = ?1 WHERE id = ?2",
                params![name, id.0],
            )
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    fn delete_player_row(&mut self, id: PlayerId) -> Result<(), String> {
        let db = &self.db;
        if id == PlayerId::SELF {
            return Err(format!(
                "{db}: player {id} is the user and cannot be deleted"
            ));
        }
        if id == PlayerId::UNKNOWN {
            return Err(format!(
                "{db}: player {id} is the unnamed player and cannot be deleted"
            ));
        }
        let exists: Option<i64> = self
            .transaction
            .query_row(
                "SELECT id FROM players WHERE id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("{db}: {error}"))?;
        if exists.is_none() {
            return Err(format!("{db}: no player {id}"));
        }
        let bound: i64 = self
            .transaction
            .query_row(
                "SELECT COUNT(*) FROM records WHERE first_player_id = ?1 OR second_player_id = ?1",
                params![id.0],
                |row| row.get(0),
            )
            .map_err(|error| format!("{db}: {error}"))?;
        if bound > 0 {
            return Err(format!(
                "{db}: player {id} is bound to {bound} records; unbind them first"
            ));
        }
        self.transaction
            .execute("DELETE FROM players WHERE id = ?1", params![id.0])
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(())
    }

    /// `name` を持つプレイヤーのID。`except` のプレイヤーは数えない。
    fn named_player(&self, name: &str, except: Option<PlayerId>) -> Result<Option<i64>, String> {
        let db = &self.db;
        let found = match except {
            Some(except) => self.transaction.query_row(
                "SELECT id FROM players WHERE name = ?1 AND id != ?2",
                params![name, except.raw()],
                |row| row.get(0),
            ),
            None => self.transaction.query_row(
                "SELECT id FROM players WHERE name = ?1",
                params![name],
                |row| row.get(0),
            ),
        };
        found.optional().map_err(|error| format!("{db}: {error}"))
    }
}
