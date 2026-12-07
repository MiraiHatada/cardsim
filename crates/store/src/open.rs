//! DBのファイルを開くことと、表の版 [arch:user-store.db] [arch:user-store.version]。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, Transaction};

use crate::record::{RECORDS_SCHEMA, upgrade_environments, upgrade_records, upgrade_seat_classes};

/// 版を1つずつ上げる段。
/// `MIGRATIONS[n]` は版 `n` のファイルを版 `n + 1` にする [arch:user-store.version]。
/// 段は足すだけで、済んだ段を書き換えない。
const MIGRATIONS: &[Step] = &[
    Step::Sql(DECKS_SCHEMA),
    Step::Sql(RECORDS_SCHEMA),
    Step::LimitsAndRecords,
    Step::SeatClass,
    Step::Sql(DECKS_CREATED_COLUMNS),
    Step::CardSetColumn,
];

/// 版を上げる段。
enum Step {
    /// 表を変えるSQL。
    Sql(&'static str),
    /// 版2→3。
    /// 一覧の連番の列を足し、記録と仮定のシートの見出しを `format` の行に直し、検索の欄を作り直す。
    LimitsAndRecords,
    /// 版3→4。デッキのクラスを必須にし、記録と仮定のシートの区画の `class` を席へ移す。
    SeatClass,
    /// 版5→6。弾の意味の列を `card_set`・`created_card_set` にし、記録と仮定のシートの `format` の行を `environment:<弾>.<リビジョン>` に直す。
    CardSetColumn,
}

/// このビルドが知っている表の版 [arch:user-store.version]。段の数と同じ。
pub const STORE_VERSION: i64 = MIGRATIONS.len() as i64;

/// 版0を1にする段：デッキの表 [arch:user-store.deck]。
const DECKS_SCHEMA: &str = "
CREATE TABLE decks (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE TABLE deck_cards (
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (deck_id, card_id)
);
";

/// 版2を3にする段の前半：デッキと記録の表に禁止・制限の一覧の連番の列を足す。
/// 続けて [`upgrade_records`] が記録と仮定のシートの見出しを `format` の行に直す。
const LIMITS_SCHEMA: &str = "
ALTER TABLE decks ADD COLUMN limits INTEGER;
ALTER TABLE records ADD COLUMN limits INTEGER;
";

/// 版3を4にする段の前半：デッキの `class` を必須にした表に作り直す。
/// 続けて [`upgrade_seat_classes`] が記録と仮定のシートの区画の `class` を席へ移す。
const DECKS_CLASS_SCHEMA: &str = "
CREATE TABLE decks_with_class (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    class TEXT NOT NULL,
    format TEXT NOT NULL,
    environment INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    limits INTEGER
);
INSERT INTO decks_with_class
    (id, name, class, format, environment, revision, added_at, updated_at, deleted_at, limits)
    SELECT id, name, class, format, environment, revision, added_at, updated_at, deleted_at, limits
    FROM decks;
DROP TABLE decks;
ALTER TABLE decks_with_class RENAME TO decks;
";

/// 版4を5にする段：デッキの弾・リビジョン・一覧の連番の列を、組んだときの環境を表す `created_*` の名前へ変える。
/// 値は変えない [arch:user-store.deck]。
const DECKS_CREATED_COLUMNS: &str = "
ALTER TABLE decks RENAME COLUMN environment TO created_environment;
ALTER TABLE decks RENAME COLUMN revision TO created_revision;
ALTER TABLE decks RENAME COLUMN limits TO created_limits;
";

/// 版5を6にする段の前半：弾の番号を持つ列を `card_set`・`created_card_set` にする。`revision` は連番なので変えない。
/// 続けて [`upgrade_environments`] が記録と仮定のシートの `format` の行を新しい形に直す。
const CARD_SET_COLUMNS: &str = "
ALTER TABLE records RENAME COLUMN environment TO card_set;
ALTER TABLE decks RENAME COLUMN created_environment TO created_card_set;
";

/// 利用者のDB `user/cardsim.db` を開いたもの [arch:user-store.db]。
pub struct UserStore {
    pub(crate) path: PathBuf,
    pub(crate) connection: Connection,
}

impl UserStore {
    /// `path` のDBを開く。無ければディレクトリとファイルを作る。
    ///
    /// 古い版のファイルは、残りの段を同じトランザクションの中で順に当てて今の版にする。
    /// 知らない版はエラーにし、ファイルを変えない [arch:user-store.version]。
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        let mut connection =
            Connection::open(path).map_err(|error| database_error(path, &error))?;
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|error| database_error(path, &error))?;
        let Some(steps) = usize::try_from(version)
            .ok()
            .and_then(|done| MIGRATIONS.get(done..))
        else {
            return Err(format!(
                "{}: unknown store version {version} (this build knows {STORE_VERSION}); \
                 refusing to touch it",
                path.display()
            ));
        };
        use_wal(path, &connection)?;
        if !steps.is_empty() {
            // 段3が `decks` を作り直すので、`DROP TABLE` が `deck_cards` を連鎖で消さないようトランザクションの前に外部キーを切る。
            // 開き終えたら効かせる。
            connection
                .execute_batch("PRAGMA foreign_keys = OFF")
                .map_err(|error| database_error(path, &error))?;
            let transaction = connection
                .transaction()
                .map_err(|error| database_error(path, &error))?;
            for step in steps {
                match step {
                    Step::Sql(sql) => transaction
                        .execute_batch(sql)
                        .map_err(|error| database_error(path, &error))?,
                    Step::LimitsAndRecords => {
                        transaction
                            .execute_batch(LIMITS_SCHEMA)
                            .map_err(|error| database_error(path, &error))?;
                        upgrade_records(&transaction)
                            .map_err(|error| format!("{}: {error}", path.display()))?;
                    }
                    Step::SeatClass => {
                        check_deck_classes(path, &transaction)?;
                        transaction
                            .execute_batch(DECKS_CLASS_SCHEMA)
                            .map_err(|error| database_error(path, &error))?;
                        upgrade_seat_classes(&transaction)
                            .map_err(|error| format!("{}: {error}", path.display()))?;
                    }
                    Step::CardSetColumn => {
                        transaction
                            .execute_batch(CARD_SET_COLUMNS)
                            .map_err(|error| database_error(path, &error))?;
                        upgrade_environments(&transaction)
                            .map_err(|error| format!("{}: {error}", path.display()))?;
                    }
                }
            }
            transaction
                .pragma_update(None, "user_version", STORE_VERSION)
                .map_err(|error| database_error(path, &error))?;
            transaction
                .commit()
                .map_err(|error| database_error(path, &error))?;
        }
        foreign_keys_on(path, &connection)?;
        Ok(Self {
            path: path.to_path_buf(),
            connection,
        })
    }

