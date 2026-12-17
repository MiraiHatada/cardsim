//! DBのファイルを開くことと、表の版。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::record::{
    RECORDS_SCHEMA, upgrade_environments, upgrade_move_counts, upgrade_records,
    upgrade_seat_classes,
};

/// 版を1つずつ上げる段。
/// `MIGRATIONS[n]` は版 `n` のファイルを版 `n + 1` にする。
/// 段は足すだけで、済んだ段の表の変え方と意味を書き換えない。
/// 記録の原文を読む段は今の読み手で読むので、`.kamo` の文法を変えたら、その段に読む前の前処理を足す。
const MIGRATIONS: &[Step] = &[
    Step::Sql(DECKS_SCHEMA),
    Step::Sql(RECORDS_SCHEMA),
    Step::LimitsAndRecords,
    Step::SeatClass,
    Step::Sql(DECKS_CREATED_COLUMNS),
    Step::CardSetColumn,
    Step::Sql(DECK_VERSIONS_SCHEMA),
    Step::Sql(RECORD_FIELDS_SCHEMA),
    Step::Sql(RECORD_NAME_SCHEMA),
    Step::UnknownPlayer,
    Step::MoveCount,
    Step::TrashOrder,
    Step::Sql(RECORDS_AUTOINCREMENT_SCHEMA),
    Step::Sql(ARCHETYPES_SCHEMA),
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
    /// 版9→10。「不明」の行を足す。既存の行と記録は変えない。
    UnknownPlayer,
    /// 版10→11。記録の `steps` を、選択とエクストラPPの有効化を数えない手数に原文から数え直す。
    MoveCount,
    /// 版11→12。デッキと記録に、ごみ箱へ入れた順番の列を足す。
    /// 今ごみ箱にある行は、`deleted_at` をそのまま順番にする。
    TrashOrder,
}

/// このビルドが知っている表の版。段の数と同じ。
pub const STORE_VERSION: i64 = MIGRATIONS.len() as i64;

/// 版0を1にする段：デッキの表。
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
/// 値は変えない。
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

/// 版6を7にする段：デッキの中身を、書き換えない版の表に移し、デッキにメモとタグを持たせる。
///
/// 今あるデッキの中身は版1になる。`saved_at` はデッキの `added_at`。
/// 版の行とカードの行を書き換えるのは移行の段だけ。ほかの書き込みは行を足すだけ。
const DECK_VERSIONS_SCHEMA: &str = "
CREATE TABLE deck_versions (
    id INTEGER PRIMARY KEY,
    deck_id INTEGER NOT NULL REFERENCES decks(id),
    number INTEGER NOT NULL,
    format TEXT NOT NULL,
    created_card_set INTEGER NOT NULL,
    created_revision INTEGER NOT NULL,
    created_limits INTEGER,
    saved_at INTEGER NOT NULL,
    UNIQUE (deck_id, number)
);
CREATE TABLE deck_version_cards (
    version_id INTEGER NOT NULL REFERENCES deck_versions(id),
    card_id INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (version_id, card_id)
);
CREATE TABLE deck_tags (
    deck_id INTEGER NOT NULL REFERENCES decks(id),
    tag TEXT NOT NULL,
    PRIMARY KEY (deck_id, tag)
);
INSERT INTO deck_versions
    (deck_id, number, format, created_card_set, created_revision, created_limits, saved_at)
    SELECT id, 1, format, created_card_set, created_revision, created_limits, added_at
    FROM decks;
INSERT INTO deck_version_cards (version_id, card_id, count)
    SELECT v.id, c.card_id, c.count
    FROM deck_cards c JOIN deck_versions v ON v.deck_id = c.deck_id;
DROP TABLE deck_cards;
ALTER TABLE decks ADD COLUMN memo TEXT NOT NULL DEFAULT '';
ALTER TABLE decks DROP COLUMN format;
ALTER TABLE decks DROP COLUMN created_card_set;
ALTER TABLE decks DROP COLUMN created_revision;
ALTER TABLE decks DROP COLUMN created_limits;
";

/// 版7を8にする段：記録に、席のプレイヤー・席のデッキの版・対戦の種類・対戦の時刻・タグ・メモを足す。
///
/// 「自分」は `players` のID 1の行で、名前は空（NULL）から始まる。
/// 今ある記録の欄は空のままにする（取り込んだ記録か自分で指した記録かを原文から区別できない）。
const RECORD_FIELDS_SCHEMA: &str = "
CREATE TABLE players (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE,
    CHECK (id = 1 OR name IS NOT NULL)
);
INSERT INTO players (id, name) VALUES (1, NULL);
CREATE TABLE record_tags (
    record_id INTEGER NOT NULL REFERENCES records(id),
    tag TEXT NOT NULL,
    PRIMARY KEY (record_id, tag)
);
ALTER TABLE records ADD COLUMN first_player_id INTEGER REFERENCES players(id);
ALTER TABLE records ADD COLUMN second_player_id INTEGER REFERENCES players(id);
ALTER TABLE records ADD COLUMN first_deck_version_id INTEGER REFERENCES deck_versions(id);
ALTER TABLE records ADD COLUMN second_deck_version_id INTEGER REFERENCES deck_versions(id);
ALTER TABLE records ADD COLUMN match_kind TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE records ADD COLUMN played_at INTEGER;
ALTER TABLE records ADD COLUMN memo TEXT NOT NULL DEFAULT '';
";

