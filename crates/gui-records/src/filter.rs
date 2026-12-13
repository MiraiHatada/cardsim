//! 記録の絞り込みの欄。開いたときの欄と、畳んだときの帯を描く。
//!
//! 条件そのものは `cardsim-app` の [`cardsim_app::RecordFilter`] が持ち、ここは画面の表示データを並べるだけ。
//! 押されたら、当てる条件を値で [`FilterInput`] へ返す。
//! 畳むボタンと帯は `gui-parts` の部品を使う。

use cardsim_gui_parts::widgets::{
    FoldInput, FoldStrip, Handler, fold_button, fold_strip, labelled, pane_heading,
};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ElementId, IntoElement, ParentElement, Role, TestSupportExt as _, div, px,
};

use crate::fields::{SelectItem, on, select};
use crate::screen::{FilterField, FilterKind, FilterSlot, FilterValue};
use crate::{RecordsUi, ids};

use crate::input::FilterInput;

/// 絞り込みの欄の幅。
pub(super) const FILTER_W: f32 = 230.;
/// 欄の見出しの字の大きさ。
const HEADING_TEXT: f32 = 11.;
/// 札と行の字の大きさ。
const ITEM_TEXT: f32 = 12.;
/// 欄の中の余白。
const PANE_PAD: f32 = 10.;
/// 欄どうしのすき間。
const FIELD_GAP: f32 = 8.;

/// 絞り込みの欄。畳んでいれば幅30の帯を返す。
pub(super) fn panel(
    ui: RecordsUi,
    panel: &crate::screen::FilterPanel,
    input: &FilterInput,
) -> AnyElement {
    let palette = ui.palette;
    let fold = FoldInput {
        fold: input.fold.clone(),
        unfold: input.unfold.clone(),
    };
    if !panel.open {
        return fold_strip(
            palette,
            ids::RECORDS_FILTER_STRIP,
            &FoldStrip {
                name: &panel.heading,
                unfold: &panel.unfold,
                a11y: panel.strip.clone(),
                count: panel.active,
            },
            &fold,
        );
    }
    let mut clear = None;
    if let Some(label) = &panel.clear {
        let value = input.clear.clone();
        clear = Some(
            labelled(ids::RECORDS_FILTER_CLEAR, Role::Button, label.clone())
                .flex_none()
                .text_size(px(ITEM_TEXT))
                .text_color(palette.accent)
                .cursor_pointer()
                .hover(|style| style.text_color(palette.header))
                .on_click(move |_, window, cx| value(&(), window, cx))
                .child(label.clone())
                .test_support(),
        );
    }
    let heading = crate::layout::pane_heading_row(palette)
        .child(pane_heading(palette, panel.heading.clone()))
        .child(div().flex_1())
        .children(clear)
        .child(fold_button(
            palette,
            ids::RECORDS_FILTER_FOLD,
            &panel.fold,
            &fold,
        ));
    let fields = v_flex()
        .id(ids::RECORDS_FILTER)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(FIELD_GAP))
        .px(px(PANE_PAD))
        .py(px(6.))
        .children(
            panel
                .fields
                .iter()
                .map(|field| field_element(ui, field, input)),
        )
        .test_support();
    div()
        .w(px(FILTER_W))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(palette.border)
        // 欄が無効化されて見えないように、地は一覧の地に近い色にする。
        .bg(palette.panel2)
        .child(heading)
        .child(fields)
        .into_any_element()
}

