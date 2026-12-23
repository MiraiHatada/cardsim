//! 記録の一覧の列。並び・見出し・幅・安定した名前をここに置く。
//!
//! 列の並びは [`Column::ALL`] が正。`DataTable` の列は添え字で扱うので、添え字から列を引くのは [`Column::at`] だけにする。

use std::collections::BTreeMap;

use cardsim_app::{Labels, Notice, Seat};
use gpui_kit::{App, Context, Pixels};

use crate::screen::RecordRow;
use crate::view::{Band, BandLine, RecordsView};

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

    /// 設定に保存した幅のうち、列に当てられるもの。
    ///
    /// 知らない名前、下限より小さい幅、上限より大きい幅、有限でない幅（`NaN`・無限大）は捨てる。
    /// 捨てた列は既定の幅で出る。
    pub(crate) fn applied_widths(saved: &BTreeMap<String, f32>) -> BTreeMap<&'static str, f32> {
        let mut widths = BTreeMap::new();
        for (name, &width) in saved {
            let Some(column) = Self::ALL.iter().find(|column| column.key() == name) else {
                continue;
            };
            if !width.is_finite() || width < column.min_width() || width > Self::MAX_WIDTH {
                continue;
            }
            widths.insert(column.key(), width);
        }
        widths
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
            Self::Name => &row.name.text,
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

impl RecordsView {
    /// 列の安定した名前と、今の幅（並びの順）。
    pub fn columns(&self, cx: &App) -> Vec<(&'static str, f32)> {
        let table = self.table.read(cx);
        Column::ALL
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let width = table
                    .col_width(index)
                    .map_or_else(|| column.width(), gpui_kit::Pixels::as_f32);
                (column.key(), width)
            })
            .collect()
    }

    /// 列の幅のうち、既定と違う列だけを設定に保存する。
    ///
    /// 表は境目を引き終えたときと、ダブルクリックで合わせたときに知らせる。引いている途中には知らせない。
    pub(super) fn save_column_widths(&mut self, widths: &[Pixels], cx: &mut Context<Self>) {
        let widths = table_widths(widths);
        self.apply_widths(Column::applied_widths(&widths), cx);
        self.write_column_widths(non_default_widths(widths), cx);
        self.changed_screen(cx);
    }

    /// 全部の列の幅を既定に戻し、設定から列の幅の行を消す。
    pub(crate) fn reset_column_widths(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            table.delegate_mut().clear_widths();
            table.refresh(cx);
            cx.notify();
        });
        self.write_column_widths(BTreeMap::new(), cx);
        self.changed_screen(cx);
    }

    /// 表のデリゲートに、列に当てる幅を持たせる。列は作り直さないので、今の幅は変わらない。
    fn apply_widths(&mut self, widths: BTreeMap<&'static str, f32>, cx: &mut Context<Self>) {
        self.table
            .update(cx, |table, _| table.delegate_mut().set_widths(widths));
    }

    /// 列の幅を設定に保存する。保存できなければ帯に理由を出す。
    fn write_column_widths(&mut self, widths: BTreeMap<String, f32>, cx: &mut Context<Self>) {
        let saved = self
            .settings
            .update(cx, |settings, cx| settings.set_column_widths(widths, cx));
        if let Err(error) = saved {
            let notice = Notice::SettingsSaveFailed { error };
            self.band = Some(Band {
                lines: vec![BandLine::new(self.labels.notice(&notice), "")],
            });
        }
    }
}

/// 表が知らせた列の幅（`Column::ALL` の順）を、列の安定した名前から幅への表にする。
fn table_widths(widths: &[Pixels]) -> BTreeMap<String, f32> {
    Column::ALL
        .iter()
        .zip(widths)
        .map(|(column, width)| (column.key().to_string(), width.as_f32()))
        .collect()
}

/// 列の幅のうち、既定の幅と違う列だけを残す。
///
/// 設定には画素の整数に丸めて書くので、丸めて同じになる幅は既定と同じとみなす。
/// 全部の列が既定なら空の表を返し、`Settings::to_table` は `[records.columns]` の表を書かない。
fn non_default_widths(widths: BTreeMap<String, f32>) -> BTreeMap<String, f32> {
    widths
        .into_iter()
        .filter(|(name, width)| {
            Column::ALL
                .iter()
                .find(|column| column.key() == name.as_str())
                .is_some_and(|column| width.round() != column.width().round())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 既定の幅と、画素の整数に丸めると既定と同じになる幅は残さない。
    #[test]
    fn the_default_widths_are_not_saved() {
        let widths = BTreeMap::from([
            ("time".to_string(), 124.),
            ("name".to_string(), 160.4),
            ("kind".to_string(), 90.6),
            ("tags".to_string(), 210.),
        ]);
        assert_eq!(
            non_default_widths(widths),
            BTreeMap::from([("kind".to_string(), 90.6), ("tags".to_string(), 210.)])
        );
    }
}
