//! 記録を渡されたカードデータで再生する。
//!
//! `opening` の下の値を [`Values`] にまとめ、`Game::new_with` に渡して対局を始める [kamo:values]。
//! 各手では、指し手の行とそれに続く `turn` の行の下にある値を [`Values`] にまとめ、`Game::step_with` に渡す [kamo:values]。
//! `opening`・`end`・`result` のハッシュを照らし、行の `id` と席の印がその時点の盤面と違えば最初の食い違いとして報告する。
//! `hash` の無い区切りは照らさない。
//! 値と合法手の食い違いでは、そこで止まる。

use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{
    CardDb, CardId, Event, Game, RandomValue, ReserveCard, Seat, StepError, Values,
};
use cardsim_kamo::{
    ActionCard, AttackTarget, BodyLine, CardValue, ChoosePick, Position, Record, Row, board_hash,
    row_to_action,
};

use crate::error::ReplayError;
use crate::recorder::result_value;

/// 再生が止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 値の行が合わない。記録の値が尽きた（足りない）、候補に無い・種類が違う・余る、または引いたかの語が合わない。
    Value,
    /// 指し手が合法でない。
    Illegal,
}

/// 対局記録の再生結果と照合結果。
pub struct Replay {
    /// `games[0]` は `Game::new_with` の直後の状態、`games[i + 1]` は指し手 `i` の後の状態。
    /// 再生が止まったときは、止まった手より前までの盤面。
    pub games: Vec<Game>,
    /// 記録の `opening` のハッシュが再生した盤面と一致するか。`hash` の無い `opening` は照らさないので真。
    pub initial_hash_matches: bool,
    /// 値の食い違いで止まった最初の指し手（0から）。
    pub first_value_mismatch: Option<usize>,
    /// 指し手が合法でなくなった最初の指し手（0から）。再生はその手の前で止まる。
    pub first_illegal: Option<usize>,
    /// 再生が止まった行（`record.body` の添字）。
    /// 指し手で止まればその指し手の行、どの指し手にも属さない値の行で止まればその行。
    /// 止まらなければ `None`。
    pub stop_line: Option<usize>,
    /// 記録の `id` が再生した盤面のカードと違う最初の指し手（0から）。
    pub first_card_mismatch: Option<usize>,
    /// 記録の席の印が、その指し手を判断した席と違う最初の指し手（0から）。
    pub first_mark_mismatch: Option<usize>,
    /// 記録の `end` のハッシュが再生した盤面と違う最初の指し手（0から）。`hash` の無い `end` は照らさない。
    pub first_hash_mismatch: Option<usize>,
    /// 再生した対局が `result` の行（結果と最後の盤面のハッシュ）と合うか。
    /// `hash` の無い `result` は結果だけを照らす。
    /// 再生が止まったときは `false`。
    pub result_matches: bool,
}

impl Replay {
    /// すべての指し手を適用できたか（まだずれていることがある）。
    pub fn is_complete(&self) -> bool {
        self.stop().is_none()
    }

    /// 再生が止まった手と理由。
    pub fn stop(&self) -> Option<(usize, Stop)> {
        match (self.first_value_mismatch, self.first_illegal) {
            (Some(value), Some(illegal)) if illegal < value => Some((illegal, Stop::Illegal)),
            (Some(value), _) => Some((value, Stop::Value)),
            (None, Some(illegal)) => Some((illegal, Stop::Illegal)),
            (None, None) => None,
        }
    }

    /// 再生が記録をそのまま再現したか。
    pub fn agrees(&self) -> bool {
        self.initial_hash_matches
            && self.first_value_mismatch.is_none()
            && self.first_illegal.is_none()
            && self.first_card_mismatch.is_none()
            && self.first_mark_mismatch.is_none()
            && self.first_hash_mismatch.is_none()
            && self.result_matches
    }

