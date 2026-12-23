//! 記録の一覧の表。`DataTable` のデリゲート。
//!
//! 列の並びと幅は [`Column`] が持ち、ここは見出しと升を描き、文字に合わせた列の幅を測る。
//! 列に当てる幅は設定に保存したものから始め、引いた後は表が知らせる幅を持つ。
//! 表の状態は `RecordsView` が1つ持ち、表示データが変わったらデリゲートの表示データだけを入れ替える。
//! `TableState::refresh` は列を作り直して引いた幅を戻すので、行が変わっただけでは呼ばない。

use std::collections::BTreeMap;
use std::rc::Rc;

use cardsim_app::{Labels, Seat};
use cardsim_gui_parts::palette::{self, Palette};
use cardsim_gui_parts::widgets::labelled;
use gpui_kit::component::table::{Column as TableColumn, TableDelegate, TableState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ClickEvent, Div, Edges, IntoElement, ParentElement, Pixels, Role, SharedString, Stateful,
    TestSupportExt as _, Window, div, px, rems,
};

use crate::columns::Column;
use crate::ids;
use crate::screen::{RecordRow, RecordsScreen};

/// 升の左右の余白。列の幅はこれを両側に含む。
pub(crate) const CELL_PAD: f32 = 6.;
/// 表が空のときの文言の、上の余白。
const EMPTY_TOP: f32 = 4.;
/// 表が見出しの右に空ける、並べ替えの印の幅。並べ替えは使わないので、見出しの地で埋める。
const SORT_GAP: f32 = 4.;
/// 升の文字の大きさ。見本に揃える。
pub(crate) const CELL_TEXT: f32 = 12.;
/// 行の高さ。`DataTable` の `Size::XSmall` に揃える。
pub(crate) const ROW_H: f32 = 26.;

/// 一覧の表のデリゲート。表示データと、列に当てる幅を持つ。
pub(crate) struct RecordsTable {
    screen: Rc<RecordsScreen>,
    /// 列の安定した名前から、当てる幅へ。無い列は [`Column::width`]。
    widths: BTreeMap<&'static str, f32>,
    /// 修飾キーつきのクリックを画面へ送る。表は範囲の選択も足し引きもできない。
    press: Option<RowClickHandler>,
}

/// 修飾キーつきの行のクリックの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowClick {
    /// Ctrl＋クリック。1件ずつ足し引きする。
    Toggle,
    /// Shift＋クリック。起点からの範囲を選ぶ。
    Range,
}

/// 行のクリックを画面の操作へ渡す関数。
/// 行の番号、クリックの種類、2回目のクリックか。
pub(crate) type RowClickHandler = Rc<dyn Fn(usize, RowClick, bool, &mut Window, &mut App)>;

impl RecordsTable {
    pub(crate) fn new(
        screen: Rc<RecordsScreen>,
        widths: BTreeMap<&'static str, f32>,
        press: RowClickHandler,
    ) -> Self {
        Self {
            screen,
            widths,
            press: Some(press),
        }
    }

    /// 表示データを入れ替える。列は作り直さないので、引いた幅はそのまま残る。
    pub(crate) fn set_screen(&mut self, screen: Rc<RecordsScreen>) {
        self.screen = screen;
    }

    /// 列に当てる幅を置き換える。列は作り直さないので、今の幅は変わらない。
    pub(crate) fn set_widths(&mut self, widths: BTreeMap<&'static str, f32>) {
        self.widths = widths;
    }

    /// 列に当てる幅を全部捨てる。呼んだ側が `TableState::refresh` で列を作り直す。
    pub(crate) fn clear_widths(&mut self) {
        self.widths.clear();
    }

    /// この列に当てる幅。
    fn width(&self, column: Column) -> f32 {
        self.widths
            .get(column.key())
            .copied()
            .unwrap_or_else(|| column.width())
    }

    fn row(&self, row_ix: usize) -> Option<&RecordRow> {
        self.screen.rows.get(row_ix)
    }
}

/// [`Column`] から `DataTable` の列を作る。`width` はこの列に当てる幅。
fn table_column(column: Column, labels: Labels, width: f32) -> TableColumn {
    let table_column = TableColumn::new(column.key(), column.heading(labels))
        .width(px(width))
        .min_width(px(column.min_width()))
        .max_width(px(Column::MAX_WIDTH))
        .resizable(true)
        .movable(false)
        .selectable(false)
        // 升の地を隣の列と切れずに敷くため、余白は升の中で取る（`CELL_PAD`）。
        .paddings(Edges::all(px(0.)));
    if column.fixed() {
        table_column.fixed_left()
    } else {
        table_column
    }
}

impl TableDelegate for RecordsTable {
    fn columns_count(&self, _cx: &App) -> usize {
        Column::ALL.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.screen.rows.len()
    }

