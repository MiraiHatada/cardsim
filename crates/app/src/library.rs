//! 利用者のDBにある記録の一覧と、`.kamo` の取り込み・書き出し。
//!
//! 一覧はDBの `records` の行から作り、原文は読まない。
//! 取り込みは `.kamo` の原文をDBに入れ、書き出しはDBの原文をそのまま書く。
//! 一覧は、対戦した時刻（無ければ入れた時刻）の新しい順に並べる。

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cardsim_kamo::{ResultValue, SeatClass, parse_guess, parse_record, record_hash};
use cardsim_store::{
    DeckVersionId, DeckVersionLink, GuessId, LocalTime, MatchKind, Player, PlayerId, RecordEntry,
    RecordId, StoreRead, UserStore,
};

use crate::archetype::{
    BuiltinArchetypes, infos_by_id, list_archetypes_read, resolve_seat_archetype,
};
use crate::{AgentKind, Cards, Class, Environment, Match, Seat, SeatArchetypeView};

/// 一覧に表示する対局記録の要約。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSummary {
    pub id: RecordId,
    /// 同じ対局を見分けるために使う記録のハッシュ [kamo:hash]。
    pub hash: cardsim_kamo::Hash,
    /// 対局の環境の弾。
    pub card_set: u32,
    /// 対局の環境のリビジョン。
    pub revision: u32,
    /// 対戦の種類。
    pub match_kind: MatchKind,
    /// 対戦した時刻。分からなければ `None`。
    pub played_at: Option<LocalTime>,
    /// 対戦した時刻（UNIXの秒）。分からなければ `None`。期間の絞り込みに使う。
    pub played_at_seconds: Option<i64>,
    /// DBに入れた時刻。
    pub added_at: LocalTime,
    /// DBに入れた時刻（UNIXの秒）。対戦した時刻の無い記録では、期間の絞り込みにこれを使う。
    pub added_at_seconds: i64,
    /// プレイヤーが「自分」の席がちょうど1つなら、その席。
    pub self_seat: Option<Seat>,
    /// 先攻・後攻の順に並べたプレイヤーの情報。
    pub players: [RecordPlayer; 2],
    /// 一覧と詳細に出す勝敗。
    pub outcome: RecordOutcome,
    /// 記録にある手数。選択とエクストラPPの有効化・解除は数えない（[`cardsim_record::counts_as_move`]）。
    pub steps: usize,
    /// 記録にある `turn` の行の数（両者の通算）。ターンが始まっていなければ0。
    pub turns: u32,
    /// 記録に付けた名前。付いていなければ `None`。
    pub name: Option<String>,
    /// タグ。文字列の昇順。
    pub tags: Vec<String>,
    /// メモ。改行を含んでよい。
    pub memo: String,
    /// 分岐した記録か。
    pub branch: bool,
}

impl RecordSummary {
    /// 自分が勝ったか。自分の席が決まらないか、勝敗が付いていなければ `None`。
    pub fn self_won(&self) -> Option<bool> {
        let winner = match self.outcome {
            RecordOutcome::FirstWins => Seat::First,
            RecordOutcome::SecondWins => Seat::Second,
            RecordOutcome::Draw | RecordOutcome::Unfinished | RecordOutcome::Unknown => {
                return None;
            }
        };
        self.self_seat.map(|seat| seat == winner)
    }

    /// 記録の環境。DBの値が環境の範囲の外なら `None`。
    pub fn environment(&self) -> Option<Environment> {
        Environment::try_new(
            u8::try_from(self.card_set).ok()?,
            u8::try_from(self.revision).ok()?,
        )
    }

    /// この記録の時刻（UNIXの秒）。対戦した時刻が無ければDBに入れた時刻。
    pub fn time_seconds(&self) -> i64 {
        self.played_at_seconds.unwrap_or(self.added_at_seconds)
    }

    /// 「自分が未設定」の記録か。
    ///
    /// どちらの席のプレイヤーも「自分」でなく、プレイヤーを当てていない人間の席（操作担当が `human` か `unknown`）があるときに当たる。
    /// コンピュータの席は、プレイヤーを当てていなくても数えない。
    pub fn self_unset(&self) -> bool {
        if self
            .players
            .iter()
            .any(|player| player.player_id == Some(PlayerId::SELF))
        {
            return false;
        }
        self.players.iter().any(|player| {
            player.player_id.is_none() && matches!(player.agent.as_str(), "human" | "unknown")
        })
    }
}

