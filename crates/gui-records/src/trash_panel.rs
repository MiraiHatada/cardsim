//! ごみ箱のダイアログの見た目。`gui-parts` の `widgets::Modal` に、一覧と同じ列の表と操作を入れる。
//!
//! 表の行は1件だけ選べる。行を押すと選び、下のボタンで戻す・完全に削除する・空にする。

use cardsim_app::Labels;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Handler, MODAL_FRAME, Modal, ModalButton, labelled};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FocusHandle, IntoElement, ParentElement, Role, TestSupportExt as _, div, px,
};

use crate::columns::Column;
use crate::screen::TrashPanel;
use crate::table::{CELL_PAD, CELL_TEXT, ROW_H, seat_color, text_color};
use crate::{BandLine, RecordsUi, ids};
use cardsim_gui_parts::widgets::on;

/// ダイアログの中身の、左右の余白。箱の幅を決めるときにも使う。
const BODY_PAD: f32 = 10.;

/// ごみ箱のダイアログへ渡す入力。
#[derive(Clone)]
pub(super) struct TrashInput {
    /// 行を選ぶ（行の番号）。
    pub select: Handler<usize>,
    /// 選んだ記録をごみ箱から戻す。
    pub restore: Handler<()>,
    /// 選んだ記録を完全に削除するかを聞く。
    pub delete: Handler<()>,
    /// ごみ箱を空にするかを聞く。
    pub empty: Handler<()>,
    /// ダイアログを閉じる。
    pub close: Handler<()>,
}

/// ごみ箱のダイアログ。
pub(super) fn dialog(
    ui: RecordsUi,
    trash: &TrashPanel,
    input: &TrashInput,
    focus: &FocusHandle,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let selected = trash.selected.is_some();
    let buttons = vec![
        ModalButton::new(
            ids::RECORDS_TRASH_RESTORE,
            labels.trash_restore(),
            on(&input.restore, ()),
        )
        .enabled(selected),
        ModalButton::new(
            ids::RECORDS_TRASH_DELETE,
            labels.trash_delete(),
            on(&input.delete, ()),
        )
        .danger()
        .enabled(selected),
        ModalButton::new(
            ids::RECORDS_TRASH_EMPTY,
            labels.trash_empty(),
            on(&input.empty, ()),
        )
        .danger()
        .enabled(!trash.empty && trash.read_error.is_none()),
        ModalButton::new(
            ids::RECORDS_TRASH_DONE,
            labels.trash_close(),
            on(&input.close, ()),
        )
        .far(),
    ];
    let body = table(ui, trash, input);
    let width = table_width() + BODY_PAD * 2. + MODAL_FRAME * 2.;
    Modal {
        palette,
        id: ids::RECORDS_TRASH_DIALOG,
        title: trash.title.clone().into(),
        width,
        focus: focus.clone(),
        close_label: labels.trash_close().into(),
        close: on(&input.close, ()),
        body,
        buttons,
    }
    .into_any_element()
}

/// 一覧と同じ列を並べた表の幅。ダイアログの箱の幅は、これに中身の左右の余白と枠を足したもの。
fn table_width() -> f32 {
    Column::ALL.iter().map(|column| column.width()).sum()
}

