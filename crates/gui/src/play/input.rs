//! 部品へ渡す入力の配線。部品が返す値を `PlayView` の操作へつなぐ。
//!
//! 部品は `PlayView` を読まないので、`cx.listener` で作った関数をここで束ねて渡す。

use std::rc::Rc;

use cardsim_app::{Action, Button as GameButton, Zone};
use gpui_kit::Context;

use crate::widgets::Handler;

use super::board::BoardInput;
use super::chrome::ChromeInput;
use super::dock::DockInput;
use super::drag::start_drag;
use super::setup::{SetupChange, SetupInput};
use super::side::SideInput;
use super::view::{InfoCard, Nav, PlayView};

impl PlayView {
    /// 盤面の部品（場・手札・リーダー）へ渡す入力。
    pub(super) fn board_input(&self, cx: &Context<Self>) -> BoardInput {
        let view = cx.entity().downgrade();
        let metrics = self.metrics.clone();
        let drag_frames = self.drag_frames.clone();
        BoardInput {
            inspect: self.inspect_input(cx),
            press: Rc::new(cx.listener(|this, zone: &Zone, _, cx| this.press_zone(*zone, cx))),
            drop: Rc::new(cx.listener(|this, &(from, onto): &(Zone, Zone), _, cx| {
                this.dropped(from, onto, cx);
            })),
            drag: Rc::new(move |card, _, cx| start_drag(&view, card, &metrics, &drag_frames, cx)),
        }
    }

    /// 場の行とカードの外をクリックしたときの選択の解除。
    pub(super) fn cancel_selection_input(&self, cx: &Context<Self>) -> Handler<()> {
        Rc::new(cx.listener(|this, (): &(), _, cx| this.cancel_selection(cx)))
    }

    /// 下の欄の部品（指せる手・対戦ログ）へ渡す入力。
    pub(super) fn dock_input(&self, cx: &Context<Self>) -> DockInput {
        DockInput {
            hover: Rc::new(cx.listener(|this, action: &Option<Action>, _, cx| {
                this.hover_action(*action, cx);
            })),
            press: Rc::new(cx.listener(|this, action: &Action, _, cx| {
                this.press_action(*action, cx);
            })),
            button: Rc::new(cx.listener(
                |this, &(button, action): &(GameButton, Option<Action>), _, cx| {
                    this.press_button(button, action, cx);
                },
            )),
            go_to: Rc::new(cx.listener(|this, index: &usize, _, cx| {
                this.go_to(*index, cx);
            })),
            navigate: self.navigate_input(cx),
        }
    }

    /// 再生の操作（最初・前・次・最後）。ツールバーとログの欄の下が使う。
    pub(super) fn navigate_input(&self, cx: &Context<Self>) -> Handler<Nav> {
        Rc::new(cx.listener(|this, nav: &Nav, _, cx| this.navigate(*nav, cx)))
    }

    /// 外枠の部品（メニューバー・ツールバー）へ渡す入力。
    pub(super) fn chrome_input(&self, cx: &Context<Self>) -> ChromeInput {
        ChromeInput {
            toggle: Rc::new(cx.listener(|this, index: &usize, window, cx| {
                this.toggle_menu(*index, window, cx);
            })),
            hover_open: Rc::new(cx.listener(|this, index: &usize, window, cx| {
                if this.menu_open.is_some() && this.menu_open != Some(*index) {
                    this.open_menu(*index, window, cx);
                }
            })),
            navigate: self.navigate_input(cx),
            new_game: Rc::new(cx.listener(|this, (): &(), window, cx| this.new_game(window, cx))),
            save: Rc::new(cx.listener(|this, (): &(), _, cx| this.save(cx))),
            end_turn: Rc::new(cx.listener(|this, (): &(), _, cx| this.end_turn(cx))),
            toggle_hidden: Rc::new(cx.listener(|this, (): &(), _, cx| {
                let show = !this.show_hidden;
                this.set_show_hidden(show, cx);
            })),
        }
    }

    /// 左右の欄の部品（左のタブと一覧・カード情報）へ渡す入力。
    pub(super) fn side_input(&self, cx: &Context<Self>) -> SideInput {
        SideInput {
            select_tab: Rc::new(cx.listener(|this, tab: &usize, _, cx| {
                this.set_left_tab(*tab, cx);
            })),
            inspect: self.inspect_input(cx),
        }
    }

    /// カードをクリックしたときに右の欄へ出す。
    fn inspect_input(&self, cx: &Context<Self>) -> Handler<InfoCard> {
        Rc::new(cx.listener(|this, card: &InfoCard, _, cx| {
            this.show_info(card.image_key.clone(), Some(card.info.clone()), cx);
        }))
    }

    /// 始める前の画面の部品へ渡す入力。
    pub(super) fn setup_input(&self, cx: &Context<Self>) -> SetupInput {
        SetupInput {
            change: Rc::new(cx.listener(|this, change: &SetupChange, _, cx| {
                let mut config = this.config.clone();
                change.apply(&mut config);
                this.set_config(config, cx);
            })),
            start: Rc::new(cx.listener(|this, (): &(), _, cx| this.start(cx))),
        }
    }
}
