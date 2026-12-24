//! `.kamo` の記録。

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use cardsim_core::{CardId, Class, DeckBottom, RandomValue, ReserveState, Seat};
use cardsim_loadout::{DeckList, Format};

use crate::deck::{self, DeckSection, SectionRule};
use crate::error::{ErrorKind, ReadError};
use crate::hash::{self, Hash};
use crate::lex::{
    self, Args, Cursor, RawLine, write_canonical_line, write_indented_line, write_line,
};
use crate::reserve;
use crate::syntax::{
    Annotated, Annotations, CardValue, Limit, Position, Token, card_value, name, ordinal_u8,
    ordinal_u32, position_upto, positions, require, seat, seat_name, string, u32_number,
    write_string,
};

/// 席のリーダーのクラス。ニュートラルは無い。
///
/// 値の意味はカードの値と同じで、`Hidden` は見えない、`Unread` は見えたはずだが読めなかった。
/// `?`・`!` は観測の記録の席だけが使える [kamo:kind]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatClass {
    Class(Class),
    Hidden,
    Unread,
}

impl SeatClass {
    /// 記録に書く語。
    pub fn word(self) -> &'static str {
        match self {
            Self::Class(class) => deck::class_name(class),
            Self::Hidden => "?",
            Self::Unread => "!",
        }
    }
}

/// 席の見出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatEntry {
    pub player: String,
    pub agent: String,
    pub class: SeatClass,
}

/// 手札の見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Visible,
    Hidden,
}

/// 始めから見える手札。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandVisibility {
    pub first: Visibility,
    pub second: Visibility,
}

impl HandVisibility {
    /// 席の手札の見え方。
    pub const fn get(self, seat: Seat) -> Visibility {
        match seat {
            Seat::First => self.first,
            Seat::Second => self.second,
        }
    }
}

/// 記録を書いた視点の席。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewpoint {
    Nobody,
    First,
    Second,
}

impl Viewpoint {
    /// 視点の席。観戦なら `None`。
    pub const fn seat(self) -> Option<Seat> {
        match self {
            Self::Nobody => None,
            Self::First => Some(Seat::First),
            Self::Second => Some(Seat::Second),
        }
    }
}

/// 記録の種類 [kamo:kind]。1行目の `record` の後の語で書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    /// 再現できる記録。値の行を持ち、指し手を値で流して作り直せる。
    Full,
    /// 観測の記録。再生のみで、値の行を持たない。
    Observed,
}

impl RecordKind {
    /// 見出しに書く語。
    pub const fn word(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Observed => "observed",
        }
    }

    /// 再現できる記録か。
    pub const fn is_full(self) -> bool {
        matches!(self, Self::Full)
    }
}

/// 分岐した記録の由来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub record: Hash,
    pub step: u32,
}

/// 対戦の終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultValue {
    FirstWins,
    SecondWins,
    Draw,
    Unfinished,
    Unknown,
}

/// 結果の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultRow {
    pub value: ResultValue,
    /// 記録の最後の盤面のハッシュ。再現できる記録だけが持つ。
    pub hash: Option<Hash>,
}

/// 初手を引いた後の盤面の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningRow {
    /// 初手を引いた盤面のハッシュ。再現できる記録だけが持つ。
    pub hash: Option<Hash>,
}

/// 出来事を見た所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Screen,
    Log,
}

/// 再生のみの記録の出来事の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Revealed,
    Entered,
    Destroyed,
    Banished,
    Transformed,
}

/// マリガンで戻したカードか、見えない席の枚数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MulliganCards {
    Returned(Vec<Position>),
    Count(u32),
}

/// マリガンの行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganRow {
    pub seat: Seat,
    pub cards: MulliganCards,
}

/// ターンの始まりの行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnRow {
    /// 席のプレイヤーの、自分の何ターン目か（1から）。
    pub number: u32,
    pub seat: Seat,
}

/// 手札からプレイする行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayRow {
    pub hand: Position,
    pub card: CardValue,
}

/// 場のユニットを使う行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitRow {
    pub unit: Position,
    pub card: CardValue,
}

/// 手札への【融合】の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FuseRow {
    pub hand: Position,
    pub card: CardValue,
}

/// 攻撃の対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackTarget {
    Leader,
    Follower { position: Position, card: CardValue },
}

/// 攻撃の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackRow {
    pub unit: Position,
    pub card: CardValue,
    pub target: AttackTarget,
}

/// 選ぶ段階で選んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoosePick {
    Enemy {
        position: Position,
        card: CardValue,
    },
    Ally {
        position: Position,
        card: CardValue,
    },
    Hand {
        position: Position,
        card: CardValue,
    },
    /// 選んだ選択肢の番号（0からの添え字。記録には1から書く）。
    Mode(u32),
    EnemyLeader,
    Done,
}

/// 選ぶ行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChooseRow {
    pub pick: ChoosePick,
}

/// 初手の見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DealtCards {
    Visible { position: Position, card: CardValue },
    Hidden { count: u32 },
}

/// 初手の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DealtRow {
    pub seat: Seat,
    pub cards: DealtCards,
}

/// カード1枚の出来事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardEvent {
    pub seat: Seat,
    pub card: CardValue,
}

/// `via` を持つ出来事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventRow {
    pub kind: EventKind,
    pub seat: Seat,
    pub card: CardValue,
    pub via: Via,
}

/// ターンを終える指し手の行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndRow {
    /// ターンを終えた後の盤面のハッシュ。再現できる記録だけが持つ。
    pub hash: Option<Hash>,
}

/// ランダムに決まった値の行（字下げする）[kamo:values]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueRow {
    /// 山札から引いたカード。
    Drew {
        seat: Seat,
        card: CardId,
        /// 選んだカードの状態。印刷されたままなら `None` [kamo:values]。
        state: Option<Box<ReserveState>>,
    },
    /// 初手で引いたカード。`position` はその席で引いた順（0からの添え字。記録には1から書く）。
    Dealt {
        seat: Seat,
        position: u8,
        card: CardId,
        state: Option<Box<ReserveState>>,
    },
    /// 山札から引く以外で選んだカード。
    Deck {
        seat: Seat,
        card: CardId,
        state: Option<Box<ReserveState>>,
    },
    /// 山札が0枚のときに引いたデッキの下のカード [rule:zones.deck-out]。
    DeckOut { seat: Seat, bottom: DeckBottom },
    /// カードの種類の一覧から選んだカード。
    Card(CardId),
    /// 手札から選んだカード。`position` は手札の位置（0からの添え字。記録には1から書く）。
    Hand {
        seat: Seat,
        position: u8,
        card: CardId,
    },
    /// 場から選んだユニット。`position` は場の位置（0からの添え字。記録には1から書く）。
    Unit {
        seat: Seat,
        position: u8,
        card: CardId,
    },
    /// リーダー。
    Leader(Seat),
    /// 選んだ選択肢の番号（0からの添え字。記録には1から書く）。
    Choice(u8),
    /// 【信仰】の分配先（0からの添え字。記録には1から書く）。
    Faith(u8),
}

impl ValueRow {
    /// `RandomValue` と、山札から引いたカードとして選んだか。
    pub fn random_value(&self) -> (RandomValue, bool) {
        match self {
            Self::Drew { seat, card, state } => (
                RandomValue::DeckCard {
                    seat: *seat,
                    card: *card,
                    state: state.clone(),
                },
                true,
            ),
            Self::Dealt {
                seat, card, state, ..
            } => (
                RandomValue::DeckCard {
                    seat: *seat,
                    card: *card,
                    state: state.clone(),
                },
                true,
            ),
            Self::Deck { seat, card, state } => (
                RandomValue::DeckCard {
                    seat: *seat,
                    card: *card,
                    state: state.clone(),
                },
                false,
            ),
            Self::DeckOut { seat, bottom } => (
                RandomValue::DeckOut {
                    seat: *seat,
                    bottom: *bottom,
                },
                true,
            ),
            Self::Card(card) => (RandomValue::Card(*card), false),
            Self::Hand {
                seat,
                position,
                card,
            } => (
                RandomValue::HandCard {
                    seat: *seat,
                    position: *position,
                    card: *card,
                },
                false,
            ),
            Self::Unit {
                seat,
                position,
                card,
            } => (
                RandomValue::Unit {
                    seat: *seat,
                    position: *position,
                    card: *card,
                },
                false,
            ),
            Self::Leader(seat) => (RandomValue::Leader(*seat), false),
            Self::Choice(number) => (RandomValue::Choice(*number), false),
            Self::Faith(part) => (RandomValue::Faith(*part), false),
        }
    }