/// 版8を9にする段：記録に名前を足す。空の名前は、名前を付けていない記録。
const RECORD_NAME_SCHEMA: &str = "
ALTER TABLE records ADD COLUMN name TEXT NOT NULL DEFAULT '';
";

/// 版9を10にする段：プレイヤーの表に「不明」（ID -1、名前は空）の行を足す。
///
/// 「自分」（ID 1）と同じく、名前の空の行を許すように検査を組み直す。
/// 利用者が足した行と、席が参照する行は変えない。
const UNKNOWN_PLAYER_SCHEMA: &str = "
CREATE TABLE players_with_unknown (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE,
    CHECK (id IN (1, -1) OR name IS NOT NULL)
);
INSERT INTO players_with_unknown (id, name) SELECT id, name FROM players;
INSERT INTO players_with_unknown (id, name) VALUES (-1, NULL);
DROP TABLE players;
ALTER TABLE players_with_unknown RENAME TO players;
";

/// 版11を12にする段：デッキと記録に、ごみ箱へ入れた順番の列を足す。
///
/// `deleted_at` は秒までしか持たないので、同じ秒に入れたものの前後を決められない。
/// 移行前からごみ箱にある行は、`deleted_at` を `trash_order` に写す。
/// 移行後は `deleted_at` の新しい順（同じ秒なら `id` の大きい順）に並ぶ。
const TRASH_ORDER_SCHEMA: &str = "
ALTER TABLE decks ADD COLUMN trash_order INTEGER;
ALTER TABLE records ADD COLUMN trash_order INTEGER;
UPDATE decks SET trash_order = deleted_at WHERE deleted_at IS NOT NULL;
UPDATE records SET trash_order = deleted_at WHERE deleted_at IS NOT NULL;
";

/// 版13を14にする段：デッキのアーキタイプ・属性・細分の表を足し、記録の席とデッキの版にアーキタイプの列を足す。
/// 組み込みのアーキタイプの行は、ここでは作らない。
const ARCHETYPES_SCHEMA: &str = "
CREATE TABLE archetypes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    class TEXT NOT NULL,
    builtin TEXT UNIQUE,
    name TEXT,
    UNIQUE (class, name),
    CHECK (builtin IS NOT NULL OR name IS NOT NULL)
);
CREATE TABLE archetype_attributes (
    archetype_id INTEGER NOT NULL REFERENCES archetypes(id),
    attribute TEXT NOT NULL,
    PRIMARY KEY (archetype_id, attribute)
);
CREATE TABLE archetype_variants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    archetype_id INTEGER NOT NULL REFERENCES archetypes(id),
    name TEXT NOT NULL,
    UNIQUE (archetype_id, name)
);
ALTER TABLE deck_versions ADD COLUMN archetype_id INTEGER REFERENCES archetypes(id);
ALTER TABLE deck_versions ADD COLUMN variant_id INTEGER REFERENCES archetype_variants(id);
ALTER TABLE records ADD COLUMN first_archetype_id INTEGER REFERENCES archetypes(id);
ALTER TABLE records ADD COLUMN first_variant_id INTEGER REFERENCES archetype_variants(id);
ALTER TABLE records ADD COLUMN first_archetype_source TEXT NOT NULL DEFAULT 'none';
ALTER TABLE records ADD COLUMN second_archetype_id INTEGER REFERENCES archetypes(id);
ALTER TABLE records ADD COLUMN second_variant_id INTEGER REFERENCES archetype_variants(id);
ALTER TABLE records ADD COLUMN second_archetype_source TEXT NOT NULL DEFAULT 'none';
";