    /// ファイルのパス。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 書き込みのトランザクションを始める [arch:user-store.write]。`commit` するまで表は変わらない。
    ///
    /// 行を入れた後に呼んだ側が検査し、そこでエラーを返せばトランザクションは捨てられる。
    pub fn write(&mut self) -> Result<StoreWrite<'_>, String> {
        let db = self.path.display().to_string();
        let transaction = self
            .connection
            .transaction()
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(StoreWrite {
            transaction,
            db,
            broken: false,
        })
    }
}

/// 書き込みのトランザクション [arch:user-store.write]。
/// `commit` するまで表は変わらず、捨てれば書いた行は残らない。
pub struct StoreWrite<'a> {
    pub(crate) transaction: Transaction<'a>,
    pub(crate) db: String,
    /// 途中で失敗したトランザクション。確定させない。
    pub(crate) broken: bool,
}

impl StoreWrite<'_> {
    /// トランザクションを確定する。途中で失敗していれば何も書かずにエラーにする。
    pub fn commit(self) -> Result<(), String> {
        if self.broken {
            return Err(format!(
                "{}: the write failed, so nothing is committed",
                self.db
            ));
        }
        self.transaction
            .commit()
            .map_err(|error| format!("{}: {error}", self.db))
    }
}

/// 版3のデッキが、クラスを決められるかを確かめる。
/// 空のクラス、リーダーになれないニュートラル、知らない語は、そのデッキのIDを出して段を止める。
/// カードから推し量らない。
fn check_deck_classes(path: &Path, transaction: &Transaction<'_>) -> Result<(), String> {
    let mut statement = transaction
        .prepare("SELECT id, class FROM decks ORDER BY id")
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?))
        })
        .map_err(|error| format!("{}: {error}", path.display()))?;
    for row in rows {
        let (id, class) = row.map_err(|error| format!("{}: {error}", path.display()))?;
        match class.as_deref() {
            None | Some("") => {
                return Err(format!(
                    "{}: deck {id} has no class, and the class is required now",
                    path.display()
                ));
            }
            Some("neutral") => {
                return Err(format!(
                    "{}: deck {id} has the neutral class, which a leader cannot have",
                    path.display()
                ));
            }
            Some(word) if crate::deck::class_from_word(word).is_some() => {}
            Some(word) => {
                return Err(format!(
                    "{}: deck {id} has an unknown class `{word}`",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

/// WALにして、画面と開発の道具が同時に開けるようにする [arch:user-store.db]。
fn use_wal(path: &Path, connection: &Connection) -> Result<(), String> {
    let mode: String = connection
        .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
        .map_err(|error| database_error(path, &error))?;
    if mode.eq_ignore_ascii_case("wal") {
        Ok(())
    } else {
        Err(format!(
            "{}: cannot use WAL (journal mode is {mode})",
            path.display()
        ))
    }
}

/// 外部キーを効かせる（接続ごとの設定）。
fn foreign_keys_on(path: &Path, connection: &Connection) -> Result<(), String> {
    connection
        .execute_batch("PRAGMA foreign_keys = ON")
        .map_err(|error| database_error(path, &error))
}

/// DBのエラーの1行。
fn database_error(path: &Path, error: &rusqlite::Error) -> String {
    format!("{}: {error}", path.display())
}

/// UNIXの秒。時刻は shell のものがここで入る [arch:user-store.deck]。
pub(crate) fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}
