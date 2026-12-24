//! `Recorder`：対局の行動を `.kamo` の `Record` に書く。

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use cardsim_core::{Action, CardId, Class, Event, Game, Outcome, Phase, RandomValue, Seat};
use cardsim_kamo::{
    ActionCard, Annotated, Annotations, BodyLine, CardEntry, DeckBody, DeckSection, DeckSource,
    HandVisibility, Hash, OpeningRow, Origin, Record, RecordKind, ResultRow, ResultValue, Row,
    SeatClass, SeatEntry, TurnRow, UnseenValue, ValueRow, Viewpoint, action_to_row, board_hash,
};
use cardsim_loadout::Format;

/// 記録を作れない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecorderError {
    /// 封をしていない盤面（記録を持たない）。
    Unsealed,
    /// 初手の値が山札から引いたカードでない。
    OpeningValue(RandomValue),
    /// 中身の無い札の値は記録に書けない。
    UnseenValue(UnseenValue),
}

impl core::fmt::Display for RecorderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unsealed => write!(f, "the game is not sealed, so it has no record to write"),
            Self::OpeningValue(value) => {
                write!(f, "the opening value is not a drawn card: {value:?}")
            }
            Self::UnseenValue(error) => write!(f, "{error}"),
        }
    }
}

impl core::error::Error for RecorderError {}

/// 記録の見出しに書く、席ごとのデッキと操作担当。
#[derive(Clone, Debug)]
pub struct SeatInput {
    /// `Game::new` に渡した並びのデッキ。カードIDの昇順。
    pub deck: Vec<CardId>,
    /// デッキ名（カード名ではない）。
    pub name: Option<String>,
    /// 席のクラス。再現できる記録の席はいつも具体的なクラスを持つ。
    pub class: Class,
    /// 操作を担当した人間または `Agent` の種類の語。
    pub agent: String,
}

/// 対局の行動を順に記録して `Record` を作る。
///
/// 呼び出し側で対局を進めて行動前後の盤面を渡す。
/// 最後に [`Recorder::finish`] へ終了時の盤面を渡して結果を設定する。
pub struct Recorder {
    record: Record,
    /// 指し手の数。
    moves: usize,
    /// 最後に `turn` の行を書いた、エンジンの通しのターン。0はまだ書いていない。
    turn: u32,
    /// 読んだ `Game::trace` の出来事の数。
    events: usize,
    /// 次の `turn` の行の下に置く値。ターンの境目（`TurnStart`）より後に出た値。
    pending_turn: Option<PendingTurn>,
}

/// 次の `turn` の行と、その下に置く値。
struct PendingTurn {
    /// エンジンの通しのターン。`turn` の行を書く所を見分ける。
    turn: u32,
    row: TurnRow,
    values: Vec<BodyLine>,
}

impl Recorder {
    /// 対局記録を開始する。
    /// `game` は `Game::new`（または値で始めた `Game::new_with_values`）の直後の盤面で、封をしていること。
    ///
    /// `seats` のデッキは `Game::new` に渡した並び（カードIDの昇順）。
    pub fn new(game: &Game, seats: [SeatInput; 2], format: Format) -> Result<Self, RecorderError> {
        let trace = game.trace().ok_or(RecorderError::Unsealed)?;
        let mut opening = Vec::new();
        let mut positions = [0u8; 2];
        for event in trace.events() {
            let Event::Random { value, drew, .. } = event else {
                continue;
            };
            let RandomValue::DeckCard { seat, card, state } = &value.truth else {
                return Err(RecorderError::OpeningValue(value.truth.clone()));
            };
            if !drew {
                return Err(RecorderError::OpeningValue(value.truth.clone()));
            }
            let position = positions[seat.index()];
            positions[seat.index()] += 1;
            opening.push(BodyLine::new(Row::Value(ValueRow::Dealt {
                seat: *seat,
                position,
                card: *card,
                state: state.clone(),
            })));
        }
        let [first, second] = seats;
        let seats = [seat_entry(&first), seat_entry(&second)];
        let decks = [deck_section(&first), deck_section(&second)];
        let mut opening_line = BodyLine::new(Row::Opening(OpeningRow {
            hash: Some(board_hash(game)),
        }));
        opening_line.children = opening;
        let record = Record {
            header: Annotations::empty(),
            kind: RecordKind::Full,
            format: Annotated::new(format),
            seats,
            viewpoint: Annotated::new(Viewpoint::Nobody),
            hand: Annotated::new(HandVisibility {
                first: cardsim_kamo::Visibility::Visible,
                second: cardsim_kamo::Visibility::Visible,
            }),
            decks,
            from: None,
            body: vec![opening_line],
            result: Annotated::new(ResultRow {
                value: ResultValue::Unfinished,
                hash: Some(board_hash(game)),
            }),
            result_events: Vec::new(),
        };
        Ok(Self {
            record,
            moves: 0,
            turn: 0,
            events: trace.len(),
            pending_turn: None,
        })
    }

