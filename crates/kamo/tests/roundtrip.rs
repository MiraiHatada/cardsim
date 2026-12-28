//! 型から書いて読むと同じ型になること。

use std::collections::BTreeSet;

use cardsim_core::state::{MAX_BOARD, MAX_HAND, OPENING_HAND};
use cardsim_core::{CardId, Class, DeckBottom, Held, Keywords, ReserveState, Seat, Timed};
use cardsim_kamo::{
    Annotated, Annotations, AttackRow, AttackTarget, BodyLine, CardEntry, CardEvent, CardValue,
    ChoosePick, ChooseRow, DealtCards, DealtRow, DeckBody, DeckFile, DeckSection, DeckSource,
    EndRow, EventKind, EventRow, FuseRow, Generated, Guess, GuessDeck, HandVisibility, Hash,
    MulliganCards, MulliganRow, OpeningRow, Origin, PlayRow, Position, Record, RecordKind,
    ResultRow, ResultValue, Row, SeatClass, SeatEntry, TurnRow, UnitRow, ValueRow, Via, Viewpoint,
    Visibility, parse_deck, parse_guess, parse_record, write_deck, write_guess, write_record,
};
use cardsim_loadout::{Environment, Format, FormatKind, LimitId};

const FICTIONAL_NAMES: [&str; 4] = ["星読みの見習い", "月影の番人", "ひなぎくの盾", "見本の灯"];

/// 固定の種の小さな擬似乱数。xorshift64*。
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn bool(&mut self) -> bool {
        self.next() & 1 == 1
    }

    fn card(&mut self) -> CardId {
        CardId::new(11111110 + (self.next() % 80) as u32)
    }

    fn hash(&mut self) -> Hash {
        Hash::new(self.next())
    }

    fn text(&mut self) -> String {
        let mut out = self.raw_text();
        // 自由な注釈と行の終わりの注釈は、行の終わりの空白を持たない。
        while out.ends_with(' ') {
            out.pop();
        }
        out
    }

    /// 生成の注釈の中身。末尾の空白も作る。
    fn generated_text(&mut self) -> String {
        self.raw_text()
    }

    fn raw_text(&mut self) -> String {
        let alphabet = [
            'あ', 'い', 'う', 'カ', 'キ', ']', '[', '\\', ';', '"', ':', ' ', '1', 'a',
        ];
        let length = 1 + self.below(6);
        let mut out = String::new();
        for _ in 0..length {
            out.push(alphabet[self.below(alphabet.len())]);
        }
        out
    }

    fn annotation(&mut self) -> Annotations {
        self.annotation_at(0)
    }

    fn annotation_at(&mut self, word: usize) -> Annotations {
        let mut annotations = Annotations::default();
        for _ in 0..self.below(3) {
            annotations.before.push(self.text());
        }
        if self.bool() {
            annotations.generated.push(Generated {
                word,
                text: self.generated_text(),
            });
        }
        if self.bool() {
            annotations.trailing = Some(self.text());
        }
        annotations
    }

    fn annotated<T>(&mut self, value: T) -> Annotated<T> {
        Annotated {
            value,
            annotations: self.annotation(),
        }
    }

    fn annotated_at<T>(&mut self, word: usize, value: T) -> Annotated<T> {
        Annotated {
            value,
            annotations: self.annotation_at(word),
        }
    }

    fn position(&mut self, max: usize, replay_only: bool) -> Position {
        match self.below(if replay_only { 4 } else { 1 }) {
            0 => Position::Index(self.below(max)),
            1 => Position::Unknown,
            2 => Position::Unreadable,
            _ => Position::Index(self.below(max)),
        }
    }

    fn card_value(&mut self, replay_only: bool) -> CardValue {
        match self.below(if replay_only { 4 } else { 1 }) {
            0 => CardValue::Id(self.card()),
            1 => CardValue::Unknown,
            2 => CardValue::Unreadable,
            _ => CardValue::Id(self.card()),
        }
    }

    fn seat(&mut self) -> Seat {
        if self.bool() {
            Seat::First
        } else {
            Seat::Second
        }
    }

    fn u8(&mut self) -> u8 {
        self.below(9) as u8
    }

    /// 0でない小さな数。符号は半分の確率で負。
    fn nonzero(&mut self) -> i32 {
        let value = 1 + self.below(4) as i32;
        if self.bool() { value } else { -value }
    }

    /// 山札のカードの状態。どの欄も、既定から変えるときだけ書く。
    fn state(&mut self) -> Box<ReserveState> {
        let mut state = ReserveState::default();
        if self.bool() {
            state.atk_mod = self.nonzero();
        }
        if self.bool() {
            state.life_mod = self.nonzero();
        }
        if self.bool() {
            state.deck_atk_mod = self.nonzero() as i16;
        }
        if self.bool() {
            state.deck_life_mod = self.nonzero() as i16;
        }
        {
            let mut cost = Timed::settled(if self.bool() { self.nonzero() } else { 0 });
            for seat in [Seat::First, Seat::Second] {
                if self.bool() {
                    cost.grant(seat, self.nonzero(), 0);
                }
            }
            state.cost = cost;
        }
        if self.bool() {
            state.deck_halvings = self.u8();
        }
        if self.bool() {
            state.deck_cost_add = self.nonzero() as i8;
        }
        if self.bool() {
            // 失った能力。何も失っていない状態から、ビットをいくつか落とす。
            let mut held = Held::ALL;
            for ability in 0..Held::WIDTH {
                if self.bool() {
                    held = held.without(Held::bit(ability));
                }
            }
            state.held = held;
        }
        if self.bool() {
            state.evolutions_seen = self.u8();
        }
        if self.bool() {
            state.spellboosts = self.u8();
        }
        if self.bool() {
            state.x_raised = self.u8();
        }
        if self.bool() {
            state.fused = (0..self.below(3)).map(|_| self.card()).collect();
        }
        // 融合したカードを持たずに、最後に融合したターンだけを持つこともある。
        if !state.fused.is_empty() || self.bool() {
            state.fused_turn = 1 + self.below(20) as u32;
        }
        if self.bool() {
            state.granted = Some(Box::new(vec![(self.card(), self.below(3) as u8)]));
        }
        if self.bool() {
            let words = [
                Keywords::WARD,
                Keywords::STORM,
                Keywords::DOUBLE_ATTACK,
                Keywords::CHOICE_LOCK,
            ];
            let mut keywords = Keywords::NONE;
            for word in words {
                if self.bool() {
                    keywords = keywords.union(word);
                }
            }
            state.keywords = keywords;
        }
        Box::new(state)
    }

    /// 山札のカードの値に書く状態。半分は書かない。
    fn value_state(&mut self) -> Option<Box<ReserveState>> {
        // 印刷されたままの状態は値に持たせない（書き手は書かず、読み直すと None になる）。
        self.bool()
            .then(|| self.state())
            .filter(|state| **state != ReserveState::default())
    }
}