    /// `value` を値の行にする。`drew` は山札から引いたカードとして選んだか（`DeckCard` のときだけ使う）。
    ///
    /// # Errors
    ///
    /// `value` が中身の無い札の値（記録に書けない）。
    pub fn from_random(value: RandomValue, drew: bool) -> Result<Self, UnseenValue> {
        Ok(match value {
            RandomValue::DeckCard { seat, card, state } if drew => Self::Drew { seat, card, state },
            RandomValue::DeckCard { seat, card, state } => Self::Deck { seat, card, state },
            RandomValue::DeckOut { seat, bottom } => Self::DeckOut { seat, bottom },
            RandomValue::Card(card) => Self::Card(card),
            RandomValue::HandCard {
                seat,
                position,
                card,
            } => Self::Hand {
                seat,
                position,
                card,
            },
            RandomValue::Unit {
                seat,
                position,
                card,
            } => Self::Unit {
                seat,
                position,
                card,
            },
            RandomValue::Leader(seat) => Self::Leader(seat),
            RandomValue::Choice(number) => Self::Choice(number),
            RandomValue::Faith(part) => Self::Faith(part),
            RandomValue::UnseenDeckCard { .. } | RandomValue::UnseenHandCard { .. } => {
                return Err(UnseenValue);
            }
        })
    }
}

/// 中身の無い札の値は、記録に書けない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnseenValue;

impl core::fmt::Display for UnseenValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "a value of an unseen card cannot be written to a record")
    }
}

impl core::error::Error for UnseenValue {}

/// 本体の行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Opening(OpeningRow),
    Mulligan(MulliganRow),
    Turn(TurnRow),
    Play(PlayRow),
    Attack(AttackRow),
    Evolve(UnitRow),
    SuperEvolve(UnitRow),
    Engage(UnitRow),
    Fuse(FuseRow),
    Choose(ChooseRow),
    ArmExtraPp,
    End(EndRow),
    /// 字下げする値の行。本体の行としては置かない。
    Value(ValueRow),
    Dealt(DealtRow),
    Returned(CardEvent),
    Drew(CardEvent),
    Revealed(EventRow),
    Entered(EventRow),
    Destroyed(EventRow),
    Banished(EventRow),
    Transformed(EventRow),
    Gap,
}

impl Row {
    /// 指し手の行か。
    pub const fn is_move(&self) -> bool {
        matches!(
            self,
            Self::Mulligan(_)
                | Self::Play(_)
                | Self::Attack(_)
                | Self::Evolve(_)
                | Self::SuperEvolve(_)
                | Self::Engage(_)
                | Self::Fuse(_)
                | Self::Choose(_)
                | Self::ArmExtraPp
                | Self::End(_)
        )
    }

    /// 出来事の行か。
    pub const fn is_event(&self) -> bool {
        matches!(
            self,
            Self::Dealt(_)
                | Self::Returned(_)
                | Self::Drew(_)
                | Self::Revealed(_)
                | Self::Entered(_)
                | Self::Destroyed(_)
                | Self::Banished(_)
                | Self::Transformed(_)
                | Self::Gap
        )
    }

    /// 値の行か。
    pub const fn is_value(&self) -> bool {
        matches!(self, Self::Value(_))
    }

    /// 字下げした行を持てる、字下げの無い行か。
    pub const fn can_hold_children(&self) -> bool {
        matches!(
            self,
            Self::Opening(_)
                | Self::Mulligan(_)
                | Self::Turn(_)
                | Self::Play(_)
                | Self::Attack(_)
                | Self::Evolve(_)
                | Self::SuperEvolve(_)
                | Self::Engage(_)
                | Self::Fuse(_)
                | Self::Choose(_)
                | Self::ArmExtraPp
                | Self::End(_)
        )
    }
}

/// 本体の1行。値の行と出来事の行は、起こした行の下に字下げして置く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyLine {
    pub row: Row,
    /// 行の頭の席の印。ターンの持ち主と違う席が判断する行だけ。
    pub mark: Option<Seat>,
    pub annotations: Annotations,
    /// 字下げした行。再現できる記録では値の行、観測の記録では出来事の行。
    pub children: Vec<BodyLine>,
}

impl BodyLine {
    /// 子の無い行。
    pub fn new(row: Row) -> Self {
        Self {
            row,
            mark: None,
            annotations: Annotations::empty(),
            children: Vec::new(),
        }
    }
}

/// `.kamo` の記録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// `kamo` の行の注釈。
    pub header: Annotations,
    /// 記録の種類。
    pub kind: RecordKind,
    pub format: Annotated<Format>,
    pub seats: [Annotated<SeatEntry>; 2],
    pub viewpoint: Annotated<Viewpoint>,
    pub hand: Annotated<HandVisibility>,
    pub decks: [DeckSection; 2],
    pub from: Option<Annotated<Origin>>,
    pub body: Vec<BodyLine>,
    pub result: Annotated<ResultRow>,
    /// `result` の下に字下げした出来事の行（観測の記録だけ）。
    pub result_events: Vec<BodyLine>,
}

impl Record {
    /// 席 `seat` の組んだデッキの値。デッキの区画と、席の見出しのクラスから作る。
    /// 席のクラスが具体的でなければ（観測の記録の `?`・`!`）`None`。
    pub fn deck_list(&self, seat: Seat) -> Option<DeckList> {
        let SeatClass::Class(class) = self.seats[seat.index()].value.class else {
            return None;
        };
        Some(self.decks[seat.index()].deck.to_deck_list(class))
    }
}

/// ファイルの種類。1行目の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileKind {
    Full,
    Observed,
    Guess,
}

const SEAT_KEYS: &[&str] = &["player", "agent", "class"];
const HAND_KEYS: &[&str] = &["first", "second"];
const OPENING_KEYS: &[&str] = &["hash"];
const ORIGIN_KEYS: &[&str] = &["record", "step"];
const MULLIGAN_KEYS: &[&str] = &["return", "count"];
const PLAY_KEYS: &[&str] = &["hand", "id"];
const UNIT_KEYS: &[&str] = &["unit", "id"];
const FUSE_KEYS: &[&str] = &["hand", "id"];
const ATTACK_LEADER_KEYS: &[&str] = &["unit", "id", "target"];
const ATTACK_FOLLOWER_KEYS: &[&str] = &["unit", "id", "target", "target-id"];
const CHOOSE_ENEMY_KEYS: &[&str] = &["enemy", "id"];
const CHOOSE_ALLY_KEYS: &[&str] = &["ally", "id"];
const CHOOSE_HAND_KEYS: &[&str] = &["hand", "id"];
const CHOOSE_MODE_KEYS: &[&str] = &["mode"];
const CHOOSE_KEYS: &[&str] = &[
    "enemy",
    "ally",
    "hand",
    "mode",
    "id",
    "enemy-leader",
    "done",
];
const END_KEYS: &[&str] = &["hash"];
const RESULT_KEYS: &[&str] = &["hash"];
const DEALT_KEYS: &[&str] = &["pos", "id", "count"];
const CARD_EVENT_KEYS: &[&str] = &["id"];
const EVENT_KEYS: &[&str] = &["id", "via"];
const DREW_VALUE_KEYS: &[&str] = &["id", "state", "deck-out"];
const DEALT_VALUE_KEYS: &[&str] = &["pos", "id", "state"];
const DECK_VALUE_KEYS: &[&str] = &["id", "state"];
const CARD_VALUE_KEYS: &[&str] = &["id"];
const HAND_VALUE_KEYS: &[&str] = &["pos", "id"];

