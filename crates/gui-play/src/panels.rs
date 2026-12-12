//! キャッシュする子のビュー（欄と場の段）。
//!
//! 子のビューは [`PlayView`] の弱い参照と欄の種類だけを持ち、`render` で [`PlayView::panel`] に描くものを頼む。
//! `PlayView` が表示データを作り直すと全部の子に通知する。
//! 点滅やスクロールのフレームでは、汚れた欄だけが `render` し直す。
//!
//! 大きさは [`cached_style`] で決める。
//! キャッシュは中身を測れないので、欄の大きさを中身から決めてはならない。

use cardsim_app::Seat;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, IntoElement, Render, StyleRefinement, WeakEntity, Window, div, px,
};

use cardsim_gui_parts::widgets::{HAND_H, Ui};

use super::board::{self, FIELD_ROW_H};
use super::dock::{actions_pane, log_pane, think_pane};
use super::layout::DOCK_H;
use super::side::{INFO_W, LEFT_W, card_info_panel, left_panel};
use super::toolbar::{TOOLBAR_H, status, toolbar};
use super::view::PlayView;

/// キャッシュする子のビューの種類。`Metrics::panel_renders` の添え字にもなる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Toolbar,
    Left,
    Right,
    Dock,
    Status,
    Field(Seat),
    Hand(Seat),
}

impl Panel {
    pub const ALL: [Panel; 9] = [
        Panel::Toolbar,
        Panel::Left,
        Panel::Right,
        Panel::Dock,
        Panel::Status,
        Panel::Field(Seat::First),
        Panel::Field(Seat::Second),
        Panel::Hand(Seat::First),
        Panel::Hand(Seat::Second),
    ];
    pub const COUNT: usize = Self::ALL.len();

    /// `gui-ctl state` とテストで使う名前。
    pub fn name(self) -> &'static str {
        match self {
            Panel::Toolbar => "toolbar",
            Panel::Left => "left",
            Panel::Right => "right",
            Panel::Dock => "dock",
            Panel::Status => "status",
            Panel::Field(Seat::First) => "field-first",
            Panel::Field(Seat::Second) => "field-second",
            Panel::Hand(Seat::First) => "hand-first",
            Panel::Hand(Seat::Second) => "hand-second",
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Panel::Toolbar => 0,
            Panel::Left => 1,
            Panel::Right => 2,
            Panel::Dock => 3,
            Panel::Status => 4,
            Panel::Field(Seat::First) => 5,
            Panel::Field(Seat::Second) => 6,
            Panel::Hand(Seat::First) => 7,
            Panel::Hand(Seat::Second) => 8,
        }
    }
}

/// `PlayView` の子のビュー。`PlayView` が生きている間だけ描く。
pub(super) struct PanelView {
    play: WeakEntity<PlayView>,
    panel: Panel,
}

impl Render for PanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.panel;
        match self.play.update(cx, |play, cx| play.panel(panel, cx)) {
            Ok(element) => element,
            Err(_) => div().into_any_element(),
        }
    }
}

/// キャッシュする全部の子のビュー。
pub(super) struct Panels {
    views: [Entity<PanelView>; Panel::COUNT],
}

impl Panels {
    pub(super) fn new(cx: &mut Context<PlayView>) -> Self {
        let play = cx.weak_entity();
        let views = Panel::ALL.map(|panel| {
            let play = play.clone();
            cx.new(move |_| PanelView { play, panel })
        });
        Self { views }
    }

    pub(super) fn get(&self, panel: Panel) -> &Entity<PanelView> {
        &self.views[panel.index()]
    }

    pub(super) fn all(&self) -> &[Entity<PanelView>; Panel::COUNT] {
        &self.views
    }
}

/// 子のビューの大きさ。
/// 欄の外側の大きさはキャッシュする前の要素と同じにする。
/// 場の段の幅は中身（スロット5つと間隔）で決まるので、`w_full` にしない。
pub(super) fn cached_style(panel: Panel, screen: &super::screen::PlayScreen) -> StyleRefinement {
    let style = StyleRefinement::default();
    match panel {
        Panel::Toolbar => style.h(px(TOOLBAR_H)).w_full().flex_none(),
        Panel::Left => style.w(px(LEFT_W)).h_full().flex_none(),
        Panel::Right => style.w(px(INFO_W)).h_full().flex_none(),
        Panel::Dock => style.h(px(DOCK_H)).w_full().flex_none(),
        Panel::Status => status_style(),
        Panel::Field(seat) => style
            .h(px(FIELD_ROW_H))
            .w(px(board::row_width(screen, seat))),
        Panel::Hand(_) => style.h(px(HAND_H)).w_full(),
    }
}

/// ステータスバーの左に出す状態の大きさ。枠が空けた所いっぱいに広げる。
pub(super) fn status_style() -> StyleRefinement {
    StyleRefinement::default().size_full()
}

impl PlayView {
    /// 子のビュー1つを描く。[`PanelView::render`] から呼ぶ。
    pub(super) fn panel(&mut self, panel: Panel, cx: &mut Context<Self>) -> AnyElement {
        self.metrics.borrow_mut().panel_renders[panel.index()] += 1;
        let Some(screen) = self.screen_data.clone() else {
            return div().into_any_element();
        };
        let ui = Ui {
            palette: cardsim_gui_parts::palette::current(cx),
            labels: self.labels,
            art: self.art.read(cx),
        };
        match panel {
            Panel::Toolbar => toolbar(ui, &screen, &self.toolbar_input(cx)),
            Panel::Left => left_panel(ui, &screen, self.left_tab, &self.side_input(cx)),
            Panel::Right => card_info_panel(ui, self.info_card.as_ref()),
            Panel::Dock => {
                let input = self.dock_input(cx);
                h_flex()
                    .h(px(DOCK_H))
                    .flex_none()
                    .w_full()
                    .items_stretch()
                    .border_t_1()
                    .border_color(ui.palette.border)
                    .bg(ui.palette.dock)
                    .child(actions_pane(ui, &screen, &input))
                    .child(think_pane(ui, &screen.timeline))
                    .child(log_pane(ui, &screen.timeline, &self.log_scroll, &input))
                    .into_any_element()
            }
            Panel::Status => {
                let opponent = self.game.as_ref().map_or_else(String::new, |game| {
                    ui.labels.agent_name(game.agent().name())
                });
                status(ui, &screen, &opponent)
            }
            Panel::Field(seat) => board::board_row(ui, &screen, seat, &self.board_input(cx)),
            Panel::Hand(seat) => h_flex()
                .w_full()
                .justify_center()
                .items_center()
                .gap(px(12.))
                .child(board::leader_panel(
                    ui,
                    &screen,
                    seat,
                    &self.board_input(cx),
                ))
                .child(board::hand_row(ui, &screen, seat, &self.board_input(cx)))
                .into_any_element(),
        }
    }
}