/// プレイヤーのデッキ情報・名前と操作担当の種別。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordPlayer {
    /// 利用者が付けたデッキ名（カード名ではない）。原文の名前で、版を結んでも変わらない。
    pub deck_name: Option<String>,
    /// 席のリーダーのクラス。`?`・`!` の席は `None`。
    pub deck_class: Option<Class>,
    /// 一覧に出す名前。
    pub name: PlayerName,
    /// 操作担当の種別。`human`・`random`・`mcts` など。
    pub agent: String,
    /// 席に当てたプレイヤー。当てていなければ `None`。
    pub player_id: Option<PlayerId>,
    /// 席に結んだデッキの版と、今のデッキ名・版の番号。結んでいなければ `None`。
    pub deck_version: Option<DeckVersionLink>,
    /// 席のアーキタイプ。人が選んだ状態、結んだ版のアーキタイプ、自動で付いたアーキタイプの順に優先する。どれも無ければ未確認。
    pub archetype: SeatArchetypeView,
}

impl RecordPlayer {
    /// 席のクラス。原文が `?`・`!` なら結んだデッキのクラスを使う。
    pub(crate) fn seat_class(&self) -> Option<Class> {
        self.deck_class
            .or_else(|| self.deck_version.as_ref().map(|link| link.deck_class))
    }
}

/// 席のプレイヤーの名前。上のものほど先に選ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerName {
    /// 「自分」を当てた席。付けた名前があっても、自分だと分かる方を出す。
    Own,
    /// 「不明」を当てた席。
    Unknown,
    /// 当てたプレイヤーの名前。当てていなければ、原文の `player`。
    Named(String),
    /// 名前の無い、コンピュータの席。
    Computer,
    /// 名前の無い、人間の席。横線だけを出す。
    Blank,
}
/// 一覧と詳細に出す勝敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordOutcome {
    FirstWins,
    SecondWins,
    Draw,
    Unfinished,
    Unknown,
}

/// DBから読んだ対局記録の要約と、読めなかった理由。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordLibrary {
    pub records: Vec<RecordSummary>,
    /// 一覧を読めなかった理由。読めれば `None`。
    pub error: Option<String>,
}

impl RecordLibrary {
    /// 利用者のDBのごみ箱に入っていない記録を、対戦した時刻の新しい順に読む。
    ///
    /// 対局の再生は行わない。
    pub fn open(store: &UserStore, builtins: &BuiltinArchetypes) -> Self {
        match entries(store, builtins) {
            Ok(records) => Self {
                records,
                error: None,
            },
            Err(error) => Self {
                records: Vec::new(),
                error: Some(error),
            },
        }
    }

    /// 利用者のDBのパスから一覧を読む。
    ///
    /// DBのファイルが無ければ、作らずに空の一覧を返す。
    pub fn read(db: &Path, builtins: &BuiltinArchetypes) -> Self {
        if !db.is_file() {
            return Self::default();
        }
        match UserStore::open(db) {
            Ok(store) => Self::open(&store, builtins),
            Err(error) => Self {
                records: Vec::new(),
                error: Some(error),
            },
        }
    }

    /// 利用者のDBのごみ箱の記録を、入れた新しい順に読む。
    ///
    /// DBのファイルが無ければ、作らずに空の一覧を返す。
    pub fn read_trash(db: &Path, builtins: &BuiltinArchetypes) -> Self {
        if !db.is_file() {
            return Self::default();
        }
        match UserStore::open(db) {
            Ok(store) => match trash_entries(&store, builtins) {
                Ok(records) => Self {
                    records,
                    error: None,
                },
                Err(error) => Self {
                    records: Vec::new(),
                    error: Some(error),
                },
            },
            Err(error) => Self {
                records: Vec::new(),
                error: Some(error),
            },
        }
    }
}