/// `.kamo` の記録を読む。
pub fn parse_record(input: &str) -> Result<Record, ReadError> {
    let lines = lex::bind(lex::lines(input)?)?;
    let mut cursor = Cursor::new(&lines);
    let first = cursor.next_required()?;
    let (header, file_kind) = first_line(first)?;
    let kind = match file_kind {
        FileKind::Full => RecordKind::Full,
        FileKind::Observed => RecordKind::Observed,
        FileKind::Guess => {
            return Err(ReadError::new(
                first.number,
                first.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
    };
    let format = crate::format::parse_line(cursor.next_required()?)?;
    let first_seat = seat_line(cursor.next_required()?, Seat::First, kind)?;
    let second_seat = seat_line(cursor.next_required()?, Seat::Second, kind)?;
    let viewpoint = viewpoint_line(cursor.next_required()?)?;
    let hand = hand_line(cursor.next_required()?)?;
    let first_deck = deck::section(&mut cursor, Some(Seat::First), SectionRule::Record)?.1;
    let second_deck = deck::section(&mut cursor, Some(Seat::Second), SectionRule::Record)?.1;
    if cursor.peek().is_some_and(|line| line.first() == "seed") {
        return Err(ReadError::old(
            cursor.peek().expect("the seed line").number,
            cursor.peek().expect("the seed line").first_column(),
            ErrorKind::UnknownRow,
        ));
    }
    let from = if cursor.peek().is_some_and(|line| line.first() == "from") {
        let line = cursor.next_required()?;
        if kind == RecordKind::Observed {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::KindMismatch,
            ));
        }
        Some(origin_line(line)?)
    } else {
        None
    };
    let mut body = Vec::new();
    let mut turn = None;
    let mut previous_is_move = false;
    let (result, result_events) = loop {
        let line = cursor.next_required()?;
        reject_indent(line)?;
        // 本体の最初の行は `opening` だけ [kamo:rows]。
        if body.is_empty() && line.first() != "opening" {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        if line.first() == "result" {
            let result = result_line(line, kind)?;
            // `result` の下の出来事の行 [kamo:events]。
            let mut events = Vec::new();
            if cursor.peek().is_some_and(|line| line.indent) {
                if kind == RecordKind::Full {
                    let line = cursor.next_required()?;
                    return Err(ReadError::new(
                        line.number,
                        line.first_column(),
                        ErrorKind::KindMismatch,
                    ));
                }
                while cursor.peek().is_some_and(|line| line.indent) {
                    let line = cursor.next().expect("the indented line");
                    let mut child = event_line(line, hand.value)?;
                    // 初手とマリガンの出来事は、それぞれ `opening` と `mulligan` の下にだけ置ける。
                    if matches!(child.row, Row::Dealt(_) | Row::Returned(_)) {
                        return Err(ReadError::new(
                            line.number,
                            line.first_column(),
                            ErrorKind::NotCanonical,
                        ));
                    }
                    child.annotations = line.annotations();
                    events.push(child);
                }
            }
            break (result, events);
        }
        let mut body_line = body_line(line, kind, hand.value, turn)?;
        // `opening` は本体の先頭の1つだけ。
        // 再現できる記録の `turn` は指し手の直後だけに置け、値の行はすべて `opening`・指し手・その直後の `turn` のどれかの下になる。
        // 観測の記録は見逃した指し手を書かないので、続く `turn` を許す。
        if matches!(body_line.row, Row::Opening(_)) && !body.is_empty() {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        if kind.is_full() && matches!(body_line.row, Row::Turn(_)) && !previous_is_move {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
        if let Row::Turn(turn_row) = &body_line.row {
            turn = Some(turn_row.seat);
        }
        previous_is_move = body_line.row.is_move();
        body_line.children = children(&mut cursor, kind, &body_line.row, hand.value)?;
        body.push(body_line);
    };
    if !cursor.eof() {
        let line = cursor.next().expect("a line remains");
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::NotCanonical,
        ));
    }
    Ok(Record {
        header,
        kind,
        format,
        seats: [first_seat, second_seat],
        viewpoint,
        hand,
        decks: [first_deck, second_deck],
        from,
        body,
        result,
        result_events,
    })
}

/// `.kamo` の記録を書く。
pub fn write_record(record: &Record) -> String {
    write_record_impl(record, true, true)
}

/// 注釈と空白だけの行を除いた正規形のハッシュ。
pub fn record_hash(record: &Record) -> Hash {
    Hash::of(write_record_impl(record, false, false).as_bytes())
}

fn write_record_impl(record: &Record, with_annotations: bool, blank_lines: bool) -> String {
    let mut out = String::new();
    write_words(
        &mut out,
        &[
            "kamo".to_string(),
            crate::GRAMMAR_VERSION.to_string(),
            "record".to_string(),
            record.kind.word().to_string(),
        ],
        &record.header,
        with_annotations,
    );
    write_words(
        &mut out,
        &crate::format::words(record.format.value),
        &record.format.annotations,
        with_annotations,
    );
    for (seat, entry) in record.seats.iter().enumerate() {
        write_words(
            &mut out,
            &seat_words(
                if seat == 0 { Seat::First } else { Seat::Second },
                &entry.value,
            ),
            &entry.annotations,
            with_annotations,
        );
    }
    write_words(
        &mut out,
        &[
            "viewpoint".to_string(),
            viewpoint_word(record.viewpoint.value).to_string(),
        ],
        &record.viewpoint.annotations,
        with_annotations,
    );
    write_words(
        &mut out,
        &[
            "hand".to_string(),
            format!("first:{}", visibility_word(record.hand.value.first)),
            format!("second:{}", visibility_word(record.hand.value.second)),
        ],
        &record.hand.annotations,
        with_annotations,
    );
    for (seat, section) in record.decks.iter().enumerate() {
        if blank_lines {
            out.push('\n');
        }
        write_section(
            &mut out,
            if seat == 0 { Seat::First } else { Seat::Second },
            section,
            with_annotations,
        );
    }
    if let Some(origin) = &record.from {
        write_words(
            &mut out,
            &[
                "from".to_string(),
                format!("record:{}", origin.value.record),
                format!("step:{}", origin.value.step),
            ],
            &origin.annotations,
            with_annotations,
        );
    }
    for line in &record.body {
        if blank_lines && matches!(line.row, Row::Opening(_) | Row::Turn(_)) {
            out.push('\n');
        }
        write_body_line(&mut out, line, with_annotations, false);
    }
    let mut result = alloc::vec![
        "result".to_string(),
        result_word(record.result.value.value).to_string(),
    ];
    if let Some(hash) = record.result.value.hash {
        result.push(format!("hash:{hash}"));
    }
    write_words(
        &mut out,
        &result,
        &record.result.annotations,
        with_annotations,
    );
    for line in &record.result_events {
        assert!(line.row.is_event(), "a result's child is an event row");
        assert!(
            line.children.is_empty(),
            "an event row has no children of its own"
        );
        write_body_line(&mut out, line, with_annotations, true);
    }
    // 書き手の出力は、読み手が必ず受け付ける。
    // 読み手が拒むものを書き手に書き写すと写し漏れるので、書いた文字列をそのまま読み直して確かめる。
    let read = parse_record(&out).unwrap_or_else(|error| {
        panic!("the writer's output is not readable: {error}\n{out}");
    });
    if with_annotations {
        // 注釈と空白だけの行を除いた正規形（`record_hash`）は、そのままでは元の記録に戻らない。
        assert_eq!(
            read, *record,
            "the writer's output does not read back to the record"
        );
    }
    out
}

/// 行の語の並び（席の印を含み、注釈と子の行を含まない）。誤りの文で行を指すのに使う。
pub fn row_text(line: &BodyLine) -> String {
    let mut words = row_words(&line.row);
    if let Some(mark) = line.mark {
        words.insert(0, mark_word(mark).to_string());
    }
    words.join(" ")
}

fn write_body_line(out: &mut String, line: &BodyLine, with_annotations: bool, indent: bool) {
    let mut words = row_words(&line.row);
    if let Some(mark) = line.mark {
        words.insert(0, mark_word(mark).to_string());
    }
    if with_annotations {
        if indent {
            write_indented_line(out, &words, &line.annotations);
        } else {
            write_line(out, &words, &line.annotations);
        }
    } else {
        write_canonical_indented_line(out, &words, indent);
    }
    for child in &line.children {
        write_body_line(out, child, with_annotations, true);
    }
}

fn write_words(
    out: &mut String,
    words: &[String],
    annotations: &Annotations,
    with_annotations: bool,
) {
    if with_annotations {
        write_line(out, words, annotations);
    } else {
        write_canonical_line(out, words);
    }
}

fn write_canonical_indented_line(out: &mut String, words: &[String], indent: bool) {
    if indent {
        out.push_str("  ");
    }
    write_canonical_line(out, words);
}

fn write_section(out: &mut String, seat: Seat, section: &DeckSection, with_annotations: bool) {
    write_words(
        out,
        &[
            "deck".to_string(),
            seat_name(seat).to_string(),
            format!("source:{}", section.source.as_str()),
        ],
        &section.open,
        with_annotations,
    );
    if with_annotations {
        deck::write_deck_content(out, &section.deck);
    } else {
        deck::write_deck_content_canonical(out, &section.deck);
    }
    write_words(
        out,
        &["end-deck".to_string()],
        &section.close,
        with_annotations,
    );
}

pub(crate) fn first_line(line: &RawLine) -> Result<(Annotations, FileKind), ReadError> {
    reject_mark(line)?;
    reject_indent(line)?;
    let mut args = Args::new(line);
    let row = args.positional()?;
    if name(row)? != "kamo" {
        return Err(ReadError::new(
            line.number,
            row.column,
            ErrorKind::UnknownRow,
        ));
    }
    let version = args.positional()?;
    if u32_number(version)? != crate::GRAMMAR_VERSION {
        return Err(ReadError::new(
            line.number,
            version.column,
            ErrorKind::GrammarVersion,
        ));
    }
    let file_kind = match name(args.positional()?)? {
        "record" => {
            let kind = args.positional()?;
            match name(kind)? {
                "full" => FileKind::Full,
                "observed" => FileKind::Observed,
                _ => return Err(kind.error(ErrorKind::NotCanonical)),
            }
        }
        "guess" => FileKind::Guess,
        _ => {
            return Err(ReadError::new(
                line.number,
                line.end_column,
                ErrorKind::NotCanonical,
            ));
        }
    };
    args.finish(&[])?;
    Ok((line.annotations(), file_kind))
}

fn seat_line(
    line: &RawLine,
    expected: Seat,
    kind: RecordKind,
) -> Result<Annotated<SeatEntry>, ReadError> {
    reject_mark(line)?;
    reject_indent(line)?;
    let mut args = Args::new(line);
    require(&args.positional()?, "seat")?;
    let found = seat(args.positional()?)?;
    if found != expected {
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::NotCanonical,
        ));
    }
    let player = string(args.key("player", SEAT_KEYS)?)?;
    let agent = name(args.key("agent", SEAT_KEYS)?)?.to_string();
    let class_token = args.key("class", SEAT_KEYS)?;
    let class = seat_class(class_token)?;
    // 再現できる記録の席は、いつも具体的なクラスを持つ [kamo:kind]。
    if kind.is_full() && !matches!(class, SeatClass::Class(_)) {
        return Err(class_token.error(ErrorKind::KindMismatch));
    }
    args.finish(SEAT_KEYS)?;
    Ok(Annotated {
        value: SeatEntry {
            player,
            agent,
            class,
        },
        annotations: line.annotations(),
    })
}