    /// 行動と実行後の盤面を記録する。
    pub fn record(
        &mut self,
        before: &Game,
        action: Action,
        after: &Game,
    ) -> Result<(), RecorderError> {
        self.record_with(&note(before, action), action, after)
    }

    /// [`note`] で行動の前の盤面から写した値を使って行動を記録する。
    /// 行動の前の盤面を複製しなくてよい。
    /// 封をしていない盤面なら `Err`。
    pub fn record_with(
        &mut self,
        note: &ActionNote,
        action: Action,
        after: &Game,
    ) -> Result<(), RecorderError> {
        let trace = after.trace().ok_or(RecorderError::Unsealed)?;
        if !matches!(action, Action::Mulligan { .. }) && note.turn != self.turn {
            self.flush_turn();
        }
        let hash = matches!(action, Action::EndTurn).then(|| board_hash(after));
        let cards = &note.cards;
        let mut line = action_to_row(action, note.seat, hash, &|which| {
            cards.iter().find(|(slot, _)| *slot == which).map_or_else(
                || panic!("the note has no card for {which:?}"),
                |(_, id)| *id,
            )
        });
        // 行動の後に出た値を、出た順に読む。
        // ターンの境目（`TurnStart`）より後の値は、次の `turn` の行の下に置く [kamo:values]。
        let mut split: Option<(u32, TurnRow, Vec<BodyLine>)> = None;
        for event in trace.events().skip(self.events) {
            match event {
                Event::Random { value, drew, .. } => {
                    let row = ValueRow::from_random(value.truth.clone(), *drew)
                        .map_err(RecorderError::UnseenValue)?;
                    let child = BodyLine::new(Row::Value(row));
                    match &mut split {
                        Some((_, _, values)) => values.push(child),
                        None => line.children.push(child),
                    }
                }
                Event::TurnStart { seat } => {
                    let row = TurnRow {
                        number: after.player(*seat).turns_taken,
                        seat: *seat,
                    };
                    split = Some((after.turn, row, Vec::new()));
                }
                _ => {}
            }
        }
        self.events = trace.len();
        self.record.body.push(line);
        self.moves += 1;
        if let Some((turn, row, values)) = split {
            self.pending_turn = Some(PendingTurn { turn, row, values });
        }
        Ok(())
    }

    /// これまでに記録した指し手の数。
    pub fn len(&self) -> usize {
        self.moves
    }

    pub fn is_empty(&self) -> bool {
        self.moves == 0
    }

    /// 別の記録から分かれたことを書く [kamo:header]。`step` は元の記録と共有する指し手の数（選択も数える）。
    pub fn set_origin(&mut self, record: Hash, step: u32) {
        self.record.from = Some(Annotated::new(Origin { record, step }));
    }

    /// 記録を終了して `game` から対局結果を書き込む。
    /// `game` は最後に記録した行動後の盤面。
    /// 対局中なら結果は `unfinished`。
    pub fn finish(mut self, game: &Game) -> Record {
        self.flush_turn();
        self.record.result = Annotated::new(ResultRow {
            value: result_value(game.phase),
            hash: Some(board_hash(game)),
        });
        self.record
    }

    /// 次の `turn` の行を、その下に置く値とともに書く。
    fn flush_turn(&mut self) {
        let Some(pending) = self.pending_turn.take() else {
            return;
        };
        let mut line = BodyLine::new(Row::Turn(pending.row));
        line.children = pending.values;
        self.record.body.push(line);
        self.turn = pending.turn;
    }
}

/// 行動の前の盤面から写した、行に書くターンとカード。
pub struct ActionNote {
    /// エンジンの通しのターン。`turn` の行を書く所を見分ける。
    turn: u32,
    seat: Seat,
    cards: Vec<(ActionCard, CardId)>,
}

