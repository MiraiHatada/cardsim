//! 描く。全体を並べ、部品へ `RecordsUi` と入力を配る。

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{Context, IntoElement, ParentElement, Render, Window, div, px};

use cardsim_gui_parts::palette;

use crate::view::{Move, RecordsView};
use crate::{
    FirstRow, ImportKamo, LastRow, NextRow, OpenRecord, PreviousRow, RECORDS_KEY_CONTEXT,
    RecordsUi, ids,
};

impl Render for RecordsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        self.refresh_screen();
        let screen = self
            .screen_data()
            .cloned()
            .expect("refresh_screen builds the display data");
        if self.follow_remaining() > 0 {
            if let Some(index) = screen.selected {
                self.advance_follow();
                self.list_scroll()
                    .scroll_to_item(index, gpui_kit::ScrollStrategy::Top);
                // `uniform_list` のスクロールは次のフレームで効く。数フレームのあいだ頼み直す。
                cx.on_next_frame(window, |this, _, cx| this.changed_screen(cx));
            } else {
                self.stop_follow();
            }
        }
        let ui = RecordsUi {
            palette,
            labels: self.labels(),
        };
        let input = self.records_input(cx);
        let scroll = self.list_scroll().clone();
        div()
            .id(ids::RECORDS)
            .track_focus(self.focus())
            .key_context(RECORDS_KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &NextRow, _, cx| {
                this.move_selection(Move::Next, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousRow, _, cx| {
                this.move_selection(Move::Previous, cx);
            }))
            .on_action(cx.listener(|this, _: &FirstRow, _, cx| {
                this.move_selection(Move::First, cx);
            }))
            .on_action(cx.listener(|this, _: &LastRow, _, cx| {
                this.move_selection(Move::Last, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenRecord, _, cx| {
                this.open_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &ImportKamo, _, cx| {
                this.pick_and_import(cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.background)
            .text_color(palette.text)
            .text_size(px(14.))
            .child(crate::toolbar::toolbar(ui, &screen, &input))
            .when_some(screen.read_error.clone(), |root, error| {
                root.child(crate::band::band(
                    ui,
                    ids::RECORDS_READ_BAND,
                    &[ui.labels.records_unreadable(&error)],
                    false,
                    true,
                    &input,
                ))
            })
            .when_some(screen.band.clone(), |root, band| {
                root.child(crate::band::band(
                    ui,
                    ids::RECORDS_BAND,
                    &band.lines,
                    true,
                    false,
                    &input,
                ))
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(crate::list::panel(ui, &screen, &input, &scroll))
                    .child(crate::summary::panel(ui, &screen)),
            )
    }
}