/// 表の行から一覧の要約を作る。
fn entries(store: &UserStore, builtins: &BuiltinArchetypes) -> Result<Vec<RecordSummary>, String> {
    let read = store.read()?;
    summaries(&read, builtins, read.list_records()?)
}

/// ごみ箱の記録の行から一覧の要約を作る。並びは表が返したとおり（入れた新しい順）。
fn trash_entries(
    store: &UserStore,
    builtins: &BuiltinArchetypes,
) -> Result<Vec<RecordSummary>, String> {
    let read = store.read()?;
    summaries(&read, builtins, read.trashed_records()?)
}

/// 表の行から、一覧に出す要約を順に作る。
fn summaries(
    read: &StoreRead<'_>,
    builtins: &BuiltinArchetypes,
    records: Vec<RecordEntry>,
) -> Result<Vec<RecordSummary>, String> {
    let players = read.players()?;
    let infos = infos_by_id(&list_archetypes_read(read, builtins)?);
    // 席に結んだデッキの版は、記録ごとに聞かずにまとめて1回で読む。
    let versions: Vec<DeckVersionId> = records
        .iter()
        .flat_map(|entry| entry.deck_version_ids.iter().flatten().copied())
        .collect();
    let links = read.deck_version_links(&versions)?;
    let links: BTreeMap<DeckVersionId, DeckVersionLink> = links
        .into_iter()
        .map(|link| (link.version_id, link))
        .collect();
    records
        .into_iter()
        .map(|entry| summary(read, entry, &players, &links, &infos))
        .collect()
}

fn summary(
    read: &StoreRead<'_>,
    entry: RecordEntry,
    players: &[Player],
    links: &BTreeMap<DeckVersionId, DeckVersionLink>,
    infos: &BTreeMap<cardsim_store::ArchetypeId, crate::ArchetypeInfo>,
) -> Result<RecordSummary, String> {
    let name = |index: usize| {
        let seat = &entry.seats[index];
        let id = entry.player_ids[index];
        if id == Some(PlayerId::SELF) {
            return PlayerName::Own;
        }
        if id == Some(PlayerId::UNKNOWN) {
            return PlayerName::Unknown;
        }
        let bound = players
            .iter()
            .find(|player| Some(player.id) == id)
            .and_then(|player| player.name.clone());
        match bound.unwrap_or_else(|| seat.player.clone()) {
            name if !name.trim().is_empty() => PlayerName::Named(name),
            _ if matches!(seat.agent.as_str(), "human" | "unknown") => PlayerName::Blank,
            _ => PlayerName::Computer,
        }
    };
    let deck_version = |index: usize| {
        entry.deck_version_ids[index].and_then(|version| links.get(&version).cloned())
    };
    let deck_versions = [deck_version(0), deck_version(1)];
    let seat_archetypes = [
        resolve_seat_archetype(entry.seat_archetypes[0], deck_versions[0].as_ref(), infos)?,
        resolve_seat_archetype(entry.seat_archetypes[1], deck_versions[1].as_ref(), infos)?,
    ];
    let self_seat = self_seat(entry.player_ids);
    let class = |index: usize| match entry.seats[index].class {
        SeatClass::Class(class) => Some(class),
        SeatClass::Hidden | SeatClass::Unread => None,
    };
    let players_out = [0usize, 1].map(|index| RecordPlayer {
        deck_name: entry.seats[index].deck_name.clone(),
        deck_class: class(index),
        name: name(index),
        agent: entry.seats[index].agent.clone(),
        player_id: entry.player_ids[index],
        deck_version: deck_versions[index].clone(),
        archetype: seat_archetypes[index].clone(),
    });
    Ok(RecordSummary {
        id: entry.id,
        hash: entry.hash,
        card_set: entry.card_set,
        revision: entry.revision,
        match_kind: entry.match_kind,
        played_at: entry
            .played_at
            .map(|seconds| read.local_time(seconds))
            .transpose()?,
        played_at_seconds: entry.played_at,
        added_at: read.local_time(entry.added_at)?,
        added_at_seconds: entry.added_at,
        self_seat,
        players: players_out,
        outcome: outcome(entry.result),
        steps: usize::try_from(entry.steps).unwrap_or(usize::MAX),
        turns: entry.turns,
        name: (!entry.name.is_empty()).then(|| entry.name.clone()),
        tags: entry.tags,
        memo: entry.memo,
        branch: entry.from.is_some(),
    })
}