/// 席のクラスの値。`?`・`!` はカードの値と同じ意味。
fn seat_class(token: Token<'_>) -> Result<SeatClass, ReadError> {
    if token.quoted {
        return Err(token.error(ErrorKind::NotCanonical));
    }
    match token.text {
        "?" => Ok(SeatClass::Hidden),
        "!" => Ok(SeatClass::Unread),
        _ => {
            let class = deck::parse_class(token)?;
            // リーダーのクラスはニュートラルにならない。
            match class {
                Class::Neutral => Err(token.error(ErrorKind::NotCanonical)),
                class => Ok(SeatClass::Class(class)),
            }
        }
    }
}

fn viewpoint_line(line: &RawLine) -> Result<Annotated<Viewpoint>, ReadError> {
    reject_mark(line)?;
    reject_indent(line)?;
    // 旧名 `observer` は別名で受け付けず、知らない行として断る。
    if line.first() == "observer" {
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::UnknownRow,
        ));
    }
    let mut args = Args::new(line);
    require(&args.positional()?, "viewpoint")?;
    let viewpoint = match name(args.positional()?)? {
        "none" => Viewpoint::Nobody,
        "first" => Viewpoint::First,
        "second" => Viewpoint::Second,
        _ => {
            return Err(ReadError::new(
                line.number,
                line.end_column,
                ErrorKind::NotCanonical,
            ));
        }
    };
    args.finish(&[])?;
    Ok(Annotated {
        value: viewpoint,
        annotations: line.annotations(),
    })
}

fn hand_line(line: &RawLine) -> Result<Annotated<HandVisibility>, ReadError> {
    reject_mark(line)?;
    reject_indent(line)?;
    let mut args = Args::new(line);
    require(&args.positional()?, "hand")?;
    let first = visibility(args.key("first", HAND_KEYS)?)?;
    let second = visibility(args.key("second", HAND_KEYS)?)?;
    args.finish(HAND_KEYS)?;
    Ok(Annotated {
        value: HandVisibility { first, second },
        annotations: line.annotations(),
    })
}

fn origin_line(line: &RawLine) -> Result<Annotated<Origin>, ReadError> {
    reject_mark(line)?;
    reject_indent(line)?;
    let mut args = Args::new(line);
    require(&args.positional()?, "from")?;
    let record = hash::parse(args.key("record", ORIGIN_KEYS)?)?;
    let step = u32_number(args.key("step", ORIGIN_KEYS)?)?;
    args.finish(ORIGIN_KEYS)?;
    Ok(Annotated {
        value: Origin { record, step },
        annotations: line.annotations(),
    })
}

fn result_line(line: &RawLine, kind: RecordKind) -> Result<Annotated<ResultRow>, ReadError> {
    reject_mark(line)?;
    reject_indent(line)?;
    let mut args = Args::new(line);
    require(&args.positional()?, "result")?;
    let value = match name(args.positional()?)? {
        "first-wins" => ResultValue::FirstWins,
        "second-wins" => ResultValue::SecondWins,
        "draw" => ResultValue::Draw,
        "unfinished" => ResultValue::Unfinished,
        "unknown" => ResultValue::Unknown,
        _ => {
            return Err(ReadError::new(
                line.number,
                line.end_column,
                ErrorKind::NotCanonical,
            ));
        }
    };
    let hash = keyed_hash(&mut args, kind, RESULT_KEYS)?;
    args.finish(RESULT_KEYS)?;
    Ok(Annotated {
        value: ResultRow { value, hash },
        annotations: line.annotations(),
    })
}

/// 字下げした行を読む。値の行（再現できる記録）か、出来事の行（観測の記録）。
fn children(
    cursor: &mut Cursor<'_>,
    kind: RecordKind,
    parent: &Row,
    hand: HandVisibility,
) -> Result<Vec<BodyLine>, ReadError> {
    let mut out = Vec::new();
    // 初手の `pos` は u8 だが、読む側は256枚以上でも順序を数えられるように u32 で持つ。
    let mut dealt: [u32; 2] = [0, 0];
    // `dealt` は先攻の席の値をすべて並べ、続けて後攻の席の値を並べる。
    let mut last_dealt: Option<Seat> = None;
    while cursor.peek().is_some_and(|line| line.indent) {
        let line = cursor.next().expect("the indented line");
        let mut child = match kind {
            RecordKind::Full => {
                if !parent.can_hold_children() {
                    return Err(ReadError::new(
                        line.number,
                        line.first_column(),
                        ErrorKind::KindMismatch,
                    ));
                }
                if is_observed_event(line.first()) {
                    return Err(ReadError::new(
                        line.number,
                        line.first_column(),
                        ErrorKind::KindMismatch,
                    ));
                }
                let value = value_line(line, kind)?;
                if matches!(value, ValueRow::Dealt { .. }) != matches!(parent, Row::Opening(_)) {
                    return Err(ReadError::new(
                        line.number,
                        line.first_column(),
                        ErrorKind::NotCanonical,
                    ));
                }
                if let ValueRow::Dealt { seat, position, .. } = value {
                    // 初手の `pos` は、その席で引いた順（記録は1から。型は0からで持つ）[kamo:values]。
                    let index = seat.index();
                    if last_dealt.is_some_and(|previous| index < previous.index()) {
                        return Err(ReadError::new(
                            line.number,
                            line.first_column(),
                            ErrorKind::NotCanonical,
                        ));
                    }
                    last_dealt = Some(seat);
                    if u32::from(position) != dealt[index] {
                        return Err(ReadError::new(
                            line.number,
                            line.first_column(),
                            ErrorKind::NotCanonical,
                        ));
                    }
                    dealt[index] = dealt[index].checked_add(1).ok_or_else(|| {
                        ReadError::new(line.number, line.first_column(), ErrorKind::NotCanonical)
                    })?;
                }
                BodyLine::new(Row::Value(value))
            }
            RecordKind::Observed => {
                if !parent.can_hold_children() {
                    return Err(ReadError::new(
                        line.number,
                        line.first_column(),
                        ErrorKind::NotCanonical,
                    ));
                }
                let child = event_line(line, hand)?;
                // 初手は `opening` の下、マリガンで戻したカードは `mulligan` の下だけに置ける。
                let allowed = match &child.row {
                    Row::Dealt(_) => matches!(parent, Row::Opening(_)),
                    Row::Returned(_) => matches!(parent, Row::Mulligan(_)),
                    _ => true,
                };
                if !allowed {
                    return Err(ReadError::new(
                        line.number,
                        line.first_column(),
                        ErrorKind::NotCanonical,
                    ));
                }
                child
            }
        };
        child.annotations = line.annotations();
        out.push(child);
    }
    Ok(out)
}

