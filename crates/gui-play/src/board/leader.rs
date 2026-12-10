//! リーダーの表示。攻撃の行き先としてクリックでき、カードを落とせる。入力は [`BoardInput`] で返す。

use cardsim_app::{Seat, Zone};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::ids;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Ui, labelled};

use super::super::screen::PlayScreen;
use super::{BoardInput, droppable, pulse};

/// `seat` のリーダー。
pub(crate) fn leader_panel(
    ui: Ui,
    screen: &PlayScreen,
    seat: Seat,
    input: &BoardInput,
) -> AnyElement {
    let palette = ui.palette;
    let view = screen.board.seat(seat);
    let zone = Zone::leader(seat);
    let lines = ui.labels.leader(view, &screen.players[seat.index()]);
    let summary = ui.labels.summary(&lines);
    let mark = screen.mark(zone);
    let press = input.press.clone();
    // 数は左のプレイヤーの表にあるので、ここは体力と席だけ。攻撃の行き先としてクリックでき、カードを落とせる。
    let mut panel = labelled(ids::leader(seat), Role::Group, summary)
        .pl(px(4.))
        .pr(px(12.))
        .py(px(4.))
        .rounded(px(36.))
        .border_2()
        .border_color(if mark.hovered || mark.target {
            palette.target
        } else if view.active {
            palette.accent
        } else {
            palette.border
        })
        .bg(if view.active {
            palette.panel_active
        } else {
            palette.panel
        })
        .flex()
        .gap(px(8.))
        .items_center()
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            press(&zone, window, cx);
        });
    panel = droppable(ui, panel, screen.droppers(zone), zone, input);
    panel = panel
        .child(life_badge(palette, view.life, view.max_life))
        .child(
            v_flex()
                .text_size(px(12.))
                .child(
                    div()
                        .text_color(if view.active {
                            palette.accent
                        } else {
                            palette.text
                        })
                        .child(ui.labels.leader_title(seat == screen.bottom)),
                )
                .child(div().text_color(palette.muted).child(ui.labels.seat(seat))),
        );
    if mark.target {
        panel = panel.child(pulse(
            palette,
            format!("pulse-leader-{}", ids::seat(seat)),
            8.,
        ));
    }
    panel.test_support().into_any_element()
}

/// リーダーの体力の丸い印。
fn life_badge(palette: &'static Palette, life: i32, max_life: i32) -> impl IntoElement {
    v_flex()
        .size(px(58.))
        .rounded_full()
        .border_2()
        .border_color(palette.life)
        .items_center()
        .justify_center()
        .child(
            div()
                .text_size(px(24.))
                .text_color(palette.life)
                .child(life.to_string()),
        )
        .child(
            div()
                .text_size(px(10.))
                .text_color(palette.muted)
                .child(format!("/{max_life}")),
        )
}