/// `format` の行。3つの形式の語のどれか。
fn format(rng: &mut Rng) -> Format {
    let kind = match rng.below(3) {
        0 => FormatKind::Rotation,
        1 => FormatKind::Unlimited {
            limits: LimitId::new(rng.below(5) as u8),
        },
        _ => FormatKind::Infinity,
    };
    Format {
        kind,
        environment: Environment::new(10, rng.below(5) as u8),
    }
}

fn seat_entry(rng: &mut Rng, replay_only: bool) -> SeatEntry {
    const CLASSES: [Class; 7] = [
        Class::Forest,
        Class::Sword,
        Class::Rune,
        Class::Dragon,
        Class::Abyss,
        Class::Haven,
        Class::Portal,
    ];
    let class = match rng.below(3) {
        _ if !replay_only => SeatClass::Class(CLASSES[rng.below(CLASSES.len())]),
        0 => SeatClass::Class(CLASSES[rng.below(CLASSES.len())]),
        1 => SeatClass::Hidden,
        _ => SeatClass::Unread,
    };
    SeatEntry {
        player: FICTIONAL_NAMES[rng.below(FICTIONAL_NAMES.len())].to_string(),
        agent: ["human", "mcts", "unknown"][rng.below(3)].to_string(),
        class,
    }
}

fn hand(rng: &mut Rng) -> HandVisibility {
    let visibility = |rng: &mut Rng| {
        if rng.bool() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        }
    };
    HandVisibility {
        first: visibility(rng),
        second: visibility(rng),
    }
}