/// 字下げの無い、本体の行を読む。
fn body_line(
    line: &RawLine,
    kind: RecordKind,
    hand: HandVisibility,
    turn: Option<Seat>,
) -> Result<BodyLine, ReadError> {
    reject_indent(line)?;
    let mark = mark_of(line);
    let word = line
        .words
        .get(usize::from(mark.is_some()))
        .ok_or_else(|| ReadError::new(line.number, line.first_column(), ErrorKind::Lexical))?;
    let row = word.text.as_str();
    if mark.is_some() && !is_markable(row) {
        let error = if is_known_row(row) {
            ErrorKind::Lexical
        } else {
            ErrorKind::UnknownRow
        };
        return Err(ReadError::new(line.number, word.column, error));
    }
    if is_move_row(row) && row != "end" {
        reject_hash(line)?;
    }
    let mut body = match row {
        "opening" => opening_line(line, kind)?,
        "turn" => {
            let mut args = Args::new(line);
            require(&args.positional()?, "turn")?;
            let number = u32_number(args.positional()?)?;
            let seat = seat(args.positional()?)?;
            args.finish(&[])?;
            BodyLine::new(Row::Turn(TurnRow { number, seat }))
        }
        "mulligan" => mulligan_line(line, kind, hand)?,
        "play" => play_line(line, kind)?,
        "attack" => attack_line(line, kind)?,
        "evolve" => unit_line(line, kind, "evolve", Row::Evolve)?,
        "super-evolve" => unit_line(line, kind, "super-evolve", Row::SuperEvolve)?,
        "engage" => unit_line(line, kind, "engage", Row::Engage)?,
        "fuse" => fuse_line(line, kind)?,
        "choose" => choose_line(line, kind)?,
        "arm-extra-pp" => {
            let mut args = move_args(line);
            require(&args.positional()?, "arm-extra-pp")?;
            args.finish(&[])?;
            BodyLine::new(Row::ArmExtraPp)
        }
        "end" => end_line(line, kind)?,
        "dealt" | "returned" | "drew" | "revealed" | "entered" | "destroyed" | "banished"
        | "transformed" | "gap" | "random" => {
            // 出来事の行と値の行は、起こした行の下に字下げして置く [kamo:events] [kamo:values]。
            return Err(ReadError::new(
                line.number,
                word.column,
                ErrorKind::NotCanonical,
            ));
        }
        "seed" | "reseed" => {
            return Err(ReadError::old(
                line.number,
                word.column,
                ErrorKind::UnknownRow,
            ));
        }
        "format" | "seat" | "viewpoint" | "hand" | "deck" | "end-deck" | "deck-name" | "class"
        | "card" | "from" | "result" => {
            return Err(ReadError::new(
                line.number,
                word.column,
                ErrorKind::NotCanonical,
            ));
        }
        _ => {
            return Err(ReadError::new(
                line.number,
                word.column,
                ErrorKind::UnknownRow,
            ));
        }
    };
    body.mark = mark;
    body.annotations = line.annotations();
    if let (Some(mark), Some(turn)) = (mark, turn) {
        if mark == turn {
            return Err(ReadError::new(
                line.number,
                line.first_column(),
                ErrorKind::NotCanonical,
            ));
        }
    }
    Ok(body)
}

/// `Action` に対応する行で、席の印を置けるもの。`mulligan` は席の欄を持つので入らない。
const MARKABLE_ROWS: [&str; 9] = [
    "play",
    "attack",
    "evolve",
    "super-evolve",
    "engage",
    "fuse",
    "choose",
    "arm-extra-pp",
    "end",
];

fn is_markable(row: &str) -> bool {
    MARKABLE_ROWS.contains(&row)
}

/// 指し手の行の名前か。
fn is_move_row(row: &str) -> bool {
    is_markable(row) || row == "mulligan"
}

/// 観測の記録だけが持つ出来事の行の名前か。
fn is_observed_event(row: &str) -> bool {
    matches!(
        row,
        "returned" | "revealed" | "entered" | "destroyed" | "banished" | "transformed" | "gap"
    )
}

/// 行の種類として知っている名前か。
fn is_known_row(row: &str) -> bool {
    is_move_row(row)
        || matches!(
            row,
            "opening"
                | "turn"
                | "dealt"
                | "returned"
                | "drew"
                | "revealed"
                | "entered"
                | "destroyed"
                | "banished"
                | "transformed"
                | "gap"
                | "format"
                | "seat"
                | "viewpoint"
                | "hand"
                | "deck"
                | "end-deck"
                | "deck-name"
                | "class"
                | "card"
                | "from"
                | "result"
        )
}

/// 行の頭の席の印。`^` は先攻、`v` は後攻。
fn mark_of(line: &RawLine) -> Option<Seat> {
    let word = line.words.first()?;
    if word.key_end.is_some() || word.quoted {
        return None;
    }
    match word.text.as_str() {
        "^" => Some(Seat::First),
        "v" => Some(Seat::Second),
        _ => None,
    }
}

/// 席の印を置けない行の頭に印があれば、字句の誤り。
pub(crate) fn reject_mark(line: &RawLine) -> Result<(), ReadError> {
    if mark_of(line).is_some() {
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::Lexical,
        ));
    }
    Ok(())
}

/// 字下げしてはいけない行が字下げされていれば、正規形でない。
pub(crate) fn reject_indent(line: &RawLine) -> Result<(), ReadError> {
    if line.indent {
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::NotCanonical,
        ));
    }
    Ok(())
}

/// `end` 以外の指し手の行が `hash` を持てば、記録の種類の誤り。
fn reject_hash(line: &RawLine) -> Result<(), ReadError> {
    let Some(word) = line.words.iter().find(|word| word.key() == Some("hash")) else {
        return Ok(());
    };
    Err(ReadError::new(
        line.number,
        word.column,
        ErrorKind::KindMismatch,
    ))
}

/// 席の印を読み飛ばして語を読む。
fn move_args(line: &RawLine) -> Args<'_> {
    Args::at(line, usize::from(mark_of(line).is_some()))
}

/// 席の印の語。
fn mark_word(seat: Seat) -> &'static str {
    match seat {
        Seat::First => "^",
        Seat::Second => "v",
    }
}

fn mulligan_line(
    line: &RawLine,
    kind: RecordKind,
    hand: HandVisibility,
) -> Result<BodyLine, ReadError> {
    let mut args = Args::new(line);
    require(&args.positional()?, "mulligan")?;
    let seat = seat(args.positional()?)?;
    let (key, token) = args.any_key(&["return", "count"], MULLIGAN_KEYS)?;
    let cards = match key {
        "return" => {
            if kind == RecordKind::Observed && hand.get(seat) == Visibility::Hidden {
                return Err(token.error(ErrorKind::KindMismatch));
            }
            let returns = positions(token, Limit::OpeningHand)?;
            if kind == RecordKind::Full
                && returns
                    .iter()
                    .any(|position| !matches!(position, Position::Index(_)))
            {
                return Err(token.error(ErrorKind::KindMismatch));
            }
            MulliganCards::Returned(returns)
        }
        "count" => {
            if kind == RecordKind::Full {
                return Err(token.error(ErrorKind::KindMismatch));
            }
            if hand.get(seat) == Visibility::Visible {
                return Err(token.error(ErrorKind::KindMismatch));
            }
            MulliganCards::Count(u32_number(token)?)
        }
        _ => unreachable!("the expected keys are checked"),
    };
    args.finish(MULLIGAN_KEYS)?;
    Ok(BodyLine::new(Row::Mulligan(MulliganRow { seat, cards })))
}

fn opening_line(line: &RawLine, kind: RecordKind) -> Result<BodyLine, ReadError> {
    let mut args = Args::new(line);
    require(&args.positional()?, "opening")?;
    let hash = keyed_hash(&mut args, kind, OPENING_KEYS)?;
    args.finish(OPENING_KEYS)?;
    Ok(BodyLine::new(Row::Opening(OpeningRow { hash })))
}

fn end_line(line: &RawLine, kind: RecordKind) -> Result<BodyLine, ReadError> {
    let mut args = move_args(line);
    require(&args.positional()?, "end")?;
    let hash = keyed_hash(&mut args, kind, END_KEYS)?;
    args.finish(END_KEYS)?;
    Ok(BodyLine::new(Row::End(EndRow { hash })))
}

fn play_line(line: &RawLine, kind: RecordKind) -> Result<BodyLine, ReadError> {
    let mut args = move_args(line);
    require(&args.positional()?, "play")?;
    let hand = concrete_position(args.key("hand", PLAY_KEYS)?, Limit::Unchecked, kind)?;
    let card = concrete_card(args.key("id", PLAY_KEYS)?, kind)?;
    args.finish(PLAY_KEYS)?;
    Ok(BodyLine::new(Row::Play(PlayRow { hand, card })))
}

fn unit_line(
    line: &RawLine,
    kind: RecordKind,
    row_name: &str,
    make: fn(UnitRow) -> Row,
) -> Result<BodyLine, ReadError> {
    let mut args = move_args(line);
    require(&args.positional()?, row_name)?;
    let unit = concrete_position(args.key("unit", UNIT_KEYS)?, Limit::BoardSlots, kind)?;
    let card = concrete_card(args.key("id", UNIT_KEYS)?, kind)?;
    args.finish(UNIT_KEYS)?;
    Ok(BodyLine::new(make(UnitRow { unit, card })))
}

fn fuse_line(line: &RawLine, kind: RecordKind) -> Result<BodyLine, ReadError> {
    let mut args = move_args(line);
    require(&args.positional()?, "fuse")?;
    let hand = concrete_position(args.key("hand", FUSE_KEYS)?, Limit::Unchecked, kind)?;
    let card = concrete_card(args.key("id", FUSE_KEYS)?, kind)?;
    args.finish(FUSE_KEYS)?;
    Ok(BodyLine::new(Row::Fuse(FuseRow { hand, card })))
}