    fn column(&self, col_ix: usize, _cx: &App) -> TableColumn {
        let column = Column::at(col_ix).expect("BUG: invalid column index");
        table_column(column, self.screen.labels, self.width(column))
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let palette = palette::current(cx);
        let Some(column) = Column::at(col_ix) else {
            return div();
        };
        div()
            .h_full()
            .flex_1()
            .min_w_0()
            .mr(px(-SORT_GAP))
            .flex()
            .items_center()
            .when_some(column.seat(), |header, seat| {
                header.bg(seat_color(palette, seat))
            })
            .child(
                div()
                    .h_full()
                    .w_full()
                    .flex()
                    .items_center()
                    .px(px(CELL_PAD))
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(CELL_TEXT))
                            .child(column.heading(self.screen.labels).to_string()),
                    ),
            )
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let mut row = div().id(ids::row(row_ix));
        // 表の部品は選択を1行しか持たないので、画面が選んだ各行の地をここで塗る。
        if self.screen.selected_rows.contains(&row_ix) {
            row = row.bg(palette::current(cx).selected);
        }
        if let Some(press) = self.press.clone() {
            row = row.on_click(move |event: &ClickEvent, window, cx| {
                let modifiers = event.modifiers();
                let click = if modifiers.shift {
                    RowClick::Range
                } else if modifiers.secondary(cx) || modifiers.control {
                    RowClick::Toggle
                } else {
                    return;
                };
                press(row_ix, click, event.click_count() == 2, window, cx);
            });
        }
        row
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let palette = palette::current(cx);
        let Some(column) = Column::at(col_ix) else {
            return div().into_any_element();
        };
        let Some(row) = self.row(row_ix) else {
            return div().into_any_element();
        };
        div()
            .h_full()
            .w_full()
            .flex()
            .items_center()
            .when_some(column.seat(), |cell, seat| {
                cell.bg(seat_color(palette, seat))
            })
            .child(
                div()
                    .h_full()
                    .w_full()
                    .flex()
                    .items_center()
                    .px(px(CELL_PAD))
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(CELL_TEXT))
                            .text_color(text_color(column, row, palette))
                            .child(column.text(row).to_string()),
                    ),
            )
            .into_any_element()
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _cx: &App) -> Option<SharedString> {
        Some(Column::at(col_ix)?.text(self.row(row_ix)?).into())
    }

    fn row_label(&self, row_ix: usize, _cx: &App) -> Option<SharedString> {
        Some(self.row(row_ix)?.text.clone().into())
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let palette = palette::current(cx);
        if self.screen.empty {
            labelled(
                ids::RECORDS_EMPTY,
                Role::Label,
                self.screen.labels.records_empty(),
            )
            .flex_none()
            .px(px(CELL_PAD))
            .pt(px(EMPTY_TOP))
            .text_size(px(CELL_TEXT))
            .text_color(palette.muted)
            .child(self.screen.labels.records_empty())
            .test_support()
            .into_any_element()
        } else if self.screen.no_matches {
            labelled(
                ids::RECORDS_NO_MATCHES,
                Role::Label,
                self.screen.labels.record_filter_no_matches(),
            )
            .flex_none()
            .px(px(CELL_PAD))
            .pt(px(EMPTY_TOP))
            .text_size(px(CELL_TEXT))
            .text_color(palette.muted)
            .child(self.screen.labels.record_filter_no_matches())
            .test_support()
            .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    /// 見出しと全部の行のうち、一番長い文字が切れずに収まる幅。
    ///
    /// 列の余白（`Column::paddings`）は0なので、升の中で空ける左右の余白をここで文字の幅に足す。
    fn fit_column(
        &mut self,
        col_ix: usize,
        window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        let column = Column::at(col_ix)?;
        let mut widest = text_width(column.heading(self.screen.labels), window);
        for row in &self.screen.rows {
            widest = widest.max(text_width(column.text(row), window));
        }
        Some(widest + px(CELL_PAD * 2.))
    }
}

/// 席の地の色。
pub(crate) fn seat_color(palette: &'static Palette, seat: Seat) -> gpui_kit::Rgba {
    match seat {
        Seat::First => palette.seat_first,
        Seat::Second => palette.seat_second,
    }
}

/// 升の文字の色。文字は [`Column::text`] が持つ。
pub(crate) fn text_color(
    column: Column,
    row: &RecordRow,
    palette: &'static Palette,
) -> gpui_kit::Rgba {
    let [first, second] = &row.seats;
    let cell = match column {
        Column::Time => &row.time,
        Column::Name => &row.name,
        Column::SelfSeat => &row.own,
        Column::FirstPlayer => &first.player,
        Column::FirstClass => &first.class,
        Column::FirstDeck => &first.deck,
        Column::SecondPlayer => &second.player,
        Column::SecondClass => &second.class,
        Column::SecondDeck => &second.deck,
        Column::Kind => return palette.text,
        Column::Result => {
            return match row.self_won {
                Some(true) => palette.life,
                Some(false) => palette.down,
                None => palette.text,
            };
        }
        Column::Tags => return palette.muted,
    };
    if cell.muted {
        palette.muted
    } else {
        palette.text
    }
}

/// 升と同じ字の形と大きさで、`text` を1行に組んだ幅。
fn text_width(text: &str, window: &Window) -> Pixels {
    let mut style = window.text_style();
    style.font_size = rems(CELL_TEXT / 16.).into();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let run = style.to_run(text.len());
    window
        .text_system()
        .layout_line(text, font_size, &[run], None)
        .width
}

#[cfg(test)]
mod tests {
    use cardsim_app::{RecordCell, RecordId};

    use super::*;
    use crate::screen::RecordSeatCells;

    fn cell(text: &str, muted: bool) -> RecordCell {
        RecordCell {
            text: text.to_string(),
            muted,
        }
    }

    /// 名前の欄の色は、名前の欄の `muted` だけで決まる。ほかの欄は逆の値にしておく。
    #[test]
    fn the_name_is_drawn_in_the_muted_color_only_when_its_cell_is_muted() {
        let palette = &palette::DARK;
        for (muted, expected) in [(true, palette.muted), (false, palette.text)] {
            let other = cell("", !muted);
            let seat = RecordSeatCells {
                player: other.clone(),
                class: other.clone(),
                deck: other.clone(),
            };
            let row = RecordRow {
                id: RecordId::new(1),
                time: other.clone(),
                name: cell("無題", muted),
                kind: String::new(),
                own: other,
                seats: [seat.clone(), seat],
                outcome: String::new(),
                self_won: None,
                tags: String::new(),
                text: String::new(),
            };
            assert_eq!(text_color(Column::Name, &row, palette), expected);
        }
    }
}