fn deck(rng: &mut Rng, source: DeckSource) -> DeckBody {
    let mut deck = DeckBody::default();
    if source != DeckSource::Unknown {
        if rng.bool() {
            let name = FICTIONAL_NAMES[rng.below(FICTIONAL_NAMES.len())].to_string();
            deck.name = Some(rng.annotated(name));
        }
        for _ in 0..rng.below(4) {
            let entry = CardEntry {
                id: rng.card(),
                count: rng.below(4) as u32,
            };
            // カードの値の語と、ほかの語（語0）の両方に注釈を置く。
            let word = usize::from(rng.bool());
            deck.cards.push(rng.annotated_at(word, entry));
        }
    }
    deck
}

fn section(rng: &mut Rng, source: DeckSource) -> DeckSection {
    DeckSection {
        source,
        open: rng.annotation(),
        deck: deck(rng, source),
        close: rng.annotation(),
    }
}

fn mulligan(rng: &mut Rng, replay_only: bool, hand: HandVisibility) -> MulliganRow {
    let seat = rng.seat();
    let hidden = replay_only && hand.get(seat) == Visibility::Hidden;
    let cards = if hidden {
        MulliganCards::Count(rng.below(5) as u32)
    } else {
        let mut returns = Vec::new();
        let mut next = 0;
        for _ in 0..rng.below(5) {
            next += 1 + rng.below(3);
            if next >= OPENING_HAND {
                break;
            }
            if replay_only && rng.below(4) == 0 {
                returns.push(if rng.bool() {
                    Position::Unknown
                } else {
                    Position::Unreadable
                });
            } else {
                returns.push(Position::Index(next));
            }
        }
        MulliganCards::Returned(returns)
    };
    MulliganRow { seat, cards }
}

fn choose(rng: &mut Rng, replay_only: bool) -> ChoosePick {
    match rng.below(6) {
        0 => ChoosePick::Enemy {
            position: rng.position(MAX_BOARD, replay_only),
            card: rng.card_value(replay_only),
        },
        1 => ChoosePick::Ally {
            position: rng.position(MAX_BOARD, replay_only),
            card: rng.card_value(replay_only),
        },
        2 => ChoosePick::Hand {
            position: rng.position(MAX_HAND, replay_only),
            card: rng.card_value(replay_only),
        },
        3 => ChoosePick::Mode(rng.below(4) as u32),
        4 => ChoosePick::EnemyLeader,
        _ => ChoosePick::Done,
    }
}

fn move_row(rng: &mut Rng, replay_only: bool, hand: HandVisibility) -> Row {
    match rng.below(10) {
        0 => Row::Mulligan(mulligan(rng, replay_only, hand)),
        1 => Row::Play(PlayRow {
            hand: rng.position(MAX_HAND, replay_only),
            card: rng.card_value(replay_only),
        }),
        2 => Row::Attack(AttackRow {
            unit: rng.position(MAX_BOARD, replay_only),
            card: rng.card_value(replay_only),
            target: if rng.bool() {
                AttackTarget::Leader
            } else {
                AttackTarget::Follower {
                    position: rng.position(MAX_BOARD, replay_only),
                    card: rng.card_value(replay_only),
                }
            },
        }),
        3 => Row::Evolve(UnitRow {
            unit: rng.position(MAX_BOARD, replay_only),
            card: rng.card_value(replay_only),
        }),
        4 => Row::SuperEvolve(UnitRow {
            unit: rng.position(MAX_BOARD, replay_only),
            card: rng.card_value(replay_only),
        }),
        5 => Row::Engage(UnitRow {
            unit: rng.position(MAX_BOARD, replay_only),
            card: rng.card_value(replay_only),
        }),
        6 => Row::Fuse(FuseRow {
            hand: rng.position(MAX_HAND, replay_only),
            card: rng.card_value(replay_only),
        }),
        7 => Row::Choose(ChooseRow {
            pick: choose(rng, replay_only),
        }),
        8 => Row::ArmExtraPp,
        _ => Row::End(EndRow {
            hash: if replay_only { None } else { Some(rng.hash()) },
        }),
    }
}