fn attack_line(line: &RawLine, kind: RecordKind) -> Result<BodyLine, ReadError> {
    let mut args = move_args(line);
    require(&args.positional()?, "attack")?;
    let unit = concrete_position(
        args.key("unit", ATTACK_LEADER_KEYS)?,
        Limit::BoardSlots,
        kind,
    )?;
    let card = concrete_card(args.key("id", ATTACK_LEADER_KEYS)?, kind)?;
    let target_token = args.key("target", ATTACK_LEADER_KEYS)?;
    let (target, keys) = if !target_token.quoted && target_token.text == "leader" {
        (AttackTarget::Leader, ATTACK_LEADER_KEYS)
    } else {
        let position = concrete_position(target_token, Limit::BoardSlots, kind)?;
        let card = concrete_card(args.key("target-id", ATTACK_FOLLOWER_KEYS)?, kind)?;
        (
            AttackTarget::Follower { position, card },
            ATTACK_FOLLOWER_KEYS,
        )
    };
    args.finish(keys)?;
    Ok(BodyLine::new(Row::Attack(AttackRow { unit, card, target })))
}

fn choose_line(line: &RawLine, kind: RecordKind) -> Result<BodyLine, ReadError> {
    let mut args = move_args(line);
    require(&args.positional()?, "choose")?;
    let keyed = args.peek_word().is_some_and(|word| word.key().is_some());
    let (pick, keys) = if keyed {
        let (key, token) = args.any_key(&["enemy", "ally", "hand", "mode"], CHOOSE_KEYS)?;
        match key {
            "enemy" => {
                let position = concrete_position(token, Limit::BoardSlots, kind)?;
                let card = concrete_card(args.key("id", CHOOSE_ENEMY_KEYS)?, kind)?;
                (ChoosePick::Enemy { position, card }, CHOOSE_ENEMY_KEYS)
            }
            "ally" => {
                let position = concrete_position(token, Limit::BoardSlots, kind)?;
                let card = concrete_card(args.key("id", CHOOSE_ALLY_KEYS)?, kind)?;
                (ChoosePick::Ally { position, card }, CHOOSE_ALLY_KEYS)
            }
            "hand" => {
                let position = concrete_position(token, Limit::Unchecked, kind)?;
                let card = concrete_card(args.key("id", CHOOSE_HAND_KEYS)?, kind)?;
                (ChoosePick::Hand { position, card }, CHOOSE_HAND_KEYS)
            }
            "mode" => (ChoosePick::Mode(ordinal_u32(token)?), CHOOSE_MODE_KEYS),
            _ => unreachable!("the expected keys are checked"),
        }
    } else {
        let token = args.positional()?;
        match name(token)? {
            "enemy-leader" => (ChoosePick::EnemyLeader, &[][..]),
            "done" => (ChoosePick::Done, &[][..]),
            _ => return Err(token.error(ErrorKind::NotCanonical)),
        }
    };
    args.finish(keys)?;
    Ok(BodyLine::new(Row::Choose(ChooseRow { pick })))
}

/// 結果・`end`・`opening` の行の `hash`。再現できる記録だけが持ち、省いてよい。
///
/// 人が手で直した記録のために `hash` の無い区切りも読む。
/// 省いた区切りは再生が照らさない [kamo:hash]。
fn keyed_hash(
    args: &mut Args<'_>,
    kind: RecordKind,
    keys: &[&str],
) -> Result<Option<Hash>, ReadError> {
    if kind == RecordKind::Observed {
        if let Some(word) = args.peek_word() {
            if word.key() == Some("hash") {
                return Err(ReadError::new(
                    args.line_number(),
                    word.column,
                    ErrorKind::KindMismatch,
                ));
            }
        }
        return Ok(None);
    }
    match args.optional_key("hash", keys)? {
        Some(token) => Ok(Some(hash::parse(token)?)),
        None => Ok(None),
    }
}

/// 字下げした値の行を読む。再現できる記録だけが持つ。
fn value_line(line: &RawLine, kind: RecordKind) -> Result<ValueRow, ReadError> {
    reject_mark(line)?;
    let mut args = Args::new(line);
    let row = args.positional()?;
    match name(row)? {
        "drew" => {
            let seat = seat(args.positional()?)?;
            let (key, token) = args.any_key(&["id", "deck-out"], DREW_VALUE_KEYS)?;
            let value = match key {
                "id" => {
                    let (card, state) = deck_card(&mut args, token, DREW_VALUE_KEYS)?;
                    ValueRow::Drew { seat, card, state }
                }
                "deck-out" => ValueRow::DeckOut {
                    seat,
                    bottom: deck_bottom_word(token)?,
                },
                _ => unreachable!("the expected keys are checked"),
            };
            args.finish(DREW_VALUE_KEYS)?;
            Ok(value)
        }
        "dealt" => {
            let seat = seat(args.positional()?)?;
            // 再現できる記録の `dealt` は位置とカードの値だけを持つ。`count` は観測の記録の形。
            if let Some(word) = line.words.iter().find(|word| word.key() == Some("count")) {
                return Err(ReadError::new(
                    line.number,
                    word.column,
                    ErrorKind::KindMismatch,
                ));
            }
            let position =
                value_position(args.key("pos", DEALT_VALUE_KEYS)?, Limit::OpeningHand, kind)?;
            let token = args.key("id", DEALT_VALUE_KEYS)?;
            let (card, state) = deck_card(&mut args, token, DEALT_VALUE_KEYS)?;
            args.finish(DEALT_VALUE_KEYS)?;
            Ok(ValueRow::Dealt {
                seat,
                position,
                card,
                state,
            })
        }
        "random" => {
            let kind_token = args.positional()?;
            let value = match name(kind_token)? {
                "deck" => {
                    let seat = seat(args.positional()?)?;
                    let token = args.key("id", DECK_VALUE_KEYS)?;
                    let (card, state) = deck_card(&mut args, token, DECK_VALUE_KEYS)?;
                    args.finish(DECK_VALUE_KEYS)?;
                    ValueRow::Deck { seat, card, state }
                }
                "card" => {
                    let card = plain_card(args.key("id", CARD_VALUE_KEYS)?)?;
                    args.finish(CARD_VALUE_KEYS)?;
                    ValueRow::Card(card)
                }
                "hand" => {
                    let seat = seat(args.positional()?)?;
                    let position =
                        value_position(args.key("pos", HAND_VALUE_KEYS)?, Limit::Unchecked, kind)?;
                    let card = plain_card(args.key("id", HAND_VALUE_KEYS)?)?;
                    args.finish(HAND_VALUE_KEYS)?;
                    ValueRow::Hand {
                        seat,
                        position,
                        card,
                    }
                }
                "unit" => {
                    let seat = seat(args.positional()?)?;
                    let position =
                        value_position(args.key("pos", HAND_VALUE_KEYS)?, Limit::BoardSlots, kind)?;
                    let card = plain_card(args.key("id", HAND_VALUE_KEYS)?)?;
                    args.finish(HAND_VALUE_KEYS)?;
                    ValueRow::Unit {
                        seat,
                        position,
                        card,
                    }
                }
                "leader" => {
                    let seat = seat(args.positional()?)?;
                    args.finish(&[])?;
                    ValueRow::Leader(seat)
                }
                "choice" => {
                    let number = ordinal_u8(args.positional()?)?;
                    args.finish(&[])?;
                    ValueRow::Choice(number)
                }
                "faith" => {
                    let part = ordinal_u8(args.positional()?)?;
                    args.finish(&[])?;
                    ValueRow::Faith(part)
                }
                _ => return Err(kind_token.error(ErrorKind::NotCanonical)),
            };
            Ok(value)
        }
        "seed" | "reseed" => Err(ReadError::old(
            line.number,
            row.column,
            ErrorKind::UnknownRow,
        )),
        _ => {
            let error = if is_known_row(row.text) {
                ErrorKind::NotCanonical
            } else {
                ErrorKind::UnknownRow
            };
            Err(row.error(error))
        }
    }
}

/// 値の行の位置。再現できる記録では具体的な値だけを置ける。
fn value_position(token: Token<'_>, limit: Limit, kind: RecordKind) -> Result<u8, ReadError> {
    match concrete_position(token, limit, kind)? {
        Position::Index(index) => {
            u8::try_from(index).map_err(|_| token.error(ErrorKind::NotCanonical))
        }
        Position::Unknown | Position::Unreadable => Err(token.error(ErrorKind::KindMismatch)),
    }
}