/// 席に当てたプレイヤーから、「自分」の席を決める。
///
/// どちらの席も「自分」でないか、両方の席が「自分」なら `None`。
pub(crate) fn self_seat(players: [Option<PlayerId>; 2]) -> Option<Seat> {
    match players {
        [Some(first), Some(second)] if first == PlayerId::SELF && second == PlayerId::SELF => None,
        [Some(first), _] if first == PlayerId::SELF => Some(Seat::First),
        [_, Some(second)] if second == PlayerId::SELF => Some(Seat::Second),
        _ => None,
    }
}

/// 記録の結果を、表示する勝敗に写す。
fn outcome(result: ResultValue) -> RecordOutcome {
    match result {
        ResultValue::FirstWins => RecordOutcome::FirstWins,
        ResultValue::SecondWins => RecordOutcome::SecondWins,
        ResultValue::Draw => RecordOutcome::Draw,
        ResultValue::Unfinished => RecordOutcome::Unfinished,
        ResultValue::Unknown => RecordOutcome::Unknown,
    }
}
/// 利用者のDBの記録を、見るだけの対局として先頭の盤面から開く。
/// 返す名前は、このときDBにある記録の名前。空の名前は `None`。
///
/// カードデータを記録の環境に合わせて選び直してから `Match` を開く。
/// 見るだけの対局ではCPUが動かないので、CPUの種類と seed には固定の値を渡す。
pub fn open_record(
    cards: &Cards,
    db: &Path,
    id: RecordId,
) -> Result<(Match, Option<String>), String> {
    if !db.is_file() {
        return Err(format!("{}: no user store", db.display()));
    }
    let store = UserStore::open(db)?;
    let stored = store
        .record(id)?
        .ok_or_else(|| format!("{}: no record {id}", db.display()))?;
    let name = (!stored.entry.name.is_empty()).then(|| stored.entry.name.clone());
    let seconds = stored.entry.played_at.unwrap_or(stored.entry.added_at);
    let time = store.local_time(seconds).ok();
    let opened = cards.clone().for_record_text(&stored.text)?;
    let game = Match::open(
        Arc::new(opened.cards),
        &opened.record,
        &format!("record {id}"),
        0,
        AgentKind::Greedy,
        0,
    )?;
    Ok((game.with_record(id).with_record_time(time), name))
}

/// `.kamo` を取り込んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Imported {
    /// 記録を取り込んだ。
    Record(RecordId),
    /// 仮定のシートを取り込み、この記録に結んだ。
    Guess { guess: GuessId, record: RecordId },
    /// ごみ箱の外に同じハッシュの記録がもうあり、取り込まなかった。
    Existing(RecordId),
}

/// 取り込めなかった `.kamo` の理由。ファイルのパスは持たない。
///
/// `Display` は英語で、`--import-record` の出力になる。画面に出す文は `cardsim-locale` が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// ファイルが無い。パスがフォルダのときも。
    NotFound,
    /// 拡張子が `.kamo` でない。
    NotKamo,
    /// ファイルを読めない。中身は下の層の英語の文。
    Unreadable(String),
    /// 原文が `.kamo` として正しくない。中身は下の層の英語の文。
    Invalid(String),
    /// DBに入れられない。仮定のシートが結ぶ記録が無いときも。中身は下の層の英語の文。
    Save(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "not a file"),
            Self::NotKamo => write!(formatter, "not a .kamo file"),
            Self::Unreadable(detail) => write!(formatter, "cannot read the file: {detail}"),
            Self::Invalid(detail) => write!(formatter, "not a valid .kamo file: {detail}"),
            Self::Save(detail) => write!(formatter, "cannot save: {detail}"),
        }
    }
}

impl std::error::Error for ImportError {}

/// 取り込めなかった `.kamo` と、その理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportFailure {
    /// 取り込もうとしたファイル。
    pub path: PathBuf,
    /// 取り込めなかった理由。
    pub error: ImportError,
}

