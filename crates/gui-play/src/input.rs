//! 部品へ渡す入力の配線。部品が返す値を `PlayView` の操作へつなぐ。
//!
//! 部品は `PlayView` を読まないので、`cx.listener` で作った関数をここで束ねて渡す。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cardsim_app::{
    Action, AgentKind, Button as GameButton, CrestKey, DeckId, Environment, FormatWord, GameForm,
    Seat, TurnOrder, Zone,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, WeakEntity};

use cardsim_gui_board::{BoardInput, DragCard, DragPreview};
use cardsim_gui_parts::widgets::{Handler, InfoCard};

use super::dock::DockInput;
use super::setup::{Picker, SetupInput};
use super::side::SideInput;
use super::toolbar::ToolbarInput;
use super::view::{Metrics, Nav, PlayView};

impl PlayView {
    /// 盤面から入力を受け取るコールバック。盤面の作成時にだけ用意する。
    pub(super) fn board_input(
        metrics: &Rc<RefCell<Metrics>>,
        drag_frames: &Rc<Cell<bool>>,
        cx: &Context<Self>,
    ) -> BoardInput {
        let view = cx.entity().downgrade();
        let (metrics, drag_frames) = (metrics.clone(), drag_frames.clone());
        BoardInput {
            inspect: Rc::new(cx.listener(|this, (zone, card): &(Zone, InfoCard), _, cx| {
                this.read_card(*zone, card, cx);
            })),
            inspect_crest: Rc::new(cx.listener(
                |this, (key, card): &(CrestKey, InfoCard), _, cx| this.read_crest(*key, card, cx),
            )),
            press: Rc::new(cx.listener(|this, zone: &Zone, _, cx| this.press_zone(*zone, cx))),
            drop: Rc::new(cx.listener(|this, &(from, onto): &(Zone, Zone), _, cx| {
                this.dropped(from, onto, cx);
            })),
            drag: Rc::new(move |card, _, cx| start_drag(&view, card, &metrics, &drag_frames, cx)),
            cancel: Rc::new(cx.listener(|this, (): &(), _, cx| this.cancel_selection(cx))),
            end_turn: Rc::new(cx.listener(|this, (): &(), _, cx| this.end_turn(cx))),
            latest: Rc::new(cx.listener(|this, (): &(), _, cx| this.navigate(Nav::Last, cx))),
            extra_pp: Rc::new(cx.listener(|this, (): &(), _, cx| this.toggle_extra_pp(cx))),
            card_action: Rc::new(cx.listener(|this, &action: &Action, _, cx| {
                this.press_action(action, cx);
            })),
            mode: Rc::new(cx.listener(|this, &index: &usize, _, cx| this.press_mode(index, cx))),
            fuse: Rc::new(cx.listener(|this, (): &(), _, cx| this.decide_fusion(cx))),
            mulligan_inspect: Rc::new(cx.listener(
                |this, (seat, card): &(Seat, InfoCard), _, cx| {
                    this.show_mulligan_info(*seat, card, cx);
                },
            )),
            mulligan_swap: Rc::new(cx.listener(
                |this, &(seat, column, swap): &(Seat, usize, bool), _, cx| {
                    this.set_mulligan_swap(seat, column, swap, cx);
                },
            )),
            mulligan_decide: Rc::new(cx.listener(|this, &seat: &Seat, _, cx| {
                this.decide_mulligan(seat, cx);
            })),
        }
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

    /// ツールバーへ渡す入力。
    pub(super) fn toolbar_input(&self, cx: &Context<Self>) -> ToolbarInput {
        ToolbarInput {
            navigate: self.navigate_input(cx),
            // タブの並びへの頼みは、フォーカスのある所から届く action で送る。
            new_game: Rc::new(cx.listener(|this, (): &(), window, cx| {
                this.focus.dispatch_action(&crate::NewGame, window, cx);
            })),
            save: Rc::new(cx.listener(|this, (): &(), _, cx| this.save(cx))),
            end_turn: Rc::new(cx.listener(|this, (): &(), _, cx| this.end_turn(cx))),
            toggle_hidden: Rc::new(cx.listener(|this, (): &(), _, cx| this.toggle_show_hidden(cx))),
            can_toggle_hidden: self.can_toggle_hidden(),
        }
    }

    /// 左の列の部品（タブと一覧）へ渡す入力。
    pub(super) fn side_input(&self, cx: &Context<Self>) -> SideInput {
        SideInput {
            select_tab: Rc::new(cx.listener(|this, tab: &usize, _, cx| {
                this.set_left_tab(*tab, cx);
            })),
            inspect: Self::inspect_input(cx),
        }
    }

    /// 左の一覧の行をクリックしたときにカード情報の欄へ出す。
    fn inspect_input(cx: &Context<Self>) -> Handler<InfoCard> {
        Rc::new(cx.listener(|this, card: &InfoCard, _, cx| {
            this.read_listed(card, cx);
        }))
    }

    /// 始める前の画面の部品へ渡す入力。
    pub(super) fn setup_input(&self, cx: &Context<Self>) -> SetupInput {
        SetupInput {
            open: Rc::new(
                cx.listener(|this, &(picker, open): &(Picker, bool), window, cx| {
                    this.set_picker(picker, open, window, cx);
                }),
            ),
            pick_deck: Rc::new(cx.listener(|this, &(side, deck): &(usize, DeckId), _, cx| {
                this.pick_deck(side, deck, cx);
            })),
            pick_agent: Rc::new(cx.listener(|this, agent: &AgentKind, _, cx| {
                this.pick_agent(*agent, cx);
            })),
            toggle_unusable: Rc::new(cx.listener(|this, (): &(), _, cx| this.toggle_unusable(cx))),
            swap: Rc::new(cx.listener(|this, (): &(), _, cx| this.swap_decks(cx))),
            form: Rc::new(cx.listener(|this, form: &GameForm, _, cx| {
                this.set_game_form(*form, cx);
            })),
            turn_order: Rc::new(cx.listener(|this, order: &TurnOrder, _, cx| {
                this.set_turn_order(*order, cx);
            })),
            reroll: Rc::new(cx.listener(|this, (): &(), window, cx| this.reroll_seed(window, cx))),
            format: Rc::new(cx.listener(|this, format: &FormatWord, _, cx| {
                this.set_setup_format(*format, cx);
            })),
            environment: Rc::new(cx.listener(|this, environment: &Environment, _, cx| {
                this.set_environment(*environment, cx);
            })),
            start: Rc::new(cx.listener(|this, (): &(), _, cx| this.start(cx))),
            import: Rc::new(cx.listener(|this, (): &(), _, cx| this.choose_deck_file(cx))),
        }
    }
}

/// ドラッグを始める。
/// gpui がカーソルに付ける絵を要求した時点でドラッグ開始を記録し、絵を返す。
/// フレーム間隔を測るため、絵を描くたびにドラッグ開始からの経過時間を記録する。
fn start_drag(
    view: &WeakEntity<PlayView>,
    drag: &DragCard,
    metrics: &Rc<RefCell<Metrics>>,
    drag_frames: &Rc<Cell<bool>>,
    cx: &mut App,
) -> Entity<DragPreview> {
    view.update(cx, |view, cx| view.drag_started(drag.from, cx))
        .ok();
    let (metrics, drag_frames) = (metrics.clone(), drag_frames.clone());
    let preview = DragPreview::new(drag, move |window| {
        // 計測時だけ毎フレーム描き直す。通常はマウスの移動に合わせて描き直す。
        if drag_frames.get() {
            window.request_animation_frame();
        }
        metrics.borrow_mut().drag_drawn();
    });
    cx.new(|_| preview)
}