/// 山札のカードの値と、その直後の `state:` の状態。
///
/// `state` は `id` の直後にだけ置ける。
/// 別の位置の `state:` は読まずに残し、`Args::finish` がほかのキーの順の違いと同じ扱いで断る。
fn deck_card(
    args: &mut Args<'_>,
    token: Token<'_>,
    keys: &[&str],
) -> Result<(CardId, Option<Box<ReserveState>>), ReadError> {
    let card = reserve::card(token)?;
    let state = if args
        .peek_word()
        .is_some_and(|word| word.key() == Some("state"))
    {
        Some(reserve::parse_word(args.key("state", keys)?)?)
    } else {
        None
    };
    Ok((card, state))
}

/// 状態を持てないカードの値。
fn plain_card(token: Token<'_>) -> Result<CardId, ReadError> {
    reserve::card(token)
}

/// 山札から引いたときに出るカードの語 [rule:zones.deck-out]。
fn deck_bottom_word(token: Token<'_>) -> Result<DeckBottom, ReadError> {
    match name(token)? {
        "reaper" => Ok(DeckBottom::Reaper),
        "victory" => Ok(DeckBottom::Victory),
        _ => Err(token.error(ErrorKind::NotCanonical)),
    }
}

/// 字下げした出来事の行を読む。観測の記録だけが持つ。
fn event_line(line: &RawLine, hand: HandVisibility) -> Result<BodyLine, ReadError> {
    reject_mark(line)?;
    let row = line
        .words
        .first()
        .ok_or_else(|| ReadError::new(line.number, line.first_column(), ErrorKind::Lexical))?;
    let body = match row.text.as_str() {
        "dealt" => dealt_line(line, hand)?,
        "returned" => card_event_line(line, Row::Returned, hand)?,
        "drew" => {
            // 観測の記録の `drew` はカードの値を持つ。`deck-out` は再現できる記録の形。
            if let Some(word) = line
                .words
                .iter()
                .find(|word| word.key() == Some("deck-out"))
            {
                return Err(ReadError::new(
                    line.number,
                    word.column,
                    ErrorKind::KindMismatch,
                ));
            }
            card_event_line(line, Row::Drew, hand)?
        }
        "revealed" => event_line_of(line, EventKind::Revealed)?,
        "entered" => event_line_of(line, EventKind::Entered)?,
        "destroyed" => event_line_of(line, EventKind::Destroyed)?,
        "banished" => event_line_of(line, EventKind::Banished)?,
        "transformed" => event_line_of(line, EventKind::Transformed)?,
        "gap" => {
            let mut args = Args::new(line);
            require(&args.positional()?, "gap")?;
            args.finish(&[])?;
            BodyLine::new(Row::Gap)
        }
        "seed" | "reseed" => {
            return Err(ReadError::old(
                line.number,
                row.column,
                ErrorKind::UnknownRow,
            ));
        }
        "random" => {
            return Err(ReadError::new(
                line.number,
                row.column,
                ErrorKind::KindMismatch,
            ));
        }
        _ => {
            return Err(ReadError::new(
                line.number,
                row.column,
                if is_known_row(&row.text) {
                    ErrorKind::NotCanonical
                } else {
                    ErrorKind::UnknownRow
                },
            ));
        }
    };
    Ok(body)
}

fn dealt_line(line: &RawLine, hand: HandVisibility) -> Result<BodyLine, ReadError> {
    let mut args = Args::new(line);
    require(&args.positional()?, "dealt")?;
    let seat = seat(args.positional()?)?;
    let (key, token) = args.any_key(&["pos", "count"], DEALT_KEYS)?;
    let visible = hand.get(seat) == Visibility::Visible;
    let cards = match key {
        "pos" => {
            if !visible {
                return Err(token.error(ErrorKind::KindMismatch));
            }
            let position = position_upto(token, Limit::OpeningHand)?;
            let card = event_card(args.key("id", DEALT_KEYS)?)?;
            DealtCards::Visible { position, card }
        }
        "count" => {
            if visible {
                return Err(token.error(ErrorKind::KindMismatch));
            }
            DealtCards::Hidden {
                count: u32_number(token)?,
            }
        }
        _ => unreachable!("the expected keys are checked"),
    };
    args.finish(DEALT_KEYS)?;
    Ok(BodyLine::new(Row::Dealt(DealtRow { seat, cards })))
}

fn card_event_line(
    line: &RawLine,
    make: fn(CardEvent) -> Row,
    hand: HandVisibility,
) -> Result<BodyLine, ReadError> {
    let mut args = Args::new(line);
    require(
        &args.positional()?,
        row_name(&make(CardEvent {
            seat: Seat::First,
            card: CardValue::Unknown,
        })),
    )?;
    let seat = seat(args.positional()?)?;
    if line.first() == "returned" && hand.get(seat) == Visibility::Hidden {
        return Err(ReadError::new(
            line.number,
            line.first_column(),
            ErrorKind::KindMismatch,
        ));
    }
    let card = event_card(args.key("id", CARD_EVENT_KEYS)?)?;
    args.finish(CARD_EVENT_KEYS)?;
    Ok(BodyLine::new(make(CardEvent { seat, card })))
}

fn event_line_of(line: &RawLine, kind: EventKind) -> Result<BodyLine, ReadError> {
    let mut args = Args::new(line);
    require(&args.positional()?, event_kind_word(kind))?;
    let seat = seat(args.positional()?)?;
    let card = event_card(args.key("id", EVENT_KEYS)?)?;
    let via = match name(args.key("via", EVENT_KEYS)?)? {
        "screen" => Via::Screen,
        "log" => Via::Log,
        _ => {
            return Err(ReadError::new(
                line.number,
                line.end_column,
                ErrorKind::NotCanonical,
            ));
        }
    };
    args.finish(EVENT_KEYS)?;
    Ok(BodyLine::new(event_rows(
        kind,
        EventRow {
            kind,
            seat,
            card,
            via,
        },
    )))
}

/// 出来事の行のカードの値。状態は持たない（`#` と `{…}` は書けない）。
fn event_card(token: Token<'_>) -> Result<CardValue, ReadError> {
    if token.text.contains(['#', '{', '}']) {
        return Err(token.error(ErrorKind::Lexical));
    }
    card_value(token)
}

/// 指し手の位置。`max` を渡すと、1からその上限までを受ける。
///
/// 手札の位置はそのときの手札の枚数で上限が変わるので `None` にする。
fn concrete_position(
    token: Token<'_>,
    limit: Limit,
    kind: RecordKind,
) -> Result<Position, ReadError> {
    let value = position_upto(token, limit)?;
    if kind == RecordKind::Full && !matches!(value, Position::Index(_)) {
        return Err(token.error(ErrorKind::KindMismatch));
    }
    Ok(value)
}

fn concrete_card(token: Token<'_>, kind: RecordKind) -> Result<CardValue, ReadError> {
    let value = card_value(token)?;
    if kind == RecordKind::Full && !matches!(value, CardValue::Id(_)) {
        return Err(token.error(ErrorKind::KindMismatch));
    }
    Ok(value)
}

fn visibility(token: Token<'_>) -> Result<Visibility, ReadError> {
    match name(token)? {
        "visible" => Ok(Visibility::Visible),
        "hidden" => Ok(Visibility::Hidden),
        _ => Err(token.error(ErrorKind::NotCanonical)),
    }
}

fn visibility_word(value: Visibility) -> &'static str {
    match value {
        Visibility::Visible => "visible",
        Visibility::Hidden => "hidden",
    }
}

fn viewpoint_word(value: Viewpoint) -> &'static str {
    match value {
        Viewpoint::Nobody => "none",
        Viewpoint::First => "first",
        Viewpoint::Second => "second",
    }
}

fn result_word(value: ResultValue) -> &'static str {
    match value {
        ResultValue::FirstWins => "first-wins",
        ResultValue::SecondWins => "second-wins",
        ResultValue::Draw => "draw",
        ResultValue::Unfinished => "unfinished",
        ResultValue::Unknown => "unknown",
    }
}

fn seat_words(seat: Seat, entry: &SeatEntry) -> Vec<String> {
    let mut player = String::new();
    write_string(&mut player, &entry.player);
    alloc::vec![
        "seat".to_string(),
        seat_name(seat).to_string(),
        format!("player:{player}"),
        format!("agent:{}", entry.agent),
        format!("class:{}", entry.class.word()),
    ]
}