/// いくつもの `.kamo` を取り込んだ結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// 入れた記録の数。
    pub records: usize,
    /// 入れた仮定のシートの数。
    pub guesses: usize,
    /// もうあった記録の数。
    pub existing: usize,
    /// 取り込めなかったファイルと理由。
    pub failures: Vec<ImportFailure>,
}

/// `paths` の `.kamo` を順に取り込む。1つが失敗しても残りを続ける。
pub fn import_kamo_files(store: &mut UserStore, paths: &[PathBuf]) -> ImportReport {
    let mut report = ImportReport::default();
    for path in paths {
        match import_kamo(store, path) {
            Ok(Imported::Record(_)) => report.records += 1,
            Ok(Imported::Guess { .. }) => report.guesses += 1,
            Ok(Imported::Existing(_)) => report.existing += 1,
            Err(error) => report.failures.push(ImportFailure {
                path: path.clone(),
                error,
            }),
        }
    }
    report
}

/// `path` の `.kamo` をDBに入れる。
/// 見出しが `record` なら記録、`guess` なら仮定のシートとして取り込む [kamo:guess]。
/// 原文はDBが正規形に直して書く。
/// 仮定のシートは結ぶ記録が無ければ入らない。
/// ごみ箱の外に同じハッシュの記録があれば、入れずにその記録を返す [kamo:hash]。
pub fn import_kamo(store: &mut UserStore, source: &Path) -> Result<Imported, ImportError> {
    if !source.is_file() {
        return Err(ImportError::NotFound);
    }
    if !source
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("kamo"))
    {
        return Err(ImportError::NotKamo);
    }
    let text = std::fs::read_to_string(source)
        .map_err(|error| ImportError::Unreadable(error.to_string()))?;
    match kamo_kind(&text) {
        KamoKind::Record => {
            let record =
                parse_record(&text).map_err(|error| ImportError::Invalid(error.to_string()))?;
            let hash = record_hash(&record);
            match store.live_record_by_hash(hash).map_err(ImportError::Save)? {
                Some(id) => Ok(Imported::Existing(id)),
                None => {
                    let mut write = store.write().map_err(ImportError::Save)?;
                    let id = write.insert_record(&text).map_err(ImportError::Save)?;
                    write.commit().map_err(ImportError::Save)?;
                    Ok(Imported::Record(id))
                }
            }
        }
        KamoKind::Guess => {
            // 仮定のシートの原文の誤りは、DBの誤りと分けて返す。
            parse_guess(&text).map_err(|error| ImportError::Invalid(error.to_string()))?;
            store
                .insert_guess(&text)
                .map(|(guess, record)| Imported::Guess { guess, record })
                .map_err(ImportError::Save)
        }
    }
}

/// `.kamo` の1行目が記録か仮定のシートか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KamoKind {
    Record,
    Guess,
}

/// 1行目の3つ目の語で見出しを分ける。読めない1行目は記録として扱い、DBのエラーにする。
fn kamo_kind(text: &str) -> KamoKind {
    let third = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(2));
    if third == Some("guess") {
        KamoKind::Guess
    } else {
        KamoKind::Record
    }
}

/// 書き出せなかった記録と、その理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportFailure {
    /// 書き出そうとした記録。
    pub id: RecordId,
    /// 書こうとしたパス。
    pub path: PathBuf,
    /// 書けなかった理由。
    pub error: String,
}

/// いくつもの記録を書き出した結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
    /// 書けた記録の数。
    pub written: usize,
    /// 書けなかった記録と理由。
    pub failures: Vec<ExportFailure>,
}

