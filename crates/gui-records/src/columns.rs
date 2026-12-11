//! 記録の一覧の列。並び・見出し・幅・安定した名前をここに置く。
//!
//! 列の並びは [`Column::ALL`] が正。`DataTable` の列は添え字で扱うので、添え字から列を引くのは [`Column::at`] だけにする。

use cardsim_app::{Labels, Seat};

use crate::screen::RecordRow;

/// 一覧の列。左からこの順に並べる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Time,
    Name,
    Kind,
    SelfSeat,
    FirstPlayer,
    FirstClass,
    FirstDeck,
    SecondPlayer,
    SecondClass,
    SecondDeck,
    Result,
    Tags,
}

impl Column {
    /// 左からの並び。
    pub(crate) const ALL: [Self; 12] = [
        Self::Time,
        Self::Name,
        Self::Kind,
        Self::SelfSeat,
        Self::FirstPlayer,
        Self::FirstClass,
        Self::FirstDeck,
        Self::SecondPlayer,
        Self::SecondClass,
        Self::SecondDeck,
        Self::Result,
        Self::Tags,
    ];

    /// 幅の上限。どの列も同じ。
    pub(crate) const MAX_WIDTH: f32 = 400.;

    /// 添え字の列。範囲の外なら `None`。
    pub(crate) fn at(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// 保存に使う安定した英語の名前。
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Time => "time",
            Self::Name => "name",
            Self::Kind => "kind",
            Self::SelfSeat => "self",
            Self::FirstPlayer => "first_player",
            Self::FirstClass => "first_class",
            Self::FirstDeck => "first_deck",
            Self::SecondPlayer => "second_player",
            Self::SecondClass => "second_class",
            Self::SecondDeck => "second_deck",
            Self::Result => "result",
            Self::Tags => "tags",
        }
    }

    /// 見出しの文字。
    pub(crate) fn heading(self, labels: Labels) -> &'static str {
        match self {
            Self::Time => labels.column_time(),
            Self::Name => labels.column_name(),
            Self::Kind => labels.column_kind(),
            Self::SelfSeat => labels.column_self(),
            Self::FirstPlayer => labels.seat(Seat::First),
            Self::FirstClass | Self::SecondClass => labels.column_class(),
            Self::FirstDeck | Self::SecondDeck => labels.column_deck(),
            Self::SecondPlayer => labels.seat(Seat::Second),
            Self::Result => labels.column_result(),
            Self::Tags => labels.column_tags(),
        }
    }

    /// 初めの幅。左右の余白6ずつを含む。
    pub(crate) fn width(self) -> f32 {
        match self {
            Self::Time => 124.,
            Self::Name => 160.,
            Self::Kind => 90.,
            Self::SelfSeat => 36.,
            Self::FirstPlayer | Self::SecondPlayer => 80.,
            Self::FirstClass | Self::SecondClass => 78.,
            Self::FirstDeck | Self::SecondDeck => 90.,
            Self::Result => 76.,
            Self::Tags => 100.,
        }
    }

    /// ドラッグで縮められる下限。左右の余白6ずつを含む。
    pub(crate) fn min_width(self) -> f32 {
        match self {
            Self::SelfSeat => 36.,
            _ => 48.,
        }
    }

    /// 左に固定する列か。
    pub(crate) fn fixed(self) -> bool {
        matches!(self, Self::Time | Self::Name)
    }

    /// 席の地の色を敷く列なら、その席。
    pub(crate) fn seat(self) -> Option<Seat> {
        match self {
            Self::FirstPlayer | Self::FirstClass | Self::FirstDeck => Some(Seat::First),
            Self::SecondPlayer | Self::SecondClass | Self::SecondDeck => Some(Seat::Second),
            _ => None,
        }
    }

    /// この列の升に出す、行の文字。
    pub(crate) fn text(self, row: &RecordRow) -> &str {
        match self {
            Self::Time => &row.time.text,
            Self::Name => &row.name,
            Self::Kind => &row.kind,
            Self::SelfSeat => &row.own.text,
            Self::FirstPlayer => &row.seats[0].player.text,
            Self::FirstClass => &row.seats[0].class.text,
            Self::FirstDeck => &row.seats[0].deck.text,
            Self::SecondPlayer => &row.seats[1].player.text,
            Self::SecondClass => &row.seats[1].class.text,
            Self::SecondDeck => &row.seats[1].deck.text,
            Self::Result => &row.outcome,
            Self::Tags => &row.tags,
        }
    }
}
