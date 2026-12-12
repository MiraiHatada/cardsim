//! `.kamo` の対局記録と再生。
//!
//! 記録の型は [`cardsim_kamo::Record`]。
//! この crate は、対局を記録に書く [`Recorder`] と、`Record` を `CardDb` で再生する [`replay`] を持つ。
//! ファイルの読み書きと時刻は持たない。
//! 記録の文法は [kamo:lexical] [kamo:rows] が正。
//!
//! 記録はカードの文面・名前・画像を含まない。カードはIDで持ち、名前は目録から作る生成の注釈にだけ現れる。

#![no_std]

extern crate alloc;

mod error;
mod player;
mod recorder;
mod replay;

use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::Action;
use cardsim_kamo::{CardValue, Row, row_to_action};

pub use cardsim_kamo::{
    ActionCard, Annotated, Annotations, BodyLine, CardEntry, DeckBody, DeckSection, DeckSource,
    HandVisibility, Hash, Record, RecordKind, ResultRow, ResultValue, SeatClass, SeatEntry,
    ValueRow, Viewpoint, refresh_annotations,
};
pub use cardsim_loadout::Format;
pub use error::ReplayError;
pub use player::{AgentRecord, DeckRecord, PlayerRecord};
pub use recorder::{ActionNote, Recorder, RecorderError, SeatInput, note, result_value};
pub use replay::{Replay, Stop, move_values, replay};

/// `record` の指し手の並び。
pub fn actions(record: &Record) -> Vec<Action> {
    record.body.iter().filter_map(row_to_action).collect()
}

/// `record` の指し手の数（選択も数える）。最後まで再生できたときの盤面の数は、これに1を足したもの。
pub fn action_count(record: &Record) -> usize {
    record
        .body
        .iter()
        .filter(|line| row_to_action(line).is_some())
        .count()
}

/// その行動を手として数えるか。
///
/// 選択とエクストラPPの有効化は、手に付随する操作なので数えない。
/// 解除は `Action` ではないので、呼ぶ側は行動の無い盤面を数えない。
pub fn counts_as_move(action: Action) -> bool {
    !matches!(action, Action::Choose(_) | Action::ArmExtraPp)
}

/// `record` の手数。プレイとそれに続く選択を1手と数えるので、選択（[`Action::Choose`]）は数えない。
/// エクストラPPの有効化も数えない（[`counts_as_move`]）。
pub fn move_count(record: &Record) -> usize {
    record
        .body
        .iter()
        .filter_map(row_to_action)
        .filter(|action| counts_as_move(*action))
        .count()
}

/// `record` の `action_index` 番目の指し手（0から）を再生し終えた盤面の手数。
/// 選択と有効化は直前の手に含めるので、それらを再生した盤面の手数は直前の手の盤面と同じ。
/// `action_index` が末尾より後なら [`move_count`] と同じ。
pub fn move_number(record: &Record, action_index: usize) -> usize {
    record
        .body
        .iter()
        .filter_map(row_to_action)
        .take(action_index.saturating_add(1))
        .filter(|action| counts_as_move(*action))
        .count()
}

/// 記録のデッキと指し手に現れるカードID（重複を含む）。
/// カード定義のIDかどうかは呼ぶ側が確かめる。
pub fn card_ids(record: &Record) -> Vec<u32> {
    let mut ids = Vec::new();
    for section in &record.decks {
        for card in &section.deck.cards {
            ids.extend(core::iter::repeat_n(
                card.value.id.raw(),
                card.value.count as usize,
            ));
        }
    }
    for line in &record.body {
        card_ids_in_line(line, &mut ids);
    }
    for line in &record.result_events {
        card_ids_in_line(line, &mut ids);
    }
    ids
}

/// 行と、その下の行に現れるカードの値。
fn card_ids_in_line(line: &BodyLine, ids: &mut Vec<u32>) {
    for value in card_values(&line.row) {
        if let CardValue::Id(id) = value {
            ids.push(id.raw());
        }
    }
    for child in &line.children {
        card_ids_in_line(child, ids);
    }
}

/// 行に現れるカードの値。
fn card_values(row: &Row) -> Vec<CardValue> {
    use cardsim_kamo::{AttackTarget, ChoosePick, DealtCards, Row};
    match row {
        Row::Play(play) => vec![play.card],
        Row::Attack(attack) => match attack.target {
            AttackTarget::Leader => vec![attack.card],
            AttackTarget::Follower { card, .. } => vec![attack.card, card],
        },
        Row::Evolve(unit) | Row::SuperEvolve(unit) | Row::Engage(unit) => vec![unit.card],
        Row::Fuse(fuse) => vec![fuse.card],
        Row::Choose(choose) => match choose.pick {
            ChoosePick::Enemy { card, .. }
            | ChoosePick::Ally { card, .. }
            | ChoosePick::Hand { card, .. } => vec![card],
            ChoosePick::Mode(_) | ChoosePick::EnemyLeader | ChoosePick::Done => Vec::new(),
        },
        Row::Value(value) => match value {
            ValueRow::Drew { card, .. }
            | ValueRow::Dealt { card, .. }
            | ValueRow::Deck { card, .. }
            | ValueRow::Card(card)
            | ValueRow::Hand { card, .. }
            | ValueRow::Unit { card, .. } => vec![CardValue::Id(*card)],
            ValueRow::DeckOut { .. }
            | ValueRow::Leader(_)
            | ValueRow::Choice(_)
            | ValueRow::Faith(_) => Vec::new(),
        },
        Row::Dealt(dealt) => match dealt.cards {
            DealtCards::Visible { card, .. } => vec![card],
            DealtCards::Hidden { .. } => Vec::new(),
        },
        Row::Returned(event) | Row::Drew(event) => vec![event.card],
        Row::Revealed(event)
        | Row::Entered(event)
        | Row::Destroyed(event)
        | Row::Banished(event)
        | Row::Transformed(event) => vec![event.card],
        Row::Opening(_)
        | Row::Mulligan(_)
        | Row::Turn(_)
        | Row::ArmExtraPp
        | Row::End(_)
        | Row::Gap => Vec::new(),
    }
}