/// 値の行。再現できる記録の子だけが持つ。
fn value_row(rng: &mut Rng) -> ValueRow {
    match rng.below(8) {
        0 => ValueRow::Drew {
            seat: rng.seat(),
            card: rng.card(),
            state: rng.value_state(),
        },
        1 => ValueRow::Deck {
            seat: rng.seat(),
            card: rng.card(),
            state: rng.value_state(),
        },
        2 => ValueRow::DeckOut {
            seat: rng.seat(),
            bottom: if rng.bool() {
                DeckBottom::Victory
            } else {
                DeckBottom::Reaper
            },
        },
        3 => ValueRow::Card(rng.card()),
        4 => ValueRow::Hand {
            seat: rng.seat(),
            position: rng.below(MAX_HAND) as u8,
            card: rng.card(),
        },
        5 => ValueRow::Unit {
            seat: rng.seat(),
            position: rng.below(MAX_BOARD) as u8,
            card: rng.card(),
        },
        6 => ValueRow::Leader(rng.seat()),
        _ => {
            if rng.bool() {
                ValueRow::Choice(rng.u8())
            } else {
                ValueRow::Faith(rng.u8())
            }
        }
    }
}

/// 値の行の、カードIDの語。
fn value_card_word(value: &ValueRow) -> Option<usize> {
    match value {
        ValueRow::Drew { .. } | ValueRow::Card(_) => Some(2),
        ValueRow::Dealt { .. } | ValueRow::Deck { .. } => Some(3),
        ValueRow::Hand { .. } | ValueRow::Unit { .. } => Some(4),
        ValueRow::DeckOut { .. }
        | ValueRow::Leader(_)
        | ValueRow::Choice(_)
        | ValueRow::Faith(_) => None,
    }
}

/// 観測の記録の出来事の行。
fn event_row(rng: &mut Rng, hand: HandVisibility) -> Row {
    match rng.below(10) {
        0 => {
            let seat = rng.seat();
            let cards = if hand.get(seat) == Visibility::Visible {
                DealtCards::Visible {
                    position: rng.position(OPENING_HAND, true),
                    card: rng.card_value(true),
                }
            } else {
                DealtCards::Hidden {
                    count: rng.below(5) as u32,
                }
            };
            Row::Dealt(DealtRow { seat, cards })
        }
        1 => {
            let visible: Vec<Seat> = [Seat::First, Seat::Second]
                .into_iter()
                .filter(|seat| hand.get(*seat) == Visibility::Visible)
                .collect();
            if visible.is_empty() {
                return Row::Gap;
            }
            Row::Returned(CardEvent {
                seat: visible[rng.below(visible.len())],
                card: rng.card_value(true),
            })
        }
        2 => Row::Drew(CardEvent {
            seat: rng.seat(),
            card: rng.card_value(true),
        }),
        3..=7 => {
            let kind = [
                EventKind::Revealed,
                EventKind::Entered,
                EventKind::Destroyed,
                EventKind::Banished,
                EventKind::Transformed,
            ][rng.below(5)];
            let row = EventRow {
                kind,
                seat: rng.seat(),
                card: rng.card_value(true),
                via: if rng.bool() { Via::Screen } else { Via::Log },
            };
            match kind {
                EventKind::Revealed => Row::Revealed(row),
                EventKind::Entered => Row::Entered(row),
                EventKind::Destroyed => Row::Destroyed(row),
                EventKind::Banished => Row::Banished(row),
                EventKind::Transformed => Row::Transformed(row),
            }
        }
        _ => Row::Gap,
    }
}

/// カードの値の語（席の印を除く）。カードを持たない行は空。
fn card_words(row: &Row) -> Vec<usize> {
    match row {
        Row::Play(_) | Row::Evolve(_) | Row::SuperEvolve(_) | Row::Engage(_) | Row::Fuse(_) => {
            vec![2]
        }
        Row::Attack(attack) => match attack.target {
            AttackTarget::Leader => vec![2],
            AttackTarget::Follower { .. } => vec![2, 4],
        },
        Row::Choose(choose) => {
            if matches!(
                choose.pick,
                ChoosePick::Enemy { .. } | ChoosePick::Ally { .. } | ChoosePick::Hand { .. }
            ) {
                vec![2]
            } else {
                Vec::new()
            }
        }
        Row::Value(value) => value_card_word(value).into_iter().collect(),
        Row::Dealt(dealt) => {
            if matches!(dealt.cards, DealtCards::Visible { .. }) {
                vec![3]
            } else {
                Vec::new()
            }
        }
        Row::Returned(_) | Row::Drew(_) => vec![2],
        Row::Revealed(_)
        | Row::Entered(_)
        | Row::Destroyed(_)
        | Row::Banished(_)
        | Row::Transformed(_) => vec![2],
        Row::Opening(_)
        | Row::Mulligan(_)
        | Row::Turn(_)
        | Row::ArmExtraPp
        | Row::End(_)
        | Row::Gap => Vec::new(),
    }
}

