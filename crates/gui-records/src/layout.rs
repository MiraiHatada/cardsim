//! 描く。全体を並べ、部品へ `RecordsUi` と入力を配り、動く端の行をスクロールで追いかける。

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, IntoElement, MouseButton, ParentElement, Render, Window, div, px};

use cardsim_gui_parts::palette;

use crate::view::RecordsView;
use crate::{
    EscapeDetail, ExportRecords, ExtendDown, ExtendUp, ImportKamo, MoveDown, MoveUp, OpenRecord,
    OpenTrash, RECORDS_KEY_CONTEXT, RecordsUi, ResetColumnWidths, SelectAllRecords, ToggleFilter,
    TrashRecords, UndoTrash, ids,
};

/// 欄の見出しの高さ。絞り込み・一覧・詳細の欄で、見出しの下の線の位置をそろえる。
pub(super) const PANE_HEADING_H: f32 = 30.;

/// 欄の見出しの帯。高さと下の線を欄どうしでそろえ、中身は呼ぶ側が足す。
pub(super) fn pane_heading_row(palette: &'static palette::Palette) -> gpui_kit::Div {
    div()
        .flex_none()
        .h(px(PANE_HEADING_H))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(palette.border)
}

impl Render for RecordsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        self.refresh_screen(cx);
        // 詳細の入力欄と選択肢を、描く前に用意する。
        self.ensure_detail_fields(window, cx);
        self.ensure_choices(cx);
        self.sync_detail_fields(window, cx);
        let screen = self
            .screen_data()
            .cloned()
            .expect("refresh_screen builds the display data");
        if self.follow_remaining() > 0 {
            if let Some(index) = screen
                .cursor
                .or(screen.anchor)
                .or_else(|| screen.selected_rows.first().copied())
            {
                self.advance_follow();
                self.scroll_to_selected(index, cx);
                // 表のスクロールは次のフレームで効く。数フレームのあいだ頼み直す。
                cx.on_next_frame(window, |this, _, cx| this.changed_screen(cx));
            } else {
                self.stop_follow();
            }
        }
        let ui = RecordsUi {
            palette,
            labels: self.labels(),
        };
        // 表の大きさは描いた後に決まる。スクロールバーを出すかが変わったら、次のフレームでもう一度描く。
        let scrollbars = self.scrollbars(cx);
        if scrollbars != self.scrollbar_visibility() {
            self.set_scrollbars(scrollbars);
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
        let input = self.records_input(cx);
        let detail_input = self.detail_input(cx);
        let bulk_input = self.bulk_input(cx);
        let filter_input = self.filter_input(cx);
        let trash_input = self.trash_input(cx);
        let tag_query = self
            .tag_input()
            .map(|state| state.read(cx).value().to_string())
            .unwrap_or_default();
        let new_players = [self.new_player_input(0), self.new_player_input(1)];
        div()
            .id(ids::RECORDS)
            .relative()
            .key_context(RECORDS_KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &OpenRecord, _, cx| {
                this.open_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAllRecords, window, cx| {
                this.select_all(window, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.move_selection(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.move_selection(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ExtendUp, _, cx| {
                this.extend_selection(true, cx);
            }))
            .on_action(cx.listener(|this, _: &ExtendDown, _, cx| {
                this.extend_selection(false, cx);
            }))
            .on_action(cx.listener(|this, _: &ImportKamo, _, cx| {
                this.pick_and_import(cx);
            }))
            .on_action(cx.listener(|this, _: &ExportRecords, _, cx| {
                this.export_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &ResetColumnWidths, _, cx| {
                this.reset_column_widths(cx);
            }))
            .on_action(cx.listener(|this, _: &EscapeDetail, window, cx| {
                this.escape_detail(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleFilter, _, cx| {
                this.toggle_filter(cx);
            }))
            .on_action(cx.listener(|this, _: &TrashRecords, _, cx| {
                this.trash_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &UndoTrash, _, cx| {
                this.undo_trash(cx);
            }))
            .on_action(cx.listener(|this, _: &OpenTrash, window, cx| {
                this.open_trash(window, cx);
            }))
            // ツールバーや帯を押した後も、キーは一覧に効かせる。
            // 押した所へ既定でフォーカスが移るのを止めて、一覧へ戻す。
            // 詳細の中では止めない（止めると入力欄に書けない）。詳細は押されたことをここへ伝えない。
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.prevent_default();
                    let focus = this.table_focus(cx);
                    if !focus.is_focused(window) {
                        window.focus(&focus, cx);
                    }
                }),
            )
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
                    &[crate::BandLine::new(ui.labels.records_unreadable(), error)],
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
                    .child(crate::filter::panel(ui, &screen.filter, &filter_input))
                    .child(crate::list::panel(ui, self.table(), scrollbars, &screen))
                    .child(crate::summary::panel(
                        ui,
                        &screen,
                        self.choices(),
                        self.name_input(),
                        self.memo_input(),
                        self.tag_input(),
                        self.bulk_tag_input(),
                        new_players,
                        &tag_query,
                        &self.detail_focus,
                        &detail_input,
                        &bulk_input,
                    )),
            )
            .when_some(screen.trash.clone(), |root, trash| {
                root.child(crate::trash_panel::dialog(
                    ui,
                    &trash,
                    &trash_input,
                    &self.trash_focus,
                ))
            })
    }
}

impl RecordsView {
    /// 動く端の行を見える所へ動かす残りのフレーム数を1つ減らす。
    pub(super) fn advance_follow(&mut self) {
        self.follow = self.follow.saturating_sub(1);
    }

    /// 動く端の行が無いので、見える所へ動かすのをやめる。
    pub(super) fn stop_follow(&mut self) {
        self.follow = 0;
    }

    /// 動く端の行を一覧の見える所へ動かす。
    pub(super) fn scroll_to_selected(&self, index: usize, cx: &App) {
        self.table
            .read(cx)
            .vertical_scroll_handle
            .clone()
            .scroll_to_item(index, gpui_kit::ScrollStrategy::Top);
    }
}
