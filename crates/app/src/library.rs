//! 利用者のDBにある記録の一覧と、`.kamo` の取り込み・書き出し。
//!
//! 一覧はDBの `records` の行から作り、原文は読まない [arch:user-store.record]。
//! 取り込みは `.kamo` の原文をDBに入れ、書き出しはDBの原文をそのまま書く。
//! 並びは `id` の昇順（記録は書いた時刻を原文に持たない）。

use std::io::Write as _;
use std::path::Path;

use cardsim_kamo::{ResultValue, SeatClass, class_name};
use cardsim_store::{GuessId, RecordEntry, RecordId, UserStore};

/// 一覧に表示する対局記録の要約。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordSummary {
    pub id: RecordId,
    /// 先攻・後攻の順に並べたプレイヤーの情報。
    pub players: [RecordPlayer; 2],
    /// 対局の終わり方（`unfinished` を含む）。
    pub result: ResultValue,
    /// 記録にある指し手の数。
    pub steps: usize,
    /// 記録にある `turn` の行の数（両者の通算）。ターンが始まっていなければ0。
    pub turns: u32,
}

/// プレイヤーのデッキ情報と操作担当の種別。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordPlayer {
    /// 利用者が付けたデッキ名（カード名ではない）。
    pub deck_name: Option<String>,
    /// 席のリーダーのクラスの語（`sword` など）。`?`・`!` の席は `None`。
    pub deck_class: Option<String>,
    /// 操作担当の種別。`human`・`random`・`mcts` など。
    pub agent: String,
}

/// DBから読んだ対局記録の要約と、読めなかった理由。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordLibrary {
    pub records: Vec<RecordSummary>,
    /// 一覧を読めなかった理由。読めれば `None`。
    pub error: Option<String>,
}

impl RecordLibrary {
    /// DBのごみ箱に入っていない記録を `id` の昇順に読む。
    ///
    /// 対局の再生は行わない。
    pub fn open(store: &UserStore) -> Self {
        match store.list_records() {
            Ok(entries) => Self {
                records: entries.into_iter().map(summary).collect(),
                error: None,
            },
            Err(error) => Self {
                records: Vec::new(),
                error: Some(error),
            },
        }
    }
}

/// 表の1行から一覧の要約を作る。
fn summary(entry: RecordEntry) -> RecordSummary {
    RecordSummary {
        id: entry.id,
        players: entry.seats.map(|seat| RecordPlayer {
            deck_name: seat.deck_name,
            deck_class: match seat.class {
                SeatClass::Class(class) => Some(class_name(class).to_string()),
                SeatClass::Hidden | SeatClass::Unread => None,
            },
            agent: seat.agent,
        }),
        result: entry.result,
        steps: usize::try_from(entry.steps).unwrap_or(usize::MAX),
        turns: entry.turns,
    }
}

/// `.kamo` を取り込んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Imported {
    /// 記録を取り込んだ。
    Record(RecordId),
    /// 仮定のシートを取り込み、この記録に結んだ。
    Guess { guess: GuessId, record: RecordId },
}

/// `path` の `.kamo` をDBに入れる。
/// 見出しが `record` なら記録、`guess` なら仮定のシートとして取り込む [kamo:guess]。
/// 原文はDBが正規形に直して書く [arch:user-store.record]。
/// 仮定のシートは結ぶ記録が無ければ入らない。
pub fn import_kamo(store: &mut UserStore, source: &Path) -> Result<Imported, String> {
    if !source.is_file() {
        return Err(format!("{}: not a file", source.display()));
    }
    if !source
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("kamo"))
    {
        return Err(format!("{}: not a .kamo file", source.display()));
    }
    let text = std::fs::read_to_string(source)
        .map_err(|error| format!("{}: {error}", source.display()))?;
    let imported = match kamo_kind(&text) {
        KamoKind::Record => store.insert_record(&text).map(Imported::Record),
        KamoKind::Guess => store
            .insert_guess(&text)
            .map(|(guess, record)| Imported::Guess { guess, record }),
    };
    imported.map_err(|error| format!("{}: {error}", source.display()))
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

/// `id` の記録の原文を `path` に書く。既にあるファイルは上書きしない。
pub fn export_record(store: &UserStore, id: RecordId, path: &Path) -> Result<(), String> {
    let stored = store.record(id)?.ok_or_else(|| {
        format!(
            "{}: no record {id} in the user store",
            store.path().display()
        )
    })?;
    if path.exists() {
        return Err(format!(
            "{}: already exists; refusing to overwrite",
            path.display()
        ));
    }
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
    if let Err(error) = out.write_all(stored.text.as_bytes()) {
        drop(out);
        let _ = std::fs::remove_file(path);
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}
