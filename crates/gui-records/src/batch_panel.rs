//! 2件以上を選んだときの「まとめて直す」欄。
//!
//! 欄の順は見本に揃える：読むだけの事実・種類・自分のデッキと版・タグを足す・タグ・「ごみ箱へ」と「書き出す」・注記。
//! 選ぶ欄は `fields::select`、タグを外す×は `gui-parts` の `close_mark` を使う。

use cardsim_app::MatchKind;
use cardsim_gui_parts::mark::close_mark;
use cardsim_gui_parts::widgets::labelled;
use gpui_kit::component::h_flex;
use gpui_kit::component::input::Input;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Entity, ParentElement, Role, TestSupportExt as _, div, px};

use crate::fields::{SelectItem, on, select};
use crate::input::BulkInput;
use crate::screen::BulkPanel;
use crate::summary::{input_field, label_row};
use crate::{RecordsUi, ids};

/// 左の見出しの幅（`summary` と揃える）。
const LABEL_W: f32 = 76.;
/// 見出しの字の大きさ（`summary` と揃える）。
const LABEL_TEXT: f32 = 11.;

/// まとめて直す欄の中身。
pub(super) fn body(
    ui: RecordsUi,
    bulk: &BulkPanel,
    input: &BulkInput,
    tag_input: Option<&Entity<gpui_kit::component::input::InputState>>,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;

    let kind = select(
        palette,
        ids::RECORDS_BULK_KIND,
        &bulk.kind_label(labels),
        false,
        true,
        [
            MatchKind::Ranked,
            MatchKind::Room,
            MatchKind::Tournament,
            MatchKind::Cpu,
            MatchKind::Unknown,
        ]
        .map(|kind| {
            SelectItem::pick(
                labels.match_kind(kind),
                bulk.kind == Some(kind),
                on(&input.kind, kind),
            )
        })
        .into(),
    );

    let deck_items = if bulk.self_seats == 0 {
        vec![SelectItem::note(labels.record_bulk_no_self_seat())]
    } else {
        bulk.decks
            .iter()
            .map(|deck| {
                SelectItem::pick(
                    deck.name.clone(),
                    bulk.deck == Some(deck.id),
                    on(&input.deck, deck.id),
                )
            })
            .collect()
    };
    let deck = select(
        palette,
        ids::RECORDS_BULK_DECK,
        &bulk.deck_label(labels),
        bulk.self_seats == 0,
        true,
        deck_items,
    );
    // 版の欄は見本どおり最初から出す。自分のデッキが揃うまでは空で薄く、揃うと版を選べるようになる。
    // 選べる版が無い間は押せなくする。
    let versions = bulk
        .versions
        .iter()
        .map(|version| {
            SelectItem::pick(
                labels.record_version_choice(version.number),
                bulk.version == Some(version.id),
                on(&input.version, version.id),
            )
        })
        .collect();
    let version = div()
        .w(px(84.))
        .flex_none()
        .child(select(
            palette,
            ids::RECORDS_BULK_VERSION,
            &bulk.version_label(labels),
            bulk.deck.is_none(),
            !bulk.versions.is_empty(),
            versions,
        ))
        .into_any_element();
    let deck_row = h_flex()
        .gap(px(6.))
        .child(deck)
        .child(version)
        .into_any_element();

    let tag_entry = match tag_input {
        Some(state) => input_field(
            ids::RECORDS_BULK_TAG_INPUT,
            labels.record_bulk_tag_placeholder(),
            Input::new(state).w_full(),
            true,
        ),
        None => div().into_any_element(),
    };
    let tag_chips: Vec<AnyElement> = bulk
        .tags
        .iter()
        .enumerate()
        .map(|(index, tag)| {
            let remove = on(&input.tag_remove, tag.tag.clone());
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .rounded(px(10.))
                .border_1()
                .border_color(palette.border)
                .bg(palette.panel)
                .pl(px(8.))
                .pr(px(2.))
                .py(px(1.))
                .text_size(px(11.))
                .child(labels.record_bulk_tag_count(&tag.tag, tag.records))
                .child(close_mark(
                    palette,
                    ids::bulk_tag_remove(index),
                    labels.record_tag_remove(&tag.tag),
                    18.,
                    None,
                    remove,
                ))
                .into_any_element()
        })
        .collect();

    v_flex()
        .gap(px(8.))
        .child(facts(ui, &bulk.facts))
        .child(label_row(palette, labels.column_kind(), kind))
        .child(label_row(palette, labels.record_bulk_self_deck(), deck_row))
        .child(
            div()
                .pl(px(LABEL_W + 8.))
                .text_size(px(LABEL_TEXT))
                .text_color(palette.muted)
                .child(labels.record_bulk_self_seats(bulk.self_seats)),
        )
        .child(v_flex().gap(px(4.)).child(label_row(
            palette,
            labels.record_bulk_tag_add(),
            tag_entry,
        )))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(LABEL_W))
                        .flex_none()
                        .pt(px(3.))
                        .text_size(px(LABEL_TEXT))
                        .text_color(palette.muted)
                        .child(labels.column_tags().to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.))
                        .children(tag_chips),
                ),
        )
        .child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(trash_button(ui, bulk, input))
                .child(export_button(ui, bulk, input)),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(labels.record_bulk_note()),
        )
        .into_any_element()
}

/// 選んだ記録をごみ箱へ入れるボタン。
fn trash_button(ui: RecordsUi, bulk: &BulkPanel, input: &BulkInput) -> AnyElement {
    let palette = ui.palette;
    let label = ui.labels.trash_bulk(bulk.count);
    let trash = on(&input.trash, ());
    labelled(ids::RECORDS_BULK_TRASH, Role::Button, label.clone())
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .text_size(px(12.))
        .on_click(move |_, window, cx| trash(&(), window, cx))
        .child(label)
        .test_support()
        .into_any_element()
}

/// 選んだ記録を書き出すボタン。
fn export_button(ui: RecordsUi, bulk: &BulkPanel, input: &BulkInput) -> AnyElement {
    let palette = ui.palette;
    let label = ui.labels.export_bulk(bulk.count);
    let export = on(&input.export, ());
    labelled(ids::RECORDS_BULK_EXPORT, Role::Button, label.clone())
        .h(px(28.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .text_size(px(12.))
        .on_click(move |_, window, cx| export(&(), window, cx))
        .child(label)
        .test_support()
        .into_any_element()
}

/// 読むだけの事実を、見出しと値の行に並べる。
fn facts(ui: RecordsUi, facts: &[(String, String)]) -> AnyElement {
    let palette = ui.palette;
    let rows = facts
        .iter()
        .enumerate()
        .map(|(index, (heading, value))| {
            let id = ids::bulk_fact(index);
            label_row(
                palette,
                heading,
                labelled(id, Role::Label, value.clone())
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .child(value.clone())
                    .test_support()
                    .into_any_element(),
            )
        })
        .collect::<Vec<_>>();
    v_flex().gap(px(2.)).children(rows).into_any_element()
}
