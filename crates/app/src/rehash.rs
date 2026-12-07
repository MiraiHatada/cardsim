//! 手で直した記録の `hash` を、今のシムで流し直した盤面から書き直す。
//!
//! `opening`・`end`・`result` の `hash` だけを書き換え、指し手と値の行・注釈・ほかの行は変えない [kamo:hash]。
//! 流し直しが止まった記録と、観測の記録は書き直さない。

use std::collections::BTreeMap;
use std::path::Path;

use cardsim_core::state::OPENING_HAND;
use cardsim_core::{CardDb, CardId, RandomValue, Seat, SetupError};
use cardsim_kamo::{Hash, Record, Row, board_hash, row_text, row_to_action};
use cardsim_record::{ReplayError, Stop, move_count, replay, result_value};

use crate::cards::{Cards, RecordDataError};

/// `hash` を書き直した記録と、区切りごとの数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RehashedRecord {
    /// `hash` を書き直した記録。
    pub record: Record,
    /// `hash` の値が変わった区切りの数。
    pub changed: usize,
    /// `hash` を足した区切りの数。
    pub added: usize,
    /// `hash` が変わらなかった区切りの数。
    pub unchanged: usize,
}

/// 流し直しが止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RehashStop {
    /// 値の行が候補に無い・種類が違う・足りない・余る、引いたかの語が合わない [arch:random.value]。
    Value,
    /// 指し手が合法でない。
    Illegal,
    /// 行のカードの値が、その時点の盤面のカードと違う。
    Card,
    /// 席の印が、その指し手を判断した席と違う。
    Mark,
}

impl std::fmt::Display for RehashStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Value => write!(f, "a value row does not fit the replay"),
            Self::Illegal => write!(f, "the move is not legal there"),
            Self::Card => write!(f, "the row's card is not the card on the board"),
            Self::Mark => write!(f, "the seat mark is not the seat that decides the move"),
        }
    }
}

/// 記録の `hash` を書き直せない理由。
#[derive(Debug)]
pub enum RehashError {
    /// 観測の記録は `hash` を持てない [kamo:kind]。
    Observed,
    /// 記録の環境に合うカードデータを選べない [arch:record.environment]。
    Data(RecordDataError),
    /// 再生を始められない。
    Replay(ReplayError),
    /// 流し直しが止まったか、行のカードか席の印が盤面と合わない。
    /// `step` は止まった手（1から）、`opening` の下の値の行なら0。
    /// `line` はその行の語の並び。
    Stopped {
        step: usize,
        line: Option<String>,
        reason: RehashStop,
    },
    /// 流し直した結果が記録の結果と違う。
    ResultDiffers,
    /// 記録のファイルを読めない、または書き換えられない。
    RecordFile(cardsim_files::RecordFileError),
}