/// 版12を13にする段：記録の番号を使い回さないように、表を作り直して `records.id` に `AUTOINCREMENT` を付ける。
///
/// `INTEGER PRIMARY KEY` だけでは、最大の番号の行を消すと次の行に同じ番号を振ることがある。
/// 番号を使い回すと、消した記録のタブを開いたまま名前を変えたときに、別の記録の名前を書き換えてしまう。
/// 採番はSQLiteに任せる。`guesses`・`record_tags` の行と、それらが指す記録のIDは変えない。
/// 表を作り直す間は `UserStore::open` が外部キー制約を無効にする。
const RECORDS_AUTOINCREMENT_SCHEMA: &str = "
CREATE TABLE records_with_ids (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    text TEXT NOT NULL,
    original_text TEXT,
    added_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    hash TEXT NOT NULL,
    kind TEXT NOT NULL,
    format TEXT NOT NULL,
    card_set INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    limits INTEGER,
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
    from_step INTEGER,
    first_player_id INTEGER REFERENCES players(id),
    second_player_id INTEGER REFERENCES players(id),
    first_deck_version_id INTEGER REFERENCES deck_versions(id),
    second_deck_version_id INTEGER REFERENCES deck_versions(id),
    match_kind TEXT NOT NULL DEFAULT 'unknown',
    played_at INTEGER,
    memo TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '',
    trash_order INTEGER
);
INSERT INTO records_with_ids (
    id, text, original_text, added_at, updated_at, deleted_at, hash, kind, format, card_set,
    revision, limits, first_player, first_agent, first_deck_name, first_class, second_player,
    second_agent, second_deck_name, second_class, viewpoint, result, steps, turns, from_hash,
    from_step, first_player_id, second_player_id, first_deck_version_id,
    second_deck_version_id, match_kind, played_at, memo, name, trash_order
)
SELECT id, text, original_text, added_at, updated_at, deleted_at, hash, kind, format, card_set,
    revision, limits, first_player, first_agent, first_deck_name, first_class, second_player,
    second_agent, second_deck_name, second_class, viewpoint, result, steps, turns, from_hash,
    from_step, first_player_id, second_player_id, first_deck_version_id,
    second_deck_version_id, match_kind, played_at, memo, name, trash_order
FROM records;
DROP TABLE records;
ALTER TABLE records_with_ids RENAME TO records;
";

/// 利用者のDB `user/cardsim.db` を開いたもの。
pub struct UserStore {
    pub(crate) path: PathBuf,
    pub(crate) connection: Connection,
}

impl UserStore {
    /// `path` のDBを開く。無ければディレクトリとファイルを作る。
    ///
    /// 古い版のファイルは、残りの段を同じトランザクションの中で順に当てて今の版にする。
    /// 知らない版はエラーにし、ファイルを変えない。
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
                    Step::UnknownPlayer => transaction
                        .execute_batch(UNKNOWN_PLAYER_SCHEMA)
                        .map_err(|error| database_error(path, &error))?,
                    Step::MoveCount => upgrade_move_counts(&transaction)
                        .map_err(|error| format!("{}: {error}", path.display()))?,
                    Step::TrashOrder => transaction
                        .execute_batch(TRASH_ORDER_SCHEMA)
                        .map_err(|error| database_error(path, &error))?,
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

    /// 読み取りのトランザクションを始める。最初に表を読んだ時点のDBの状態を参照する。
    /// 書き込みロックを取らず、読み取り中も別の接続から書き込める。
    ///
    /// `StoreRead` を保持している間は、同じ `UserStore` の読み取りメソッドを呼ぶとエラーになる。トランザクションは入れ子にできない。
    pub fn read(&self) -> Result<StoreRead<'_>, String> {
        let db = self.path.display().to_string();
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Deferred)
                .map_err(|error| format!("{db}: {error}"))?;
        Ok(StoreRead { transaction, db })
    }

    /// 書き込みのトランザクションを始める。`commit` するまで表は変わらない。
    /// 別のスレッドの接続が書いている間は、終わるのを待つ。
    ///
    /// 行を入れた後に呼んだ側が検査し、そこでエラーを返せばトランザクションは捨てられる。
    pub fn write(&mut self) -> Result<StoreWrite<'_>, String> {
        let db = self.path.display().to_string();
        let transaction = self
            .write_transaction()
            .map_err(|error| format!("{db}: {error}"))?;
        Ok(StoreWrite {
            transaction,
            db,
            broken: false,
        })
    }

    /// 書き込みのロックを取ってからトランザクションを始める。
    /// 読んでからロックを取る形では、間にほかの接続が書くと、待たずに失敗する。
    pub(crate) fn write_transaction(&mut self) -> rusqlite::Result<Transaction<'_>> {
        self.connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
    }
}

/// 最初に表を読んだ時点のDBの状態を参照するトランザクション。
/// 読み取り中も別の接続から書き込める。
pub struct StoreRead<'a> {
    pub(crate) transaction: Transaction<'a>,
    pub(crate) db: String,
}

/// 書き込みのトランザクション。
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

    /// 途中で失敗したトランザクションは確定させない。
    pub(crate) fn finish<T>(&mut self, result: Result<T, String>) -> Result<T, String> {
        if result.is_err() {
            self.broken = true;
        }
        result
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

/// WALにして、画面と開発の道具が同時に開けるようにする。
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

/// UNIXの秒。時刻は shell のものがここで入る。
pub(crate) fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}
