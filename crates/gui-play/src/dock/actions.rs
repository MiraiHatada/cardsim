//! 下の左の欄：指せる手。入力は [`DockInput`] で呼び側へ返す。

use cardsim_app::Button as GameButton;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::ids;
use cardsim_gui_parts::widgets::{Ui, labelled, pane_heading};

use super::super::screen::PlayScreen;
use super::DockInput;

const ACTIONS_W: f32 = 300.;

/// 下の左：指せる手。カードを選んでいればそのカードの行動、選んでいなければ合法手のすべて。
pub(crate) fn actions_pane(ui: Ui, screen: &PlayScreen, input: &DockInput) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let mut controls = v_flex().gap(px(6.));
    if let Some(prompt) = &screen.mode {
        controls = controls.child(
            div()
                .text_size(px(13.))
                .text_color(palette.header)
                .child(labels.mode_prompt(&prompt.card_name)),
        );
    }
    if let Some((seat, _)) = screen.mulligan {
        controls = controls.child(
            div()
                .text_size(px(13.))
                .text_color(palette.header)
                .child(labels.mulligan_prompt(seat)),
        );
    }
    let (heading, entries) = if screen.selected_actions.is_empty() {
        (labels.playable(screen.actions.len()), &screen.actions)
    } else {
        (
            labels.selected_actions().to_string(),
            &screen.selected_actions,
        )
    };
    let mut list = v_flex()
        .id(ids::PLAY_ACTIONS)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(2.));
    {
        for (index, entry) in entries.iter().enumerate() {
            let action = entry.action;
            let (hover, press) = (input.hover.clone(), input.press.clone());
            list = list.child(
                labelled(
                    ids::play_action(index),
                    Role::Button,
                    entry.description.clone(),
                )
                .px(px(8.))
                .py(px(3.))
                .rounded(px(4.))
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|row| row.bg(palette.hover))
                .on_hover(move |hovered: &bool, window, cx| {
                    hover(&hovered.then_some(action), window, cx);
                })
                .on_click(move |_, window, cx| press(&action, window, cx))
                .child(entry.description.clone())
                .test_support(),
            );
        }
    }
    let mut buttons = h_flex().gap(px(6.)).flex_wrap();
    for &(button, action) in &screen.buttons {
        let label = labels.button(button, screen.mode.as_ref());
        let mut widget = Button::new(ids::play_button(button)).small().label(label);
        if matches!(button, GameButton::EndTurn | GameButton::Mulligan) {
            widget = widget.primary();
        }
        let press = input.button.clone();
        buttons = buttons.child(widget.on_click(move |_, window, cx| {
            press(&(button, action), window, cx);
        }));
    }
    v_flex()
        .w(px(ACTIONS_W))
        .flex_none()
        .h_full()
        .p(px(8.))
        .gap(px(6.))
        .border_r_1()
        .border_color(palette.border)
        .child(pane_heading(palette, heading))
        .child(controls)
        .child(list.role(Role::List).test_support())
        .child(buttons)
        .into_any_element()
}