/// 注釈を置く語。カードの値の語かほかの語（語0）。
fn annotation_word(rng: &mut Rng, row: &Row, marked: bool) -> usize {
    let mark = usize::from(marked);
    match card_words(row).first() {
        Some(&card) if rng.bool() => card + mark,
        Some(_) => 0,
        None if matches!(row, Row::Turn(_)) => 2,
        None => 0,
    }
}

/// 席の印を置ける行か。
fn markable(row: &Row) -> bool {
    matches!(
        row,
        Row::Play(_)
            | Row::Attack(_)
            | Row::Evolve(_)
            | Row::SuperEvolve(_)
            | Row::Engage(_)
            | Row::Fuse(_)
            | Row::Choose(_)
            | Row::ArmExtraPp
            | Row::End(_)
    )
}

/// 親の行の下に置ける出来事の行。
/// `dealt` は `opening` の下、`returned` は `mulligan` の下だけ。
/// `parent` が `None` のときは `result` の下で、どちらも置けない。
fn event_row_for(rng: &mut Rng, hand: HandVisibility, parent: Option<&Row>) -> Row {
    loop {
        let row = event_row(rng, hand);
        let allowed = match (&row, parent) {
            (Row::Dealt(_), Some(parent)) => matches!(parent, Row::Opening(_)),
            (Row::Returned(_), Some(parent)) => matches!(parent, Row::Mulligan(_)),
            (Row::Dealt(_) | Row::Returned(_), None) => false,
            _ => true,
        };
        if allowed {
            return row;
        }
    }
}

fn child_line(
    rng: &mut Rng,
    kind: RecordKind,
    hand: HandVisibility,
    parent: Option<&Row>,
) -> BodyLine {
    let mut line = BodyLine::new(match kind {
        RecordKind::Full => Row::Value(value_row(rng)),
        RecordKind::Observed => event_row_for(rng, hand, parent),
    });
    let word = annotation_word(rng, &line.row, false);
    line.annotations = rng.annotation_at(word);
    line
}

fn parent_line(
    rng: &mut Rng,
    kind: RecordKind,
    hand: HandVisibility,
    row: Row,
    mark: Option<Seat>,
) -> BodyLine {
    let mut line = BodyLine::new(row);
    line.mark = mark;
    for _ in 0..rng.below(4) {
        let child = child_line(rng, kind, hand, Some(&line.row));
        line.children.push(child);
    }
    let word = annotation_word(rng, &line.row, mark.is_some());
    line.annotations = rng.annotation_at(word);
    line
}

