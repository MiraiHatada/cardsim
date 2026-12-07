//! 生成の注釈の照らしと作り直し。

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardId, EVOLVE_TURN, SUPER_EVOLVE_TURN, Seat};

use crate::deck::DeckSection;
use crate::record::{
    AttackTarget, BodyLine, ChoosePick, DealtCards, Record, Row, TurnRow, ValueRow,
};
use crate::syntax::{Annotations, CardValue, Generated};

/// 進化が解禁されるターンの語。
pub const EVOLVE_UNLOCK_LABEL: &str = "進化可能";

/// 超進化が解禁されるターンの語。
pub const SUPER_EVOLVE_UNLOCK_LABEL: &str = "超進化可能";

const NO_WORDS: &[usize] = &[];

/// 注釈の食い違いの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationPlace {
    /// `kamo` の行。
    File,
    Format,
    Seat(Seat),
    Viewpoint,
    Hand,
    /// デッキの区画の `deck` の行。
    Deck(Seat),
    DeckName(Seat),
    DeckCard(Seat, usize),
    /// デッキの区画の `end-deck` の行。
    DeckEnd(Seat),
    From,
    /// 本体の行（0から）。
    Row(usize),
    /// 本体の行の下に字下げした行。`row` は親の本体の行（0から）、`child` はその中の行（0から）。
    Child {
        row: usize,
        child: usize,
    },
    Result,
    /// `result` の下に字下げした行（観測の記録だけ）。
    ResultChild(usize),
}

/// 生成の注釈の食い違い。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnotationNotice {
    pub place: AnnotationPlace,
    /// 注釈が付く語の番号（0から）。
    pub word: usize,
    /// その語に付ける注釈。付けない語なら `None`。
    pub expected: Option<String>,
    /// 行にある注釈。無いなら `None`。
    pub actual: Option<String>,
}

/// 生成の注釈が目録と合うかを知らせる。読むのは止めない。
pub fn check_annotations<'a>(
    record: &Record,
    names: &dyn Fn(CardId) -> Option<&'a str>,
) -> Vec<AnnotationNotice> {
    let mut notices = Vec::new();
    compare(
        &record.header,
        &[],
        NO_WORDS,
        AnnotationPlace::File,
        &mut notices,
    );
    compare(
        &record.format.annotations,
        &[],
        NO_WORDS,
        AnnotationPlace::Format,
        &mut notices,
    );
    for (seat, entry) in record.seats.iter().enumerate() {
        let seat = if seat == 0 { Seat::First } else { Seat::Second };
        compare(
            &entry.annotations,
            &[],
            NO_WORDS,
            AnnotationPlace::Seat(seat),
            &mut notices,
        );
    }
    compare(
        &record.viewpoint.annotations,
        &[],
        NO_WORDS,
        AnnotationPlace::Viewpoint,
        &mut notices,
    );
    compare(
        &record.hand.annotations,
        &[],
        NO_WORDS,
        AnnotationPlace::Hand,
        &mut notices,
    );
    for (seat, section) in record.decks.iter().enumerate() {
        let seat = if seat == 0 { Seat::First } else { Seat::Second };
        check_section(section, seat, names, &mut notices);
    }
    if let Some(origin) = &record.from {
        compare(
            &origin.annotations,
            &[],
            NO_WORDS,
            AnnotationPlace::From,
            &mut notices,
        );
    }
    let mut players = [String::new(), String::new()];
    for (seat, entry) in record.seats.iter().enumerate() {
        players[seat] = entry.value.player.clone();
    }
    for (index, line) in record.body.iter().enumerate() {
        check_line(
            line,
            &players,
            names,
            AnnotationPlace::Row(index),
            &mut notices,
        );
        for (child, line) in line.children.iter().enumerate() {
            check_line(
                line,
                &players,
                names,
                AnnotationPlace::Child { row: index, child },
                &mut notices,
            );
        }
    }
    compare(
        &record.result.annotations,
        &[],
        NO_WORDS,
        AnnotationPlace::Result,
        &mut notices,
    );
    for (index, line) in record.result_events.iter().enumerate() {
        check_line(
            line,
            &players,
            names,
            AnnotationPlace::ResultChild(index),
            &mut notices,
        );
    }
    notices
}

