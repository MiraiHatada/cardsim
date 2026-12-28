//! キャッシュする子のビュー（盤面の外の欄）。盤面の段のキャッシュは [`cardsim_gui_board::Board`] が持つ。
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

use cardsim_gui_board::Stage;
use cardsim_gui_parts::widgets::Ui;

use super::dock::{actions_pane, log_pane, think_pane};
use super::layout::DOCK_H;
use super::side::{LEFT_W, left_panel};
use super::toolbar::{TOOLBAR_H, status, toolbar};
use super::view::PlayView;

/// 描き直しを数える欄。盤面の外の欄（[`Pane`]）と盤面の段（[`Stage`]）。`Metrics::panel_renders` の添え字になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Toolbar,
    Left,
    Dock,
    Status,
    Field(Seat),
    Hand(Seat),
    Aside(Seat),
}

impl Panel {
    pub const ALL: [Panel; 10] = [
        Panel::Toolbar,
        Panel::Left,
        Panel::Dock,
        Panel::Status,
        Panel::Field(Seat::First),
        Panel::Field(Seat::Second),
        Panel::Hand(Seat::First),
        Panel::Hand(Seat::Second),
        Panel::Aside(Seat::First),
        Panel::Aside(Seat::Second),
    ];
    pub const COUNT: usize = Self::ALL.len();

    /// `gui-ctl state` とテストで使う名前。
    pub fn name(self) -> &'static str {
        match self {
            Panel::Toolbar => "toolbar",
            Panel::Left => "left",
            Panel::Dock => "dock",
            Panel::Status => "status",
            Panel::Field(Seat::First) => "field-first",
            Panel::Field(Seat::Second) => "field-second",
            Panel::Hand(Seat::First) => "hand-first",
            Panel::Hand(Seat::Second) => "hand-second",
            Panel::Aside(Seat::First) => "aside-first",
            Panel::Aside(Seat::Second) => "aside-second",
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Panel::Toolbar => 0,
            Panel::Left => 1,
            Panel::Dock => 2,
            Panel::Status => 3,
            Panel::Field(Seat::First) => 4,
            Panel::Field(Seat::Second) => 5,
            Panel::Hand(Seat::First) => 6,
            Panel::Hand(Seat::Second) => 7,
            Panel::Aside(Seat::First) => 8,
            Panel::Aside(Seat::Second) => 9,
        }
    }
}

impl From<Stage> for Panel {
    fn from(stage: Stage) -> Self {
        match stage {
            Stage::Field(seat) => Panel::Field(seat),
            Stage::Hand(seat) => Panel::Hand(seat),
            Stage::Aside(seat) => Panel::Aside(seat),
        }
    }
}

/// キャッシュする子のビューの種類。盤面の外の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pane {
    Toolbar,
    Left,
    Dock,
    Status,
}

impl Pane {
    const ALL: [Pane; 4] = [Pane::Toolbar, Pane::Left, Pane::Dock, Pane::Status];
}

impl From<Pane> for Panel {
    fn from(pane: Pane) -> Self {
        match pane {
            Pane::Toolbar => Panel::Toolbar,
            Pane::Left => Panel::Left,
            Pane::Dock => Panel::Dock,
            Pane::Status => Panel::Status,
        }
    }
}

/// `PlayView` の子のビュー。`PlayView` が生きている間だけ描く。
pub(super) struct PanelView {
    play: WeakEntity<PlayView>,
    pane: Pane,
}

impl Render for PanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = self.pane;
        match self.play.update(cx, |play, cx| play.pane(pane, cx)) {
            Ok(element) => element,
            Err(_) => div().into_any_element(),
        }
    }
}

/// キャッシュする全部の子のビュー。
pub(super) struct Panels {
    views: [Entity<PanelView>; Pane::ALL.len()],
}

impl Panels {
    pub(super) fn new(cx: &mut Context<PlayView>) -> Self {
        let play = cx.weak_entity();
        let views = Pane::ALL.map(|pane| {
            let play = play.clone();
            cx.new(move |_| PanelView { play, pane })
        });
        Self { views }
    }

    pub(super) fn get(&self, pane: Pane) -> &Entity<PanelView> {
        &self.views[pane as usize]
    }

    pub(super) fn all(&self) -> &[Entity<PanelView>] {
        &self.views
    }
}

/// 子のビューの大きさ。
/// 欄の外側の大きさはキャッシュする前の要素と同じにする。
pub(super) fn cached_style(pane: Pane) -> StyleRefinement {
    let style = StyleRefinement::default();
    match pane {
        Pane::Toolbar => style.h(px(TOOLBAR_H)).w_full().flex_none(),
        Pane::Left => style.w(px(LEFT_W)).h_full().flex_none(),
        Pane::Dock => style.h(px(DOCK_H)).w_full().flex_none(),
        Pane::Status => status_style(),
    }
}

/// ステータスバーの左に出す状態の大きさ。枠が空けた所いっぱいに広げる。
pub(super) fn status_style() -> StyleRefinement {
    StyleRefinement::default().size_full()
}

impl PlayView {
    /// 子のビュー1つを描く。[`PanelView::render`] から呼ぶ。
    pub(super) fn pane(&mut self, pane: Pane, cx: &mut Context<Self>) -> AnyElement {
        self.metrics.borrow_mut().count_render(pane.into());
        let Some(screen) = self.screen_data.clone() else {
            return div().into_any_element();
        };
        let ui = Ui {
            palette: cardsim_gui_parts::palette::current(cx),
            labels: self.labels,
            art: self.art.read(cx),
            zoom: 1.,
        };
        match pane {
            Pane::Toolbar => toolbar(ui, &screen, &self.toolbar_input(cx)),
            Pane::Left => left_panel(
                ui,
                &screen,
                self.info_card.as_ref(),
                self.left_tab,
                &self.side_input(cx),
            ),
            Pane::Dock => {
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
                    .child(log_pane(
                        ui,
                        &screen.timeline,
                        [screen.can_back, screen.can_forward],
                        screen.choosing_deck(),
                        &self.log_scroll,
                        &input,
                    ))
                    .into_any_element()
            }
            Pane::Status => {
                let opponent = self.game.as_ref().map_or_else(String::new, |game| {
                    ui.labels.agent_name(game.agent().name())
                });
                status(ui, &screen, &opponent)
            }
        }
    }
}