fn record(rng: &mut Rng, kind: RecordKind) -> Record {
    let replay_only = kind == RecordKind::Observed;
    let first_source = [
        DeckSource::Observed,
        DeckSource::Declared,
        DeckSource::Unknown,
    ][rng.below(3)];
    let second_source = [
        DeckSource::Observed,
        DeckSource::Declared,
        DeckSource::Unknown,
    ][rng.below(3)];
    let hand = hand(rng);
    // 初手の値は、その席で引いた順（型は0からで持ち、記録には1から書く）。
    let mut dealt = [0u8; 2];
    let mut opening = BodyLine::new(Row::Opening(OpeningRow {
        hash: if replay_only { None } else { Some(rng.hash()) },
    }));
    for _ in 0..rng.below(4) {
        if replay_only {
            let child = child_line(rng, kind, hand, Some(&opening.row));
            opening.children.push(child);
        }
    }
    if !replay_only {
        // `dealt` は先攻の席の値をすべて並べ、続けて後攻の席の値を並べる。
        for seat in [Seat::First, Seat::Second] {
            for _ in 0..rng.below(3) {
                let position = dealt[seat.index()];
                dealt[seat.index()] += 1;
                let value = ValueRow::Dealt {
                    seat,
                    position,
                    card: rng.card(),
                    state: rng.value_state(),
                };
                let mut line = BodyLine::new(Row::Value(value));
                let word = annotation_word(rng, &line.row, false);
                line.annotations = rng.annotation_at(word);
                opening.children.push(line);
            }
        }
    }
    let mut body = vec![opening];
    // 再現できる記録の `turn` は指し手の直後にだけ置けるので、マリガンを1つ以上置く。
    // 観測の記録は見逃した指し手を書かないので、0にもする。
    let at_least = usize::from(kind.is_full());
    for _ in 0..at_least + rng.below(2) {
        let row = Row::Mulligan(mulligan(rng, replay_only, hand));
        body.push(parent_line(rng, kind, hand, row, None));
    }
    for (index, _) in (0..1 + rng.below(3)).enumerate() {
        let number = index as u32 + 1;
        let seat = rng.seat();
        let row = Row::Turn(TurnRow { number, seat });
        body.push(parent_line(rng, kind, hand, row, None));
        // 再現できる記録では、次の `turn` の前に指し手を1つ以上置く。
        for _ in 0..at_least + rng.below(4) {
            let row = move_row(rng, replay_only, hand);
            let mark = if markable(&row) && rng.bool() {
                Some(seat.other())
            } else {
                None
            };
            body.push(parent_line(rng, kind, hand, row, mark));
        }
    }
    let from = if !replay_only && rng.bool() {
        let record = rng.hash();
        let step = rng.below(50) as u32;
        Some(rng.annotated(Origin { record, step }))
    } else {
        None
    };
    let result_value = [
        ResultValue::FirstWins,
        ResultValue::SecondWins,
        ResultValue::Draw,
        ResultValue::Unfinished,
        ResultValue::Unknown,
    ][rng.below(5)];
    let result = ResultRow {
        value: result_value,
        hash: if replay_only { None } else { Some(rng.hash()) },
    };
    let result_events = if replay_only {
        (0..rng.below(3))
            .map(|_| child_line(rng, kind, hand, None))
            .collect()
    } else {
        Vec::new()
    };
    let format = format(rng);
    let first_seat = seat_entry(rng, replay_only);
    let second_seat = seat_entry(rng, replay_only);
    let viewpoint = [Viewpoint::Nobody, Viewpoint::First, Viewpoint::Second][rng.below(3)];
    Record {
        header: rng.annotation(),
        kind,
        format: rng.annotated(format),
        seats: [rng.annotated(first_seat), rng.annotated(second_seat)],
        viewpoint: rng.annotated(viewpoint),
        hand: rng.annotated(hand),
        decks: [section(rng, first_source), section(rng, second_source)],
        from,
        body,
        result: rng.annotated(result),
        result_events,
    }
}

fn check(record: &Record, case: u64) {
    let text = write_record(record);
    let read = parse_record(&text).unwrap_or_else(|error| panic!("case {case}: {error}\n{text}"));
    assert_eq!(&read, record, "case {case}\n{text}");
}

/// 生成の注釈の位置（カードの値の語か、ほかの語か）を集合に足す。
fn collect_annotation_positions(record: &Record, positions: &mut BTreeSet<&'static str>) {
    let mut lines: Vec<&BodyLine> = record.body.iter().collect();
    lines.extend(record.result_events.iter());
    lines.extend(record.body.iter().flat_map(|line| line.children.iter()));
    for line in lines {
        let mut words = card_words(&line.row);
        if words.is_empty() {
            continue;
        }
        let mark = usize::from(line.mark.is_some());
        for word in &mut words {
            *word += mark;
        }
        for generated in &line.annotations.generated {
            positions.insert(if words.contains(&generated.word) {
                "body card word"
            } else {
                "body other word"
            });
        }
    }
    for section in &record.decks {
        for card in &section.deck.cards {
            for generated in &card.annotations.generated {
                positions.insert(if generated.word == 1 {
                    "deck card word"
                } else {
                    "deck other word"
                });
            }
        }
    }
}