/// 欄1つ。
fn field_element(ui: RecordsUi, field: &FilterField, input: &FilterInput) -> AnyElement {
    let palette = ui.palette;
    let mut column = v_flex().gap(px(4.));
    if !field.heading.is_empty() {
        column = column.child(
            div()
                .text_size(px(HEADING_TEXT))
                .text_color(palette.muted)
                .child(field.heading.clone()),
        );
    }
    match &field.kind {
        FilterKind::Select { value, items } => {
            let items = items
                .iter()
                .map(|item| {
                    SelectItem::pick(
                        item.label.clone(),
                        item.selected,
                        on(&input.value, item.value.clone()),
                    )
                })
                .collect();
            column
                .child(select(
                    palette,
                    select_id(field.slot),
                    value,
                    false,
                    true,
                    items,
                ))
                .into_any_element()
        }
        FilterKind::Chips(items) => {
            column
                .child(h_flex().flex_wrap().gap(px(5.)).children(
                    items.iter().enumerate().map(|(index, item)| {
                        chip(ui, chip_id(field.slot, index), item, &input.value)
                    }),
                ))
                .into_any_element()
        }
        FilterKind::Rows(items) => column
            .child(
                v_flex().gap(px(1.)).children(
                    items
                        .iter()
                        .enumerate()
                        .map(|(index, item)| row(ui, ids::filter_tag(index), item, &input.value)),
                ),
            )
            .into_any_element(),
        FilterKind::Toggle(item) => column
            .child(row(
                ui,
                ids::RECORDS_FILTER_NEEDS_SELF.into(),
                item,
                &input.value,
            ))
            .into_any_element(),
    }
}

/// 選ぶ欄のID。
fn select_id(slot: FilterSlot) -> &'static str {
    match slot {
        FilterSlot::Player => ids::RECORDS_FILTER_PLAYER,
        FilterSlot::Kind => "records-filter-kinds",
        FilterSlot::Deck => ids::RECORDS_FILTER_DECK,
        FilterSlot::Environment => ids::RECORDS_FILTER_ENVIRONMENT,
        FilterSlot::Period => ids::RECORDS_FILTER_PERIOD,
        FilterSlot::OpponentClass => "records-filter-classes",
        FilterSlot::Tag => "records-filter-tags",
        FilterSlot::NeedsSelf => ids::RECORDS_FILTER_NEEDS_SELF,
    }
}

/// 札のID。
fn chip_id(slot: FilterSlot, index: usize) -> ElementId {
    match slot {
        FilterSlot::OpponentClass => ids::filter_class(index),
        _ => ids::filter_kind(index),
    }
}

/// いくつでも選べる丸い札。押すたびに入る・外れる。
fn chip(
    ui: RecordsUi,
    id: ElementId,
    item: &crate::screen::FilterItem,
    value: &Handler<FilterValue>,
) -> AnyElement {
    let palette = ui.palette;
    let value = value.clone();
    let pressed = item.value.clone();
    labelled(id, Role::Button, item.label.clone())
        .flex_none()
        .px(px(8.))
        .py(px(1.))
        .rounded(px(10.))
        .border_1()
        .border_color(if item.selected {
            palette.accent
        } else {
            palette.border
        })
        .bg(palette.panel)
        .text_size(px(ITEM_TEXT))
        .text_color(if item.selected {
            palette.text
        } else {
            palette.muted
        })
        .cursor_pointer()
        .hover(|style| style.border_color(palette.accent).text_color(palette.text))
        .on_click(move |_, window, cx| value(&pressed, window, cx))
        .child(item.label.clone())
        .test_support()
        .into_any_element()
}

/// 押すと選び、もう一度押すと外れる行。タグの一覧と「自分が未設定」に使う。
fn row(
    ui: RecordsUi,
    id: ElementId,
    item: &crate::screen::FilterItem,
    value: &Handler<FilterValue>,
) -> AnyElement {
    let palette = ui.palette;
    let value = value.clone();
    let pressed = item.value.clone();
    labelled(id, Role::Button, item.label.clone())
        .w_full()
        .px(px(4.))
        .py(px(2.))
        .rounded(px(3.))
        .text_size(px(ITEM_TEXT))
        .text_color(if item.selected {
            palette.accent
        } else {
            palette.text
        })
        .when(item.selected, |row| row.bg(palette.selected))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .on_click(move |_, window, cx| value(&pressed, window, cx))
        .child(item.label.clone())
        .test_support()
        .into_any_element()
}
