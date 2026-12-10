//! 記録の一覧。列の見出しの行と、`uniform_list` で描く行。

use std::rc::Rc;

use cardsim_app::{RecordCell, Seat};
use cardsim_gui_parts::widgets::labelled;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Div, IntoElement, ParentElement, Role, TestSupportExt as _,
    UniformListScrollHandle, div, px, uniform_list,
};

use crate::input::RecordsInput;
use crate::screen::{RecordRow, RecordsScreen};
use crate::{RecordsUi, ids};

/// 一覧の行の高さ。`uniform_list` はこの高さで全部の行を並べる。
const ROW_H: f32 = 26.;
/// 一覧の左右の余白。
const PAD: f32 = 10.;
/// 列と列の間。
const GAP: f32 = 6.;
/// 中身の長さが決まっている列の幅。名前・デッキ・タグの列は、残りの幅を同じずつ分ける。
const TIME_W: f32 = 118.;
const KIND_W: f32 = 84.;
const SELF_W: f32 = 30.;
const CLASS_W: f32 = 72.;
const OUTCOME_W: f32 = 70.;
/// 一覧の欄。見出しの行はスクロールしない。
pub(super) fn panel(
    ui: RecordsUi,
    screen: &Rc<RecordsScreen>,
    input: &RecordsInput,
    scroll: &UniformListScrollHandle,
) -> AnyElement {
    let palette = ui.palette;
    let header = header(ui);
    let body = if screen.rows.is_empty() {
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(PAD))
            .py(px(8.))
            // 読めなかったときは帯が理由を出す。記録が無いとは言わない。
            .when(screen.empty, |body| {
                body.child(
                    labelled(ids::RECORDS_EMPTY, Role::Label, ui.labels.records_empty())
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child(ui.labels.records_empty())
                        .test_support(),
                )
            })
            .into_any_element()
    } else {
        let rows = Rc::clone(screen);
        let selected = screen.selected;
        let select = input.select.clone();
        uniform_list(ids::RECORDS_LIST, rows.rows.len(), move |range, _, _| {
            let rows = rows.clone();
            let select = select.clone();
            range
                .map(|index| {
                    row(
                        ui,
                        &rows.rows[index],
                        index,
                        selected == Some(index),
                        &select,
                    )
                })
                .collect::<Vec<_>>()
        })
        .flex_1()
        .min_h_0()
        .w_full()
        .track_scroll(scroll)
        .into_any_element()
    };
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(header)
        .child(body)
        .into_any_element()
}

/// 列の見出しの行。
fn header(ui: RecordsUi) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    h_flex()
        .id(ids::RECORDS_HEADER)
        .h(px(ROW_H))
        .flex_none()
        .w_full()
        .px(px(PAD - GAP / 2.))
        .items_center()
        .border_b_1()
        .border_color(palette.border)
        .bg(palette.panel2)
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(fixed(TIME_W, labels.column_time()))
        .child(fixed(KIND_W, labels.column_kind()))
        .child(fixed(SELF_W, labels.column_self()))
        .children(
            [
                (Seat::First, palette.seat_first),
                (Seat::Second, palette.seat_second),
            ]
            .into_iter()
            .flat_map(|(seat, back)| {
                [
                    shared(labels.seat(seat)),
                    fixed(CLASS_W, labels.column_class()),
                    shared(labels.column_deck()),
                ]
                .map(|column| column.bg(back))
            }),
        )
        .child(fixed(OUTCOME_W, labels.column_result()))
        .child(shared(labels.column_tags()))
        .into_any_element()
}

/// 一覧の1行。1回のクリックは選ぶだけで、ダブルクリックは選んでから開く。
fn row(
    ui: RecordsUi,
    row: &RecordRow,
    index: usize,
    selected: bool,
    select: &cardsim_gui_parts::widgets::Handler<(usize, bool)>,
) -> AnyElement {
    let palette = ui.palette;
    let outcome_color = match row.self_won {
        Some(true) => palette.life,
        Some(false) => palette.down,
        None => palette.text,
    };
    let color = |cell: &RecordCell| {
        if cell.muted {
            palette.muted
        } else {
            palette.text
        }
    };
    let seats = row
        .seats
        .iter()
        .zip([palette.seat_first, palette.seat_second])
        .flat_map(|(seat, back)| {
            [
                shared(&seat.player.text).text_color(color(&seat.player)),
                fixed(CLASS_W, &seat.class.text).text_color(color(&seat.class)),
                shared(&seat.deck.text).text_color(color(&seat.deck)),
            ]
            .map(|column| column.bg(back))
        });
    let select = select.clone();
    labelled(ids::row(index), Role::ListItem, row.text.clone())
        .h(px(ROW_H))
        .flex_none()
        .w_full()
        .px(px(PAD - GAP / 2.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(palette.border)
        .cursor_pointer()
        .when(selected, |element| element.bg(palette.selected))
        .when(!selected, |element| {
            element.hover(|style| style.bg(palette.hover))
        })
        .aria_selected(selected)
        .on_click(move |event: &gpui_kit::ClickEvent, window, cx| {
            let double = matches!(
                event,
                gpui_kit::ClickEvent::Mouse(mouse) if mouse.up.click_count > 1
            );
            select(&(index, double), window, cx);
        })
        .child(fixed(TIME_W, &row.time.text).text_color(color(&row.time)))
        .child(fixed(KIND_W, &row.kind))
        .child(fixed(SELF_W, &row.own.text).text_color(color(&row.own)))
        .children(seats)
        .child(fixed(OUTCOME_W, &row.outcome).text_color(outcome_color))
        .child(shared(&row.tags).text_color(palette.muted))
        .test_support()
        .into_any_element()
}

/// 幅の決まった列の欄。見出しと行で同じものを使い、列をそろえる。
fn fixed(width: f32, text: &str) -> Div {
    column(text).w(px(width + GAP)).flex_none()
}

/// 残りの幅を分ける列の欄。狭いウィンドウでは縮み、文字を切り詰める。
fn shared(text: &str) -> Div {
    column(text).flex_1().min_w_0()
}

/// 列の間は欄の内側の余白で空ける。地の色が、隣の欄とも上下の行とも切れずにつながる。
fn column(text: &str) -> Div {
    div().h_full().px(px(GAP / 2.)).flex().items_center().child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text.to_string()),
    )
}
