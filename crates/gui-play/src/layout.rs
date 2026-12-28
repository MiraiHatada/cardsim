use std::time::Instant;

use cardsim_app::TimelineEntry;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, IntoElement, ParentElement, Render, Role, TestSupportExt as _, Window, div, px,
};

use crate::ids;
use crate::{
    CancelSelection, EndTurn, FirstStep, LastStep, NextStep, PreviousStep, ResumeFromHere,
    SaveRecord, ToggleHidden,
};
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::{Ui, labelled};

use super::panels::{Pane, cached_style};
use super::setup::{art_keys, setup_panel};
use super::view::{Nav, PlayView, Response};

pub(super) const DOCK_H: f32 = 250.;

impl Render for PlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let render_started = Instant::now();
        if let Some((kind, via, at)) = self.pending_input.take() {
            let index = {
                let mut metrics = self.metrics.borrow_mut();
                metrics.responses.push(Response {
                    kind,
                    via,
                    to_render_ms: at.elapsed().as_secs_f64() * 1000.0,
                    to_next_frame_ms: None,
                });
                metrics.responses.len() - 1
            };
            let metrics = self.metrics.clone();
            cx.on_next_frame(window, move |_, _, _| {
                metrics.borrow_mut().responses[index].to_next_frame_ms =
                    Some(at.elapsed().as_secs_f64() * 1000.0);
            });
        }
        // ドロップできない場所でボタンを離した場合、gpui はドラッグ終了を通知しない。
        if self.selection.dragging.is_some() && !cx.has_active_drag() {
            self.selection.dragging = None;
            // 行き先の点滅は `selection.dragging` から作る。
            // 版を進めないと、キャッシュした表示データに点滅が残る（次の `refresh_screen` で作り直す）。
            self.screen_changed();
        }

        let palette = palette::current(cx);
        if self.is_setup() {
            self.ensure_setup_fields(window, cx);
            let wanted = art_keys(&self.setup);
            self.art.update(cx, |art, cx| art.request(&wanted, cx));
        }
        self.refresh_screen(cx);
        self.request_clock_frame(window, cx);
        let screen = self.screen_data.clone();
        if let Some(screen) = &screen {
            // 描く前に画面に要る絵をまとめて頼む。描画は `ArtStore` の状態を読むだけ。
            let info = self
                .info_card
                .as_ref()
                .and_then(|card| card.image_key.as_deref());
            let wanted = screen.art_keys(info);
            self.art.update(cx, |art, cx| art.request(&wanted, cx));
            let viewport = window.viewport_size();
            if self.viewport.replace(viewport) != Some(viewport) {
                self.follow = FOLLOW_FRAMES;
            }
            if self.follow > 0
                && let Some(row) = screen.timeline.entries.iter().position(|entry| {
                    matches!(entry, TimelineEntry::Step { index, .. } if *index == screen.timeline.current)
                })
            {
                self.follow -= 1;
                // 今の手をログの上端に出し、この先の手を下に見せる。
                // 既定の `scroll_to_item` は見えるまで最小限だけ動かすので、どの端に止まるかがレイアウトの計算しだいになる。
                self.log_scroll.scroll_to_top_of_item(row);
                cx.on_next_frame(window, |this, _, cx| this.changed_screen(cx));
            }
        }
        let ui = Ui {
            palette,
            labels: self.labels,
            art: self.art.read(cx),
            zoom: 1.,
        };
        let root = div()
            .id(ids::PLAY)
            .track_focus(&self.focus)
            .key_context(crate::PLAY_KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &CancelSelection, _, cx| this.cancel_selection(cx)))
            .on_action(cx.listener(|this, _: &ToggleHidden, _, cx| this.toggle_show_hidden(cx)))
            .on_action(cx.listener(|this, _: &FirstStep, _, cx| this.navigate(Nav::First, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousStep, _, cx| this.navigate(Nav::Previous, cx)),
            )
            .on_action(cx.listener(|this, _: &NextStep, _, cx| this.navigate(Nav::Next, cx)))
            .on_action(cx.listener(|this, _: &LastStep, _, cx| this.navigate(Nav::Last, cx)))
            .on_action(cx.listener(|this, _: &SaveRecord, _, cx| this.save(cx)))
            .on_action(cx.listener(|this, _: &EndTurn, _, cx| this.end_turn(cx)))
            .on_action(cx.listener(|this, _: &ResumeFromHere, _, cx| this.resume_from_here(cx)))
            // ドロップできない場所でカードを離しても gpui は再描画を要求しない。
            // この後に呼ばれるドロップ先の処理にはカードが別途渡るので、ここでドラッグの状態を消してよい。
            .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                if this.selection.dragging.take().is_some() {
                    this.changed_screen(cx);
                }
            }))
            .size_full()
            .flex()
            .flex_col();

        let Some(screen) = screen else {
            return root.child(setup_panel(ui, &self.setup, &self.setup_input(cx), cx));
        };
        // ツールバーと記録のずれの表示の下を左右に分ける。左にカード情報と一覧、右に盤面と下のパネルを置く。
        // 下のパネルには指せる手・思考の候補・対戦ログを並べる。ステータスバーは枠が描く。
        let cached = |pane: Pane| {
            self.panels
                .get(pane)
                .clone()
                .cached(cached_style(pane))
                .into_any_element()
        };
        let root = root
            .child(cached(Pane::Toolbar))
            .when_some(screen.record_problem(), |root, notice| {
                let text = self.labels.notice(notice);
                root.child(
                    labelled(ids::PLAY_NOTICE, Role::Status, text.clone())
                        .w_full()
                        .flex_none()
                        .px(px(10.))
                        .py(px(4.))
                        .border_b_1()
                        .border_color(palette.border)
                        .text_size(px(12.))
                        .text_color(palette.notice)
                        .child(text)
                        .test_support(),
                )
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(cached(Pane::Left))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(div().flex_1().min_h_0().w_full().child(self.board.clone()))
                            .child(cached(Pane::Dock)),
                    ),
            );
        {
            let mut metrics = self.metrics.borrow_mut();
            let origin = *metrics.origin.get_or_insert(render_started);
            metrics
                .render_at
                .push((render_started - origin).as_secs_f64() * 1000.0);
            metrics
                .render_ms
                .push(render_started.elapsed().as_secs_f64() * 1000.0);
        }
        root
    }
}

/// 着手後にログのスクロール要求を繰り返すフレーム数。
pub(super) const FOLLOW_FRAMES: u8 = 3;