fn check_line<'a>(
    line: &BodyLine,
    players: &[String; 2],
    names: &dyn Fn(CardId) -> Option<&'a str>,
    place: AnnotationPlace,
    notices: &mut Vec<AnnotationNotice>,
) {
    let (mut expected, ignored) = card_expectations(&card_slots(line), names);
    if let Row::Turn(turn) = &line.row {
        // 名前も節目の語も無いターンは注釈を付けないので、空の `[]` も食い違いにする。
        let text = turn_text(players, turn);
        if !text.is_empty() {
            expected.push((2, text));
        }
    }
    compare(&line.annotations, &expected, &ignored, place, notices);
}

/// 生成の注釈を作り直す。自由な注釈はそのまま残す。
pub fn refresh_annotations<'a>(record: &mut Record, names: &dyn Fn(CardId) -> Option<&'a str>) {
    clear(&mut record.header);
    clear(&mut record.format.annotations);
    for entry in &mut record.seats {
        clear(&mut entry.annotations);
    }
    clear(&mut record.viewpoint.annotations);
    clear(&mut record.hand.annotations);
    for section in &mut record.decks {
        refresh_section(section, names);
    }
    if let Some(origin) = &mut record.from {
        clear(&mut origin.annotations);
    }
    let mut players = [String::new(), String::new()];
    for (seat, entry) in record.seats.iter().enumerate() {
        players[seat] = entry.value.player.clone();
    }
    for line in &mut record.body {
        refresh_line(line, &players, names);
    }
    clear(&mut record.result.annotations);
    for line in &mut record.result_events {
        refresh_line(line, &players, names);
    }
}

fn refresh_line<'a>(
    line: &mut BodyLine,
    players: &[String; 2],
    names: &dyn Fn(CardId) -> Option<&'a str>,
) {
    clear(&mut line.annotations);
    for (word, value) in card_slots(line) {
        if let CardValue::Id(id) = value {
            if let Some(name) = names(id) {
                line.annotations.generated.push(Generated {
                    word,
                    text: name.to_string(),
                });
            }
        }
    }
    if let Row::Turn(turn) = &line.row {
        let text = turn_text(players, turn);
        if !text.is_empty() {
            line.annotations.generated.push(Generated { word: 2, text });
        }
    }
    for child in &mut line.children {
        refresh_line(child, players, names);
    }
}

fn refresh_section<'a>(section: &mut DeckSection, names: &dyn Fn(CardId) -> Option<&'a str>) {
    clear(&mut section.open);
    if let Some(name) = &mut section.deck.name {
        clear(&mut name.annotations);
    }
    for card in &mut section.deck.cards {
        clear(&mut card.annotations);
        if let Some(name) = names(card.value.id) {
            card.annotations.generated.push(Generated {
                word: 1,
                text: name.to_string(),
            });
        }
    }
    clear(&mut section.close);
}

fn check_section<'a>(
    section: &DeckSection,
    seat: Seat,
    names: &dyn Fn(CardId) -> Option<&'a str>,
    notices: &mut Vec<AnnotationNotice>,
) {
    compare(
        &section.open,
        &[],
        NO_WORDS,
        AnnotationPlace::Deck(seat),
        notices,
    );
    if let Some(name) = &section.deck.name {
        compare(
            &name.annotations,
            &[],
            NO_WORDS,
            AnnotationPlace::DeckName(seat),
            notices,
        );
    }
    for (index, card) in section.deck.cards.iter().enumerate() {
        let (expected, ignored) = card_expectations(&[(1, CardValue::Id(card.value.id))], names);
        compare(
            &card.annotations,
            &expected,
            &ignored,
            AnnotationPlace::DeckCard(seat, index),
            notices,
        );
    }
    compare(
        &section.close,
        &[],
        NO_WORDS,
        AnnotationPlace::DeckEnd(seat),
        notices,
    );
}

fn clear(annotations: &mut Annotations) {
    annotations.generated.clear();
}

/// カードの注釈の目録。目録が無いカードの語は、照らさない語として返す。
fn card_expectations<'a>(
    slots: &[(usize, CardValue)],
    names: &dyn Fn(CardId) -> Option<&'a str>,
) -> (Vec<(usize, String)>, Vec<usize>) {
    let mut expected = Vec::new();
    let mut ignored = Vec::new();
    for &(word, value) in slots {
        if let CardValue::Id(id) = value {
            match names(id) {
                Some(name) => expected.push((word, name.to_string())),
                None => ignored.push(word),
            }
        }
    }
    (expected, ignored)
}