/// 行動の前の盤面から、行に書くターンとカードを写す。
pub fn note(game: &Game, action: Action) -> ActionNote {
    let seat = game
        .deciding_seat()
        .expect("the action comes from a board that is deciding");
    let mut cards = Vec::new();
    match action {
        Action::Play { hand } => cards.push((
            ActionCard::Hand(hand),
            card_at(game, seat, ActionCard::Hand(hand)),
        )),
        Action::Attack { attacker, target } => {
            cards.push((
                ActionCard::Ally(attacker),
                card_at(game, seat, ActionCard::Ally(attacker)),
            ));
            if let cardsim_core::Target::Follower(index) = target {
                cards.push((
                    ActionCard::Enemy(index),
                    card_at(game, seat, ActionCard::Enemy(index)),
                ));
            }
        }
        Action::Evolve { unit } | Action::SuperEvolve { unit } | Action::Engage { unit } => {
            cards.push((
                ActionCard::Ally(unit),
                card_at(game, seat, ActionCard::Ally(unit)),
            ));
        }
        Action::Fuse { hand } => cards.push((
            ActionCard::Hand(hand),
            card_at(game, seat, ActionCard::Hand(hand)),
        )),
        Action::Choose(pick) => match pick {
            cardsim_core::Pick::Enemy(index) => {
                cards.push((
                    ActionCard::Enemy(index),
                    card_at(game, seat, ActionCard::Enemy(index)),
                ));
            }
            cardsim_core::Pick::Ally(index) => {
                cards.push((
                    ActionCard::Ally(index),
                    card_at(game, seat, ActionCard::Ally(index)),
                ));
            }
            cardsim_core::Pick::Hand(index) => {
                cards.push((
                    ActionCard::Hand(index),
                    card_at(game, seat, ActionCard::Hand(index)),
                ));
            }
            cardsim_core::Pick::EnemyLeader
            | cardsim_core::Pick::Mode(_)
            | cardsim_core::Pick::Done => {}
        },
        Action::Mulligan { .. } | Action::ArmExtraPp | Action::EndTurn => {}
    }
    ActionNote {
        turn: game.turn,
        seat,
        cards,
    }
}

/// 席の見出し。プレイヤーの名前は記録に無いので空の文字列にする。
fn seat_entry(input: &SeatInput) -> Annotated<SeatEntry> {
    Annotated::new(SeatEntry {
        player: String::new(),
        agent: input.agent.clone(),
        class: SeatClass::Class(input.class),
    })
}

/// デッキの区画。カードIDの昇順の並びを、同じIDの枚数にまとめる。
fn deck_section(input: &SeatInput) -> DeckSection {
    assert!(
        input.deck.windows(2).all(|pair| pair[0] <= pair[1]),
        "the deck passed to Game::new is not sorted by card id"
    );
    let mut cards: Vec<Annotated<CardEntry>> = Vec::new();
    for &id in &input.deck {
        match cards.last_mut() {
            Some(entry) if entry.value.id == id => entry.value.count += 1,
            _ => cards.push(Annotated::new(CardEntry { id, count: 1 })),
        }
    }
    DeckSection {
        source: DeckSource::Observed,
        open: Annotations::empty(),
        deck: DeckBody {
            name: input.name.clone().map(Annotated::new),
            cards,
        },
        close: Annotations::empty(),
    }
}

/// `game` の盤面の、行動するプレイヤーから見たカード。
fn card_at(game: &Game, seat: Seat, which: ActionCard) -> CardId {
    match which {
        ActionCard::Hand(index) => game.player(seat).hand[index].card(),
        ActionCard::Enemy(index) => game.player(seat.other()).board[index].card,
        ActionCard::Ally(index) => game.player(seat).board[index].card,
    }
}

/// 盤面の終わり方の語。
pub fn result_value(phase: Phase) -> ResultValue {
    match phase {
        Phase::Over(Outcome::Win(Seat::First)) => ResultValue::FirstWins,
        Phase::Over(Outcome::Win(Seat::Second)) => ResultValue::SecondWins,
        Phase::Over(Outcome::Draw) => ResultValue::Draw,
        Phase::Mulligan(_) | Phase::Main(_) | Phase::Choosing(_) => ResultValue::Unfinished,
    }
}
