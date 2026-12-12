//! ツールバーと、ステータスバーの左に出す状態。

use cardsim_gui_parts::widgets::{labelled, tool_button};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, px};

use crate::input::RecordsInput;
use crate::screen::RecordsScreen;
use crate::{RecordsUi, ids};

/// ツールバーの高さ。画面の見本に揃える。
pub(super) const TOOLBAR_H: f32 = 44.;

/// ツールバー：記録を開く・.kamo を取り込む。
pub(super) fn toolbar(ui: RecordsUi, screen: &RecordsScreen, input: &RecordsInput) -> AnyElement {
    let palette = ui.palette;
    let open = input.open.clone();
    let import = input.import.clone();
    h_flex()
        .h(px(TOOLBAR_H))
        .flex_none()
        .w_full()
        .px(px(8.))
        .gap(px(4.))
        .items_center()
        .border_b_1()
        .border_color(palette.border)
        .bg(palette.toolbar)
        .child(tool_button(
            palette,
            ids::RECORDS_OPEN,
            "▶",
            Some(ui.labels.open_record()),
            screen.selected.is_some(),
            false,
            move |_, window, cx| open(&(), window, cx),
        ))
        .child(tool_button(
            palette,
            ids::RECORDS_IMPORT,
            "⇧",
            Some(ui.labels.import_kamo()),
            true,
            false,
            move |_, window, cx| import(&(), window, cx),
        ))
        .into_any_element()
}

/// ステータスバーの左：記録の件数と、条件が効いているときの絞り込んだ後の件数、直前に取り込んだ結果。
pub(super) fn status(
    ui: RecordsUi,
    count: String,
    filtered: Option<String>,
    import: Option<String>,
) -> AnyElement {
    h_flex()
        .size_full()
        .gap(px(16.))
        .items_center()
        .text_size(px(12.))
        .text_color(ui.palette.muted)
        .child(
            labelled(ids::RECORDS_COUNT, Role::Status, count.clone())
                .child(count)
                .test_support(),
        )
        .when_some(filtered, |bar, text| {
            bar.child(
                labelled(ids::RECORDS_FILTERED, Role::Status, text.clone())
                    .child(text)
                    .test_support(),
            )
        })
        .when_some(import, |bar, text| {
            bar.child(
                labelled(ids::RECORDS_IMPORTED, Role::Status, text.clone())
                    .child(text)
                    .test_support(),
            )
        })
        .into_any_element()
}
