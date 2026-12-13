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

/// ツールバー：記録を開く・.kamo を取り込む・ごみ箱へ・書き出す。
pub(super) fn toolbar(ui: RecordsUi, screen: &RecordsScreen, input: &RecordsInput) -> AnyElement {
    let palette = ui.palette;
    // ごみ箱のダイアログを開いている間は、後ろの一覧を変えるボタンを押せなくする。
    let blocked = screen.trash.is_some();
    let open = input.open.clone();
    let import = input.import.clone();
    let trash = input.trash.clone();
    let export = input.export.clone();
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
            screen.can_open && !blocked,
            false,
            move |_, window, cx| open(&(), window, cx),
        ))
        .child(tool_button(
            palette,
            ids::RECORDS_IMPORT,
            "⇧",
            Some(ui.labels.import_kamo()),
            !blocked,
            false,
            move |_, window, cx| import(&(), window, cx),
        ))
        .child(tool_button(
            palette,
            ids::RECORDS_TRASH,
            "🗑",
            Some(ui.labels.trash_records()),
            screen.can_trash && !blocked,
            false,
            move |_, window, cx| trash(&(), window, cx),
        ))
        .child(tool_button(
            palette,
            ids::RECORDS_EXPORT,
            "⇩",
            Some(ui.labels.export_selected()),
            screen.can_export && !blocked,
            false,
            move |_, window, cx| export(&(), window, cx),
        ))
        .into_any_element()
}

/// ステータスバーの左：記録の件数と、条件が効いているときの絞り込んだ後の件数、
/// 選んでいる件数、直前の取り込み・ごみ箱への移動・書き出しの結果。
pub(super) fn status(
    ui: RecordsUi,
    count: String,
    filtered: Option<String>,
    selected: Option<String>,
    import: Option<String>,
    trash: Option<String>,
    export: Option<String>,
) -> AnyElement {
    let palette = ui.palette;
    h_flex()
        .size_full()
        .gap(px(16.))
        .items_center()
        .text_size(px(12.))
        .text_color(palette.muted)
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
        .when_some(selected, |bar, text| {
            bar.child(
                labelled(ids::RECORDS_SELECTION, Role::Status, text.clone())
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
        .when_some(trash, |bar, text| {
            bar.child(
                labelled(ids::RECORDS_TRASHED, Role::Status, text.clone())
                    .child(text)
                    .test_support(),
            )
        })
        .when_some(export, |bar, text| {
            bar.child(
                labelled(ids::RECORDS_EXPORTED, Role::Status, text.clone())
                    .child(text)
                    .test_support(),
            )
        })
        .into_any_element()
}
