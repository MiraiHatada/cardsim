//! 選んだ記録の詳細。

use cardsim_gui_parts::widgets::{labelled, pane_heading};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::screen::RecordsScreen;
use crate::{RecordsUi, ids};

/// 詳細の欄の幅。画面の見本に揃える。
const WIDTH: f32 = 420.;

/// 詳細：日時・種類・環境・席ごと・結果・ターン数と手数・分岐・タグ・メモ。
pub(super) fn panel(ui: RecordsUi, screen: &RecordsScreen) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let body = match &screen.summary {
        Some(lines) => div()
            .flex()
            .flex_col()
            .children(lines.iter().enumerate().map(|(index, (heading, value))| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .py(px(4.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(palette.muted)
                            .child(heading.clone()),
                    )
                    .child(
                        labelled(ids::summary_line(index), Role::Label, value.clone())
                            .text_size(px(13.))
                            .child(value.clone())
                            .test_support(),
                    )
            }))
            .into_any_element(),
        None => labelled(ids::RECORDS_CHOOSE, Role::Label, labels.record_choose())
            .py(px(6.))
            .text_size(px(12.))
            .text_color(palette.muted)
            .child(labels.record_choose())
            .test_support()
            .into_any_element(),
    };
    div()
        .w(px(WIDTH))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .child(
            div()
                .flex_none()
                .px(px(10.))
                .py(px(6.))
                .border_b_1()
                .border_color(palette.border)
                .child(pane_heading(palette, labels.record_summary_heading())),
        )
        .child(
            v_flex()
                .id(ids::RECORDS_SUMMARY)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(10.))
                .py(px(6.))
                .child(body),
        )
        .into_any_element()
}