#[test]
fn hundreds_of_records_survive_a_write_and_a_read() {
    let mut kinds = BTreeSet::new();
    let mut annotation_positions = BTreeSet::new();
    for case in 0..400u64 {
        let mut rng = Rng::new(0x9e37_79b9_7f4a_7c15 ^ case);
        let kind = if case % 2 == 0 {
            RecordKind::Observed
        } else {
            RecordKind::Full
        };
        let record = record(&mut rng, kind);
        collect_annotation_positions(&record, &mut annotation_positions);
        for line in &record.body {
            kinds.insert(row_kind(&line.row));
        }
        for line in &record.result_events {
            kinds.insert(row_kind(&line.row));
        }
        for line in record.body.iter().flat_map(|line| line.children.iter()) {
            kinds.insert(row_kind(&line.row));
        }
        check(&record, case);
    }
    for kind in [
        "opening",
        "mulligan",
        "turn",
        "play",
        "attack",
        "evolve",
        "super-evolve",
        "engage",
        "fuse",
        "choose",
        "arm-extra-pp",
        "end",
        "value",
        "dealt",
        "returned",
        "drew",
        "revealed",
        "entered",
        "destroyed",
        "banished",
        "transformed",
        "gap",
    ] {
        assert!(kinds.contains(kind), "{kind} is not generated");
    }
    for position in [
        "body card word",
        "body other word",
        "deck card word",
        "deck other word",
    ] {
        assert!(
            annotation_positions.contains(position),
            "{position} is not generated"
        );
    }
}

fn row_kind(row: &Row) -> &'static str {
    match row {
        Row::Opening(_) => "opening",
        Row::Mulligan(_) => "mulligan",
        Row::Turn(_) => "turn",
        Row::Play(_) => "play",
        Row::Attack(_) => "attack",
        Row::Evolve(_) => "evolve",
        Row::SuperEvolve(_) => "super-evolve",
        Row::Engage(_) => "engage",
        Row::Fuse(_) => "fuse",
        Row::Choose(_) => "choose",
        Row::ArmExtraPp => "arm-extra-pp",
        Row::End(_) => "end",
        Row::Value(_) => "value",
        Row::Dealt(_) => "dealt",
        Row::Returned(_) => "returned",
        Row::Drew(_) => "drew",
        Row::Revealed(_) => "revealed",
        Row::Entered(_) => "entered",
        Row::Destroyed(_) => "destroyed",
        Row::Banished(_) => "banished",
        Row::Transformed(_) => "transformed",
        Row::Gap => "gap",
    }
}

#[test]
fn decks_and_guesses_survive_a_write_and_a_read() {
    for case in 0..100u64 {
        let mut rng = Rng::new(0xd1b5_4a32_d192_ed03 ^ case);
        let class = [
            Class::Forest,
            Class::Sword,
            Class::Rune,
            Class::Dragon,
            Class::Abyss,
            Class::Haven,
            Class::Portal,
        ][rng.below(7)];
        let file = DeckFile {
            header: rng.annotation(),
            format: if rng.bool() {
                let word = rng.below(3);
                let value = format(&mut rng);
                Some(rng.annotated_at(word, value))
            } else {
                None
            },
            class: rng.annotated(class),
            deck: deck(
                &mut rng,
                if case % 4 == 0 {
                    DeckSource::Unknown
                } else {
                    DeckSource::Observed
                },
            ),
        };
        let text = write_deck(&file);
        let read = parse_deck(&text).unwrap_or_else(|error| panic!("deck {case}: {error}\n{text}"));
        assert_eq!(read, file, "deck {case}\n{text}");
    }
    for case in 0..100u64 {
        let mut rng = Rng::new(0xa076_1d64_78bd_642f ^ case);
        let decks = if case % 3 == 0 {
            vec![GuessDeck {
                seat: Seat::Second,
                section: section(&mut rng, DeckSource::Assumed),
            }]
        } else {
            vec![
                GuessDeck {
                    seat: Seat::First,
                    section: section(&mut rng, DeckSource::Assumed),
                },
                GuessDeck {
                    seat: Seat::Second,
                    section: section(&mut rng, DeckSource::Assumed),
                },
            ]
        };
        let format = format(&mut rng);
        let record_hash = rng.hash();
        let guess = Guess {
            header: rng.annotation(),
            format: rng.annotated(format),
            record: rng.annotated(record_hash),
            decks,
        };
        let text = write_guess(&guess);
        let read =
            parse_guess(&text).unwrap_or_else(|error| panic!("guess {case}: {error}\n{text}"));
        assert_eq!(read, guess, "guess {case}\n{text}");
    }
}
