use std::time::Instant;

use cardsim_app::{Theme, TimelineEntry};
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, IntoElement, ParentElement, Render, Role, TestSupportExt as _, Window, div, px,
};

use crate::ids;
use crate::palette;
use crate::widgets::{Ui, labelled};
use crate::{
    About, CancelSelection, EndTurn, FirstStep, LastStep, NewGame, NextStep, OpenFileMenu,
    OpenGameMenu, OpenHelpMenu, OpenViewMenu, PreviousStep, Quit, ResumeFromHere, SaveRecord,
    ThemeDark, ThemeLight, ToggleHidden,
};

use super::board::field;
use super::chrome::menu_bar;
use super::panels::{Panel, cached_style};
use super::setup::setup_panel;
use super::view::{Nav, PlayView, Response};

pub(super) const DOCK_H: f32 = 290.;

impl Render for PlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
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
        self.refresh_screen(cx);
        let screen = self.screen_data.clone();
        if let Some(screen) = &screen {
            // 描く前に画面に要る絵をまとめて頼む。描画は `ArtStore` の状態を読むだけ。
            let info = self
                .info_card
                .as_ref()
                .and_then(|card| card.image_key.as_deref());
            self.art.request(&screen.art_keys(info), cx);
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
            art: &self.art,
        };
        let chrome = self.chrome_input(cx);
        let root = div()
            .id(ids::PLAY)
            .track_focus(&self.focus)
            .key_context(crate::PLAY_KEY_CONTEXT)
            .on_action(cx.listener(|this, _: &CancelSelection, _, cx| this.cancel_selection(cx)))
            .on_action(cx.listener(|this, _: &ToggleHidden, _, cx| {
                let show = !this.show_hidden;
                this.set_show_hidden(show, cx);
            }))
            .on_action(cx.listener(|this, _: &FirstStep, _, cx| this.navigate(Nav::First, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousStep, _, cx| this.navigate(Nav::Previous, cx)),
            )
            .on_action(cx.listener(|this, _: &NextStep, _, cx| this.navigate(Nav::Next, cx)))
            .on_action(cx.listener(|this, _: &LastStep, _, cx| this.navigate(Nav::Last, cx)))
            .on_action(cx.listener(|this, _: &NewGame, window, cx| this.new_game(window, cx)))
            .on_action(cx.listener(|this, _: &SaveRecord, _, cx| this.save(cx)))
            .on_action(cx.listener(|this, _: &EndTurn, _, cx| this.end_turn(cx)))
            .on_action(cx.listener(|this, _: &ResumeFromHere, _, cx| this.resume_from_here(cx)))
            .on_action(cx.listener(|this, _: &About, _, cx| this.about(cx)))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .on_action(cx.listener(|this, _: &ThemeLight, _, cx| this.set_theme(Theme::Light, cx)))
            .on_action(cx.listener(|this, _: &ThemeDark, _, cx| this.set_theme(Theme::Dark, cx)))
            .on_action(
                cx.listener(|this, _: &OpenFileMenu, window, cx| this.toggle_menu(0, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenGameMenu, window, cx| this.toggle_menu(1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenViewMenu, window, cx| this.toggle_menu(2, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenHelpMenu, window, cx| this.toggle_menu(3, window, cx)),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.background)
            .text_color(palette.text)
            .text_size(px(14.))
            .child(menu_bar(
                ui,
                self.menu_open,
                self.menu_popup.as_ref(),
                &chrome,
            ));

        let Some(screen) = screen else {
            return root.child(setup_panel(
                ui,
                &self.config,
                &self.decks,
                self.setup_notice.as_ref(),
                &self.setup_input(cx),
            ));
        };
        // メニューバー／ツールバー／記録のずれ／上（プレイヤー・盤面・カード情報）／下のパネル（指せる手・思考の候補・対戦ログ）／ステータスバー。
        let top = screen.bottom.other();
        let bottom = screen.bottom;
        let cached = |panel: Panel| {
            self.panels
                .get(panel)
                .clone()
                .cached(cached_style(panel, &screen))
                .into_any_element()
        };
        let field = field(
            ui,
            &screen,
            [
                cached(Panel::Hand(top)),
                cached(Panel::Field(top)),
                cached(Panel::Field(bottom)),
                cached(Panel::Hand(bottom)),
            ],
            self.cancel_selection_input(cx),
        );
        let root = root
            .child(cached(Panel::Toolbar))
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
                    .child(cached(Panel::Left))
                    .child(field)
                    .child(cached(Panel::Right)),
            )
            .child(cached(Panel::Dock))
            .child(cached(Panel::Status));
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