fn row_words(row: &Row) -> Vec<String> {
    match row {
        Row::Opening(opening) => {
            let mut words = alloc::vec!["opening".to_string()];
            if let Some(hash) = opening.hash {
                words.push(format!("hash:{hash}"));
            }
            words
        }
        Row::Mulligan(mulligan) => {
            let mut words =
                alloc::vec!["mulligan".to_string(), seat_name(mulligan.seat).to_string()];
            match &mulligan.cards {
                MulliganCards::Returned(returns) => {
                    let value = if returns.is_empty() {
                        "-".to_string()
                    } else {
                        returns
                            .iter()
                            .map(|position| position_word(*position))
                            .collect::<Vec<_>>()
                            .join(",")
                    };
                    words.push(format!("return:{value}"));
                }
                MulliganCards::Count(count) => words.push(format!("count:{count}")),
            }
            words
        }
        Row::Turn(turn) => alloc::vec![
            "turn".to_string(),
            turn.number.to_string(),
            seat_name(turn.seat).to_string(),
        ],
        Row::Play(play) => alloc::vec![
            "play".to_string(),
            format!("hand:{}", position_word(play.hand)),
            format!("id:{}", card_word(play.card)),
        ],
        Row::Attack(attack) => {
            let mut words = alloc::vec![
                "attack".to_string(),
                format!("unit:{}", position_word(attack.unit)),
                format!("id:{}", card_word(attack.card)),
            ];
            match attack.target {
                AttackTarget::Leader => words.push("target:leader".to_string()),
                AttackTarget::Follower { position, card } => {
                    words.push(format!("target:{}", position_word(position)));
                    words.push(format!("target-id:{}", card_word(card)));
                }
            }
            words
        }
        Row::Evolve(unit) => unit_words("evolve", unit),
        Row::SuperEvolve(unit) => unit_words("super-evolve", unit),
        Row::Engage(unit) => unit_words("engage", unit),
        Row::Fuse(fuse) => alloc::vec![
            "fuse".to_string(),
            format!("hand:{}", position_word(fuse.hand)),
            format!("id:{}", card_word(fuse.card)),
        ],
        Row::Choose(choose) => {
            let mut words = alloc::vec!["choose".to_string()];
            match choose.pick {
                ChoosePick::Enemy { position, card } => {
                    words.push(format!("enemy:{}", position_word(position)));
                    words.push(format!("id:{}", card_word(card)));
                }
                ChoosePick::Ally { position, card } => {
                    words.push(format!("ally:{}", position_word(position)));
                    words.push(format!("id:{}", card_word(card)));
                }
                ChoosePick::Hand { position, card } => {
                    words.push(format!("hand:{}", position_word(position)));
                    words.push(format!("id:{}", card_word(card)));
                }
                ChoosePick::Mode(mode) => words.push(format!("mode:{}", ordinal_word_u32(mode))),
                ChoosePick::EnemyLeader => words.push("enemy-leader".to_string()),
                ChoosePick::Done => words.push("done".to_string()),
            }
            words
        }
        Row::ArmExtraPp => alloc::vec!["arm-extra-pp".to_string()],
        Row::End(end) => {
            let mut words = alloc::vec!["end".to_string()];
            if let Some(hash) = end.hash {
                words.push(format!("hash:{hash}"));
            }
            words
        }
        Row::Value(value) => value_words(value),
        Row::Dealt(dealt) => {
            let mut words = alloc::vec!["dealt".to_string(), seat_name(dealt.seat).to_string()];
            match dealt.cards {
                DealtCards::Visible { position, card } => {
                    words.push(format!("pos:{}", position_word(position)));
                    words.push(format!("id:{}", card_word(card)));
                }
                DealtCards::Hidden { count } => words.push(format!("count:{count}")),
            }
            words
        }
        Row::Returned(event) => card_event_words("returned", event),
        Row::Drew(event) => card_event_words("drew", event),
        Row::Revealed(event) => event_words("revealed", event),
        Row::Entered(event) => event_words("entered", event),
        Row::Destroyed(event) => event_words("destroyed", event),
        Row::Banished(event) => event_words("banished", event),
        Row::Transformed(event) => event_words("transformed", event),
        Row::Gap => alloc::vec!["gap".to_string()],
    }
}

fn value_words(value: &ValueRow) -> Vec<String> {
    match value {
        ValueRow::Drew { seat, card, state } => {
            let mut words = alloc::vec![
                "drew".to_string(),
                seat_name(*seat).to_string(),
                format!("id:{}", card.raw()),
            ];
            push_state(&mut words, state.as_deref());
            words
        }
        ValueRow::Dealt {
            seat,
            position,
            card,
            state,
        } => {
            let mut words = alloc::vec![
                "dealt".to_string(),
                seat_name(*seat).to_string(),
                format!("pos:{}", ordinal_word(*position)),
                format!("id:{}", card.raw()),
            ];
            push_state(&mut words, state.as_deref());
            words
        }
        ValueRow::Deck { seat, card, state } => {
            let mut words = alloc::vec![
                "random".to_string(),
                "deck".to_string(),
                seat_name(*seat).to_string(),
                format!("id:{}", card.raw()),
            ];
            push_state(&mut words, state.as_deref());
            words
        }
        ValueRow::DeckOut { seat, bottom } => alloc::vec![
            "drew".to_string(),
            seat_name(*seat).to_string(),
            format!(
                "deck-out:{}",
                match bottom {
                    DeckBottom::Reaper => "reaper",
                    DeckBottom::Victory => "victory",
                }
            ),
        ],
        ValueRow::Card(card) => alloc::vec![
            "random".to_string(),
            "card".to_string(),
            format!("id:{}", card.raw()),
        ],
        ValueRow::Hand {
            seat,
            position,
            card,
        } => alloc::vec![
            "random".to_string(),
            "hand".to_string(),
            seat_name(*seat).to_string(),
            format!("pos:{}", ordinal_word(*position)),
            format!("id:{}", card.raw()),
        ],
        ValueRow::Unit {
            seat,
            position,
            card,
        } => alloc::vec![
            "random".to_string(),
            "unit".to_string(),
            seat_name(*seat).to_string(),
            format!("pos:{}", ordinal_word(*position)),
            format!("id:{}", card.raw()),
        ],
        ValueRow::Leader(seat) => alloc::vec![
            "random".to_string(),
            "leader".to_string(),
            seat_name(*seat).to_string(),
        ],
        ValueRow::Choice(number) => alloc::vec![
            "random".to_string(),
            "choice".to_string(),
            ordinal_word(*number),
        ],
        ValueRow::Faith(part) => {
            alloc::vec![
                "random".to_string(),
                "faith".to_string(),
                ordinal_word(*part),
            ]
        }
    }
}

/// 山札のカードの状態を、`id` の直後の `state:` の語として足す。印刷されたままなら足さない。
fn push_state(words: &mut Vec<String>, state: Option<&ReserveState>) {
    if let Some(block) = state.and_then(reserve::write) {
        words.push(format!("state:{{{block}}}"));
    }
}

fn unit_words(name: &str, unit: &UnitRow) -> Vec<String> {
    alloc::vec![
        name.to_string(),
        format!("unit:{}", position_word(unit.unit)),
        format!("id:{}", card_word(unit.card)),
    ]
}

fn card_event_words(name: &str, event: &CardEvent) -> Vec<String> {
    alloc::vec![
        name.to_string(),
        seat_name(event.seat).to_string(),
        format!("id:{}", card_word(event.card)),
    ]
}

fn event_words(name: &str, event: &EventRow) -> Vec<String> {
    alloc::vec![
        name.to_string(),
        seat_name(event.seat).to_string(),
        format!("id:{}", card_word(event.card)),
        format!(
            "via:{}",
            match event.via {
                Via::Screen => "screen",
                Via::Log => "log",
            }
        ),
    ]
}

fn position_word(position: Position) -> String {
    match position {
        // `usize` より広い型で足すと、`usize::MAX` でも桁あふれせず、読み直しの `lexical` になる。
        Position::Index(index) => (index as u128 + 1).to_string(),
        Position::Unknown => "?".to_string(),
        Position::Unreadable => "!".to_string(),
    }
}

/// 0からの添え字を、記録の1からの番号にする。
fn ordinal_word(value: u8) -> String {
    (u16::from(value) + 1).to_string()
}

/// 0からの添え字を、記録の1からの番号にする。
fn ordinal_word_u32(value: u32) -> String {
    (u64::from(value) + 1).to_string()
}

fn card_word(card: CardValue) -> String {
    match card {
        CardValue::Id(id) => id.to_string(),
        CardValue::Unknown => "?".to_string(),
        CardValue::Unreadable => "!".to_string(),
    }
}

/// 行の名前。
fn row_name(row: &Row) -> &'static str {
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

fn event_kind_word(kind: EventKind) -> &'static str {
    match kind {
        EventKind::Revealed => "revealed",
        EventKind::Entered => "entered",
        EventKind::Destroyed => "destroyed",
        EventKind::Banished => "banished",
        EventKind::Transformed => "transformed",
    }
}

fn event_rows(kind: EventKind, row: EventRow) -> Row {
    match kind {
        EventKind::Revealed => Row::Revealed(row),
        EventKind::Entered => Row::Entered(row),
        EventKind::Destroyed => Row::Destroyed(row),
        EventKind::Banished => Row::Banished(row),
        EventKind::Transformed => Row::Transformed(row),
    }
}