impl std::fmt::Display for RehashError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Observed => write!(
                f,
                "this record is observed only, so it has no hash to rewrite"
            ),
            Self::Data(error) => write!(f, "{error}"),
            Self::Replay(error) => write!(f, "{error}"),
            Self::Stopped {
                step: 0,
                line: Some(line),
                reason,
            } => write!(
                f,
                "the opening value row {line} does not fit the deck: {reason}"
            ),
            Self::Stopped {
                step: 0,
                line: None,
                reason,
            } => write!(f, "the opening values do not fit the deck: {reason}"),
            Self::Stopped {
                step,
                line: Some(line),
                reason,
            } => write!(f, "the replay stops at move {step} ({line}): {reason}"),
            Self::Stopped {
                step,
                line: None,
                reason,
            } => write!(f, "the replay stops at move {step}: {reason}"),
            Self::ResultDiffers => write!(f, "the replayed result is not the record's result"),
            Self::RecordFile(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RehashError {}

/// `record` を `cards` で流し直し、`opening`・`end`・`result` の `hash` を書き直した記録を返す。
///
/// カードデータは記録の環境に合わせて選ぶ [arch:record.environment]。
/// 指し手と値の行・注釈・ほかの行は変えず、`hash` の値と無かった `hash` のキーだけを変える。
/// 流し直しが止まったとき、カードか席の印が盤面と合わないとき、結果が合わないときは書き直さない。
pub fn rehash_record(cards: Cards, record: &Record) -> Result<RehashedRecord, RehashError> {
    if !record.kind.is_full() {
        return Err(RehashError::Observed);
    }
    let cards = cards.for_record(record).map_err(RehashError::Data)?;
    rehash(record, cards.db())
}

/// `path` の記録を流し直し、`hash` を書き直して同じファイルに書き戻す。
///
/// 書き換えは同じディレクトリの一時のファイルから置き換える。
/// 流し直しが止まったときや記録を読めないときは、`path` のファイルに触れない。
pub fn rehash_record_file(cards: Cards, path: &Path) -> Result<RehashedRecord, RehashError> {
    let record = cardsim_files::read_file(path).map_err(RehashError::RecordFile)?;
    let rehashed = rehash_record(cards, &record)?;
    cardsim_files::replace_file(path, &rehashed.record).map_err(RehashError::RecordFile)?;
    Ok(rehashed)
}

/// `record` を `db` で流し直し、`hash` を書き直す。
fn rehash(record: &Record, db: &CardDb) -> Result<RehashedRecord, RehashError> {
    let replayed =
        match replay(db, record) {
            Ok(replayed) => replayed,
            // `Game::new_with_values` は、どの初手の値で失敗したかを返さない。
            // 値の行を順に山札と照らして、最初に合わない行を指す [kamo:values]。
            Err(ReplayError::Setup(SetupError::RandomValue)) => {
                return Err(opening_error(record).unwrap_or(RehashError::Replay(
                    ReplayError::Setup(SetupError::RandomValue),
                )));
            }
            Err(error) => return Err(RehashError::Replay(error)),
        };
    if let Some((index, stop)) = replayed.stop() {
        let reason = match stop {
            Stop::Value => RehashStop::Value,
            Stop::Illegal => RehashStop::Illegal,
        };
        // 指し手に属さない値の行で止まることもあるので、行は再生が止まった行から引く。
        let line = replayed.stop_line.map(|line| row_text(&record.body[line]));
        return Err(RehashError::Stopped {
            step: index + 1,
            line,
            reason,
        });
    }
    if let Some(index) = replayed.first_card_mismatch {
        return Err(stopped(record, index, RehashStop::Card));
    }
    if let Some(index) = replayed.first_mark_mismatch {
        return Err(stopped(record, index, RehashStop::Mark));
    }
    let last = replayed
        .games
        .last()
        .expect("a replay has at least the opening board");
    if result_value(last.phase) != record.result.value.value {
        return Err(RehashError::ResultDiffers);
    }
    debug_assert_eq!(
        replayed.games.len(),
        move_count(record) + 1,
        "a complete replay has one board per move"
    );

    let mut rewritten = record.clone();
    let mut counts = Counts::default();
    let opening = board_hash(&replayed.games[0]);
    let mut action = 0;
    for line in &mut rewritten.body {
        if let Row::Opening(opening_row) = &mut line.row {
            set_hash(&mut opening_row.hash, opening, &mut counts);
            continue;
        }
        if let Row::End(end) = &mut line.row {
            let hash = board_hash(&replayed.games[action + 1]);
            action += 1;
            set_hash(&mut end.hash, hash, &mut counts);
            continue;
        }
        if row_to_action(line).is_some() {
            action += 1;
        }
    }
    set_hash(
        &mut rewritten.result.value.hash,
        board_hash(last),
        &mut counts,
    );
    Ok(RehashedRecord {
        record: rewritten,
        changed: counts.changed,
        added: counts.added,
        unchanged: counts.unchanged,
    })
}

/// 問題の手の行と理由。
fn stopped(record: &Record, index: usize, reason: RehashStop) -> RehashError {
    let line = record
        .body
        .iter()
        .filter(|line| row_to_action(line).is_some())
        .nth(index)
        .map(row_text);
    RehashError::Stopped {
        step: index + 1,
        line,
        reason,
    }
}

/// `opening` の値の行のうち、最初に山札と合わない行。値が余ればその行を、足りなければ `opening` の行を指す。
///
/// 初手は先攻の4枚、続いて後攻の4枚をそれぞれの山札から引く [kamo:values]。
/// 引いた値はその時点の山札に同じカードと状態があるかだけを見るので、行の順に山札の残りと照らせば、最初に合わない行が分かる。
fn opening_error(record: &Record) -> Option<RehashError> {
    let opening = record
        .body
        .iter()
        .find(|line| matches!(line.row, Row::Opening(_)))?;
    let mut remaining: [BTreeMap<CardId, usize>; 2] = [BTreeMap::new(), BTreeMap::new()];
    for seat in [Seat::First, Seat::Second] {
        // 再生が初手の値で止まった後に呼ぶので、席のクラスは再生が確かめている。
        let deck = record
            .deck_list(seat)
            .expect("a replayed record has a concrete seat class");
        for card in deck.expand() {
            *remaining[seat.index()].entry(card).or_default() += 1;
        }
    }
    let mut drawn = 0;
    for child in &opening.children {
        let Row::Value(value) = &child.row else {
            continue;
        };
        if drawn == 2 * OPENING_HAND {
            return Some(opening_stopped(Some(row_text(child))));
        }
        let expected = if drawn < OPENING_HAND {
            Seat::First
        } else {
            Seat::Second
        };
        let (source, drew) = value.random_value();
        let RandomValue::DeckCard { seat, card, state } = source else {
            return Some(opening_stopped(Some(row_text(child))));
        };
        if !drew || seat != expected || state.is_some() {
            return Some(opening_stopped(Some(row_text(child))));
        }
        let Some(count) = remaining[expected.index()].get_mut(&card) else {
            return Some(opening_stopped(Some(row_text(child))));
        };
        if *count == 0 {
            return Some(opening_stopped(Some(row_text(child))));
        }
        *count -= 1;
        drawn += 1;
    }
    if drawn < 2 * OPENING_HAND {
        return Some(opening_stopped(Some(row_text(opening))));
    }
    None
}

/// `opening` の値の行で止まったエラー。
fn opening_stopped(line: Option<String>) -> RehashError {
    RehashError::Stopped {
        step: 0,
        line,
        reason: RehashStop::Value,
    }
}

/// 書き換えた区切りの数。
#[derive(Default)]
struct Counts {
    changed: usize,
    added: usize,
    unchanged: usize,
}

/// 区切りの `hash` を `hash` にする。無ければ足し、値が変わったかで数える。
fn set_hash(slot: &mut Option<Hash>, hash: Hash, counts: &mut Counts) {
    match *slot {
        Some(old) if old == hash => counts.unchanged += 1,
        Some(_) => {
            *slot = Some(hash);
            counts.changed += 1;
        }
        None => {
            *slot = Some(hash);
            counts.added += 1;
        }
    }
}