    /// 最初に盤面が記録と分かれた指し手（0から）。席の印の食い違いは含めない（盤面は変わらない）。
    pub fn first_mismatch(&self) -> Option<usize> {
        [
            self.first_card_mismatch,
            self.first_hash_mismatch,
            self.first_value_mismatch,
            self.first_illegal,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

/// `record` をカードデータ `db` で再生する。
pub fn replay(db: &CardDb, record: &Record) -> Result<Replay, ReplayError> {
    if !record.kind.is_full() {
        return Err(ReplayError::ObservedOnly);
    }
    // 読み手は再現できる記録の席に具体的なクラスを求めるが、欄を手で組んだ記録はそうとは限らない [kamo:kind]。
    let deck = |seat| {
        record
            .deck_list(seat)
            .map(|deck| deck.expand())
            .ok_or(ReplayError::SeatClass(seat))
    };
    let mut decks = [deck(Seat::First)?, deck(Seat::Second)?];
    for deck in &mut decks {
        deck.sort_unstable();
    }
    let opening_values = Values::new(opening_values(record));
    let (_, game) = Game::new_with(db, decks, opening_values);
    let mut game = game.map_err(ReplayError::Setup)?;

    // `hash` の無い区切りは照らさない（食い違いにも一致にも数えない）[kamo:hash]。
    let initial_hash_matches = record
        .body
        .iter()
        .find_map(|line| match &line.row {
            Row::Opening(opening) => opening.hash,
            _ => None,
        })
        .is_none_or(|hash| hash.value() == board_hash(&game).value());
    let mut first_value_mismatch = None;
    let mut first_illegal = None;
    let mut stop_line = None;
    let mut first_card_mismatch = None;
    let mut first_mark_mismatch = None;
    let mut first_hash_mismatch = None;
    let mut events = game.trace().map_or(0, cardsim_core::Trace::len);
    let mut games = Vec::new();
    games.push(game.clone());

    let mut index = 0;
    let mut opening_seen = false;
    while index < record.body.len() {
        let line = &record.body[index];
        let Some(action) = row_to_action(line) else {
            if matches!(line.row, Row::Opening(_)) && !opening_seen {
                // 初手の値は `new_with` が使う。
                opening_seen = true;
                index += 1;
                continue;
            }
            // 値の行はすべて、書いた順に再生が使い切る。
            // 指し手にも初手にも属さない値の行が残ったら、そこで値の食い違いにする。
            if !line_values(line).is_empty() {
                first_value_mismatch = Some(games.len() - 1);
                stop_line = Some(index);
                break;
            }
            index += 1;
            continue;
        };
        let step = games.len() - 1;
        let (values, next_index) = move_values(&record.body, index);
        if first_card_mismatch.is_none() && !cards_match(&game, line) {
            first_card_mismatch = Some(step);
        }
        // 席の印は、その指し手を判断した席と照らす。
        if first_mark_mismatch.is_none()
            && line
                .mark
                .is_some_and(|mark| game.deciding_seat() != Some(mark))
        {
            first_mark_mismatch = Some(step);
        }
        let given = Values::new(values.iter().map(|(value, _)| value.clone()).collect());
        let next = match game.clone().step_with(db, action, given).1 {
            Ok(next) => next,
            // 記録の値が足りない場合も、候補に無い場合も、余る場合も、値の食い違いとして再生を止める。
            Err(StepError::Stopped) => {
                first_value_mismatch = Some(step);
                stop_line = Some(index);
                break;
            }
            Err(StepError::Unseen { .. }) => unreachable!("a replayed game has no unseen card"),
            Err(StepError::OutOfRange) => unreachable!("values answer with a candidate"),
            Err(StepError::Illegal) => {
                first_illegal = Some(step);
                stop_line = Some(index);
                break;
            }
        };
        // 引いたかの語が core の印に適合するか。適合しなければ値の食い違いとして止める。
        let trace = next.trace().expect("a replayed game keeps the record");
        let random: Vec<&Event> = trace
            .events()
            .skip(events)
            .filter(|event| matches!(event, Event::Random { .. }))
            .collect();
        if !marks_match(&random, &values) {
            first_value_mismatch = Some(step);
            stop_line = Some(index);
            break;
        }
        events = trace.len();
        game = next;
        if let Row::End(end) = &line.row
            && first_hash_mismatch.is_none()
            && end
                .hash
                .is_some_and(|hash| hash.value() != board_hash(&game).value())
        {
            first_hash_mismatch = Some(step);
        }
        games.push(game.clone());
        index = next_index;
    }

    let hash_matches = record
        .result
        .value
        .hash
        .is_none_or(|hash| hash.value() == board_hash(&game).value());
    let result_matches = first_value_mismatch.is_none()
        && first_illegal.is_none()
        && hash_matches
        && result_value(game.phase) == record.result.value.value;
    Ok(Replay {
        games,
        initial_hash_matches,
        first_value_mismatch,
        first_illegal,
        stop_line,
        first_card_mismatch,
        first_mark_mismatch,
        first_hash_mismatch,
        result_matches,
    })
}

/// `opening` の下の値。初手を引いた値の列。
fn opening_values(record: &Record) -> Vec<RandomValue> {
    record
        .body
        .iter()
        .find(|line| matches!(line.row, Row::Opening(_)))
        .map(line_values)
        .unwrap_or_default()
        .into_iter()
        .map(|(value, _)| value)
        .collect()
}

/// `body[index]` の指し手の値の列：その行の下と、続く `turn` の行の下の値をつないだもの。
/// 次に読む行の添え字も返す。
/// 値の行の置き場所は [kamo:values]。
pub fn move_values(body: &[BodyLine], index: usize) -> (Vec<(RandomValue, bool)>, usize) {
    let line = &body[index];
    let mut values = line_values(line);
    let mut next = index + 1;
    if let Some(turn) = body.get(next)
        && matches!(turn.row, Row::Turn(_))
    {
        values.extend(line_values(turn));
        next += 1;
    }
    (values, next)
}

/// 行の下の値と、引いたかの印。
fn line_values(line: &BodyLine) -> Vec<(RandomValue, bool)> {
    line.children
        .iter()
        .filter_map(|child| match &child.row {
            Row::Value(value) => Some(value.random_value()),
            _ => None,
        })
        .collect()
}

/// 乱数の出来事が、値の行の引いたかの語に適合するか。`DeckCard` のときだけ印を参照する。
fn marks_match(events: &[&Event], values: &[(RandomValue, bool)]) -> bool {
    if events.len() != values.len() {
        return false;
    }
    events.iter().zip(values).all(|(event, (value, drew))| {
        let Event::Random {
            value: recorded,
            drew: event_drew,
            ..
        } = event
        else {
            return false;
        };
        if recorded.truth != *value {
            return false;
        }
        match value {
            RandomValue::DeckCard { .. } => *event_drew == *drew,
            _ => true,
        }
    })
}

/// 記録の行のカードの値が、その時点の盤面のカードと合うか。
fn cards_match(game: &Game, row: &BodyLine) -> bool {
    let Some(seat) = game.deciding_seat() else {
        return false;
    };
    card_slots(row)
        .into_iter()
        .all(|(which, value)| match value {
            CardValue::Id(id) => card_at(game, seat, which) == Some(id),
            CardValue::Unknown | CardValue::Unreadable => true,
        })
}

/// 行のカードの値と、盤面のどこを見るか。
fn card_slots(row: &BodyLine) -> Vec<(ActionCard, CardValue)> {
    match &row.row {
        Row::Play(play) => vec![(ActionCard::Hand(index(play.hand)), play.card)],
        Row::Attack(attack) => {
            let mut slots = vec![(ActionCard::Ally(index(attack.unit)), attack.card)];
            if let AttackTarget::Follower { position, card } = attack.target {
                slots.push((ActionCard::Enemy(index(position)), card));
            }
            slots
        }
        Row::Evolve(unit) | Row::SuperEvolve(unit) | Row::Engage(unit) => {
            vec![(ActionCard::Ally(index(unit.unit)), unit.card)]
        }
        Row::Fuse(fuse) => vec![(ActionCard::Hand(index(fuse.hand)), fuse.card)],
        Row::Choose(choose) => match choose.pick {
            ChoosePick::Enemy { position, card } => {
                vec![(ActionCard::Enemy(index(position)), card)]
            }
            ChoosePick::Ally { position, card } => {
                vec![(ActionCard::Ally(index(position)), card)]
            }
            ChoosePick::Hand { position, card } => {
                vec![(ActionCard::Hand(index(position)), card)]
            }
            ChoosePick::Mode(_) | ChoosePick::EnemyLeader | ChoosePick::Done => Vec::new(),
        },
        Row::Opening(_)
        | Row::Mulligan(_)
        | Row::Turn(_)
        | Row::ArmExtraPp
        | Row::End(_)
        | Row::Value(_)
        | Row::Dealt(_)
        | Row::Returned(_)
        | Row::Drew(_)
        | Row::Revealed(_)
        | Row::Entered(_)
        | Row::Destroyed(_)
        | Row::Banished(_)
        | Row::Transformed(_)
        | Row::Gap => Vec::new(),
    }
}

/// 位置の添え字。具体的でない位置は0にする（再生できる記録では具体的な値だけ）。
fn index(position: Position) -> usize {
    match position {
        Position::Index(index) => index,
        Position::Unknown | Position::Unreadable => 0,
    }
}

/// 盤面のカード。位置が範囲の外なら `None`。
fn card_at(game: &Game, seat: Seat, which: ActionCard) -> Option<CardId> {
    match which {
        ActionCard::Hand(index) => game.player(seat).hand.get(index).map(ReserveCard::card),
        ActionCard::Enemy(index) => game
            .player(seat.other())
            .board
            .get(index)
            .map(|unit| unit.card),
        ActionCard::Ally(index) => game.player(seat).board.get(index).map(|unit| unit.card),
    }
}