/// 行にある注釈が目録と合うかを見る。無い注釈は食い違いにしない。
fn compare(
    annotations: &Annotations,
    expected: &[(usize, String)],
    ignored: &[usize],
    place: AnnotationPlace,
    notices: &mut Vec<AnnotationNotice>,
) {
    for generated in &annotations.generated {
        if ignored.contains(&generated.word) {
            continue;
        }
        match expected.iter().find(|(word, _)| *word == generated.word) {
            Some((word, text)) => {
                if generated.text != *text {
                    notices.push(AnnotationNotice {
                        place,
                        word: *word,
                        expected: Some(text.clone()),
                        actual: Some(generated.text.clone()),
                    });
                }
            }
            None => notices.push(AnnotationNotice {
                place,
                word: generated.word,
                expected: None,
                actual: Some(generated.text.clone()),
            }),
        }
    }
}

fn card_slots(line: &BodyLine) -> Vec<(usize, CardValue)> {
    let mark = usize::from(line.mark.is_some());
    match &line.row {
        Row::Play(play) => alloc::vec![(2 + mark, play.card)],
        Row::Attack(attack) => match attack.target {
            AttackTarget::Leader => alloc::vec![(2 + mark, attack.card)],
            AttackTarget::Follower { card, .. } => {
                alloc::vec![(2 + mark, attack.card), (4 + mark, card)]
            }
        },
        Row::Evolve(unit) | Row::SuperEvolve(unit) | Row::Engage(unit) => {
            alloc::vec![(2 + mark, unit.card)]
        }
        Row::Fuse(fuse) => alloc::vec![(2 + mark, fuse.card)],
        Row::Choose(choose) => match choose.pick {
            ChoosePick::Enemy { card, .. }
            | ChoosePick::Ally { card, .. }
            | ChoosePick::Hand { card, .. } => alloc::vec![(2 + mark, card)],
            ChoosePick::Mode(_) | ChoosePick::EnemyLeader | ChoosePick::Done => Vec::new(),
        },
        Row::Value(value) => value_slots(value),
        Row::Dealt(dealt) => match dealt.cards {
            DealtCards::Visible { card, .. } => alloc::vec![(3, card)],
            DealtCards::Hidden { .. } => Vec::new(),
        },
        Row::Returned(event) | Row::Drew(event) => alloc::vec![(2, event.card)],
        Row::Revealed(event)
        | Row::Entered(event)
        | Row::Destroyed(event)
        | Row::Banished(event)
        | Row::Transformed(event) => alloc::vec![(2, event.card)],
        Row::Opening(_)
        | Row::Mulligan(_)
        | Row::Turn(_)
        | Row::ArmExtraPp
        | Row::End(_)
        | Row::Gap => Vec::new(),
    }
}

/// 値の行の、カードの値を持つ語。
fn value_slots(value: &ValueRow) -> Vec<(usize, CardValue)> {
    match value {
        ValueRow::Drew { card, .. } => alloc::vec![(2, CardValue::Id(*card))],
        ValueRow::Dealt { card, .. } => alloc::vec![(3, CardValue::Id(*card))],
        ValueRow::Deck { card, .. } => alloc::vec![(3, CardValue::Id(*card))],
        ValueRow::Card(card) => alloc::vec![(2, CardValue::Id(*card))],
        ValueRow::Hand { card, .. } | ValueRow::Unit { card, .. } => {
            alloc::vec![(4, CardValue::Id(*card))]
        }
        ValueRow::DeckOut { .. }
        | ValueRow::Leader(_)
        | ValueRow::Choice(_)
        | ValueRow::Faith(_) => Vec::new(),
    }
}

fn turn_text(players: &[String; 2], turn: &TurnRow) -> String {
    let name = &players[turn.seat.index()];
    let label = match turn.number {
        own if own == SUPER_EVOLVE_TURN[turn.seat.index()] => Some(SUPER_EVOLVE_UNLOCK_LABEL),
        own if own == EVOLVE_TURN[turn.seat.index()] => Some(EVOLVE_UNLOCK_LABEL),
        _ => None,
    };
    match (name.is_empty(), label) {
        (false, Some(label)) => format!("{name} {label}"),
        (false, None) => name.clone(),
        (true, Some(label)) => label.to_string(),
        (true, None) => String::new(),
    }
}
