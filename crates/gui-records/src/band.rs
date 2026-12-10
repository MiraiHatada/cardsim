//! 記録の画面の帯。一覧を読めない・記録を開けない・取り込みに失敗した、の3つで同じ部品を使う。

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use cardsim_gui_parts::widgets::labelled;

use crate::input::RecordsInput;
use crate::{RecordsUi, ids};

/// 帯。`id` は帯ごとに別の要素ID（一覧を読めない帯と、操作の誤りの帯が同時に出ることがある）。
/// `closable` が偽なら閉じるボタンを出さない。`retry` なら「もう一度読む」を出す。
pub(super) fn band(
    ui: RecordsUi,
    id: &'static str,
    lines: &[String],
    closable: bool,
    retry: bool,
    input: &RecordsInput,
) -> AnyElement {
    let palette = ui.palette;
    let text = lines.join(" / ");
    let close = input.close_band.clone();
    let reload = input.retry.clone();
    labelled(id, Role::Status, text)
        .w_full()
        .flex_none()
        .px(px(10.))
        .py(px(6.))
        .flex()
        .items_start()
        .gap(px(8.))
        .border_b_1()
        .border_color(palette.border)
        .bg(palette.panel2)
        .text_size(px(12.))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .children(lines.iter().cloned().map(|line| {
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(palette.notice)
                        .child(line)
                })),
        )
        .when(retry, |band| {
            band.child(
                labelled(ids::RECORDS_RETRY, Role::Button, ui.labels.records_reload())
                    .h(px(20.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(palette.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .on_click(move |_: &gpui_kit::ClickEvent, window, cx| {
                        reload(&(), window, cx);
                    })
                    .child(ui.labels.records_reload())
                    .test_support(),
            )
        })
        .when(closable, |band| {
            band.child(
                labelled(
                    ids::RECORDS_BAND_CLOSE,
                    Role::Button,
                    ui.labels.band_close(),
                )
                .h(px(20.))
                .px(px(6.))
                .flex()
                .items_center()
                .rounded(px(3.))
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .on_click(move |_: &gpui_kit::ClickEvent, window, cx| {
                    close(&(), window, cx);
                })
                .child("×")
                .test_support(),
            )
        })
        .test_support()
        .into_any_element()
}