/// `ids` の記録を `dir` に1件ずつ書き出す。
///
/// ファイル名は [`export_file_name`]。同じ名前のファイルがあれば、その記録は書かずに誤りにして残りを続ける。
pub fn export_records(store: &UserStore, ids: &[RecordId], dir: &Path) -> ExportReport {
    let mut report = ExportReport::default();
    let failed = |report: &mut ExportReport, id: RecordId, error: String| {
        report.failures.push(ExportFailure {
            id,
            path: dir.to_path_buf(),
            error,
        });
    };
    let read = match store.read() {
        Ok(read) => read,
        Err(error) => {
            for id in ids {
                failed(&mut report, *id, error.clone());
            }
            return report;
        }
    };
    for id in ids {
        let stored = match read.record(*id) {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                failed(
                    &mut report,
                    *id,
                    format!(
                        "{}: no record {id} in the user store",
                        store.path().display()
                    ),
                );
                continue;
            }
            Err(error) => {
                failed(&mut report, *id, error);
                continue;
            }
        };
        let name = match export_name(&read, *id, &stored.entry) {
            Ok(name) => name,
            Err(error) => {
                failed(&mut report, *id, error);
                continue;
            }
        };
        let path = dir.join(name);
        match write_new_file(&path, stored.text.as_bytes()) {
            Ok(()) => report.written += 1,
            Err(error) => report.failures.push(ExportFailure {
                id: *id,
                path,
                error,
            }),
        }
    }
    report
}

/// 記録を書き出すときのファイル名。`<対戦日時 YYYY-MM-DD_HHMM>_<記録のID>.kamo`。
///
/// 対戦日時が無ければ、取り込み日時を使う。
pub fn export_file_name(store: &UserStore, id: RecordId) -> Result<String, String> {
    let read = store.read()?;
    let stored = read.record(id)?.ok_or_else(|| {
        format!(
            "{}: no record {id} in the user store",
            store.path().display()
        )
    })?;
    export_name(&read, id, &stored.entry)
}

/// 記録の欄から、書き出すときのファイル名を作る。
fn export_name(read: &StoreRead<'_>, id: RecordId, entry: &RecordEntry) -> Result<String, String> {
    let time = read.local_time(entry.played_at.unwrap_or(entry.added_at))?;
    Ok(format!(
        "{:04}-{:02}-{:02}_{:02}{:02}_{id}.kamo",
        time.year, time.month, time.day, time.hour, time.minute
    ))
}

/// `id` の記録の原文を `path` に書く。既にあるファイルは上書きしない。
pub fn export_record(store: &UserStore, id: RecordId, path: &Path) -> Result<(), String> {
    write_record_file(store, id, path, false)
}

/// `id` の記録の原文を `path` に書く。既にあるファイルは置き換える。
///
/// OSの保存のダイアログは置き換えてよいかを利用者に確かめてから名前を返すので、1件の書き出しでその名前に書くときに使う。
pub fn export_record_replacing(store: &UserStore, id: RecordId, path: &Path) -> Result<(), String> {
    write_record_file(store, id, path, true)
}

/// 記録の原文を `path` に書く。`replace` が真なら既にあるファイルを置き換え、偽なら断る。
fn write_record_file(
    store: &UserStore,
    id: RecordId,
    path: &Path,
    replace: bool,
) -> Result<(), String> {
    let stored = store.record(id)?.ok_or_else(|| {
        format!(
            "{}: no record {id} in the user store",
            store.path().display()
        )
    })?;
    if !replace {
        return write_new_file(path, stored.text.as_bytes());
    }
    // 隣に書いてから名前を替える。書けなかったときに、利用者の元のファイルを残すため。
    // 前に落ちたときの残りや、関係の無いファイルが隣にあっても書けるよう、空いている名前を探す。
    let part = (0..PART_TRIES)
        .map(|n| {
            let mut name = path.file_name().unwrap_or_default().to_os_string();
            if n > 0 {
                name.push(format!(".{n}"));
            }
            name.push(".part");
            path.with_file_name(name)
        })
        .find(|part| !part.exists())
        .ok_or_else(|| format!("{}: no free name for the temporary file", path.display()))?;
    write_new_file(&part, stored.text.as_bytes())?;
    if let Err(error) = std::fs::rename(&part, path) {
        let _ = std::fs::remove_file(&part);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}

/// 上書きの書き出しで、隣の一時ファイルの名前を探す回数。
const PART_TRIES: usize = 100;

/// 新しいファイルを作って書く。既にあれば断り、書けなければ作ったファイルを消す。
fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut out = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(out) => out,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(format!(
                "{}: already exists; refusing to overwrite",
                path.display()
            ));
        }
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    if let Err(error) = out.write_all(bytes) {
        drop(out);
        let _ = std::fs::remove_file(path);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}