/// ダイアログの中身。誤りと、一覧と同じ列の表。
fn table(ui: RecordsUi, trash: &TrashPanel, input: &TrashInput) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let total = table_width();
    let mut body = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px(px(BODY_PAD))
        .py(px(8.));
    let errors = error_lines(trash, labels);
    if !errors.is_empty() {
        body = body.child(errors_band(ui, &errors));
    }
    if trash.empty {
        body = body.child(
            labelled(
                ids::RECORDS_TRASH_EMPTY_LIST,
                Role::Label,
                labels.trash_empty_list(),
            )
            .px(px(CELL_PAD))
            .text_size(px(CELL_TEXT))
            .text_color(palette.muted)
            .child(labels.trash_empty_list())
            .test_support(),
        );
    }
    let header = h_flex()
        .id(ids::RECORDS_TRASH_HEAD)
        .role(Role::Row)
        .aria_row_index(0)
        .flex_none()
        .h(px(ROW_H))
        .w(px(total))
        .border_b_1()
        .border_color(palette.border)
        .children(Column::ALL.iter().map(|column| {
            let mut cell = div()
                .w(px(column.width()))
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .px(px(CELL_PAD))
                .text_size(px(CELL_TEXT))
                .text_color(palette.muted);
            if let Some(seat) = column.seat() {
                cell = cell.bg(seat_color(palette, seat));
            }
            cell.child(column.heading(labels).to_string())
        }))
        .test_support();
    let rows: Vec<AnyElement> = trash
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let select = input.select.clone();
            let cells = Column::ALL.iter().map(|column| {
                let mut cell = div()
                    .w(px(column.width()))
                    .flex_none()
                    .overflow_hidden()
                    .px(px(CELL_PAD))
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(CELL_TEXT))
                    .text_color(text_color(*column, row, palette));
                if let Some(seat) = column.seat() {
                    cell = cell.bg(seat_color(palette, seat));
                }
                cell.child(column.text(row).to_string())
            });
            labelled(ids::trash_row(index), Role::Row, row.text.clone())
                .aria_selected(trash.selected == Some(index))
                .flex_none()
                .h(px(ROW_H))
                .w(px(total))
                .flex()
                .items_center()
                .when(trash.selected == Some(index), |row| {
                    row.bg(palette.selected)
                })
                .hover(|style| style.bg(palette.hover))
                .on_click(move |_, window, cx| select(&index, window, cx))
                .children(cells)
                .test_support()
                .into_any_element()
        })
        .collect();
    body.child(
        div()
            .id(ids::RECORDS_TRASH_TABLE)
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_x_scroll()
            // 縦のホイールで表が横にも流れないよう、軸を分ける。
            .map(|mut table| {
                table.style().restrict_scroll_to_axis = Some(true);
                table
            })
            // 見出しは縦には流さず、行だけを縦にスクロールする。横は見出しと行を一緒に流す。
            .child(header)
            .child(
                div()
                    .id(ids::RECORDS_TRASH_ROWS)
                    .w(px(total))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(v_flex().w(px(total)).children(rows))
                    .test_support(),
            )
            .test_support(),
    )
    .into_any_element()
}

/// ダイアログに出す誤りの行。ごみ箱を読めなかった理由と、戻す・消す・空にするのに失敗した理由。
fn error_lines(trash: &TrashPanel, labels: Labels) -> Vec<BandLine> {
    let mut lines = Vec::new();
    if let Some(error) = &trash.read_error {
        lines.push(BandLine::new(labels.trash_unreadable(), error));
    }
    if let Some(band) = &trash.band {
        lines.extend(band.lines.iter().cloned());
    }
    lines
}

/// 誤りの行をまとめた帯。画面の誤りの帯と同じ、薄い赤の地と赤い線。
///
/// 誤りの帯を指せるように、行を入れた箱に `RECORDS_TRASH_BAND` を付ける。行は複数ある場合もある。
fn errors_band(ui: RecordsUi, lines: &[BandLine]) -> AnyElement {
    let palette = ui.palette;
    let texts = crate::view::line_texts(lines, ui.labels);
    labelled(
        ids::RECORDS_TRASH_BAND,
        Role::Status,
        ui.labels.band_text(&texts),
    )
    .flex_none()
    .w_full()
    .flex()
    .flex_col()
    .gap(px(4.))
    .children(lines.iter().map(|line| {
        let text = ui.labels.band_line(&line.what, &line.why);
        error_line(palette, text)
    }))
    .test_support()
    .into_any_element()
}

/// 誤りの1行。
fn error_line(palette: &'static Palette, text: String) -> AnyElement {
    div()
        .flex_none()
        .w_full()
        .pl(px(10.))
        .pr(px(6.))
        .py(px(5.))
        .border_1()
        .border_color(palette.error_line)
        .bg(palette.error_background)
        .text_size(px(12.))
        .child(text)
        .into_any_element()
}
