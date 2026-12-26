//! 左の列：上にカード情報、下にプレイ・墓場の一覧。入力は [`SideInput`] で呼び側へ返す。

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::ids;
use cardsim_gui_board::InfoCard;
use cardsim_gui_parts::art::ArtSize;
use cardsim_gui_parts::widgets::{
    ArtBox, Handler, Ui, art, labelled, muted, pane_heading, text_box,
};

use super::screen::PlayScreen;

pub(super) const LEFT_W: f32 = 404.;

/// カード情報の欄の高さ。窓が低ければ縮み、中でスクロールする。
const INFO_H: f32 = 480.;

/// カード情報の欄のカードの絵の幅。
const INFO_ART_W: f32 = 260.;

/// 左の列の部品が呼び側へ返す入力。`PlayView::side_input` が作る。
#[derive(Clone)]
pub(super) struct SideInput {
    /// 左のタブ `usize` 番をクリックした。
    pub select_tab: Handler<usize>,
    /// 一覧の行をクリックした。カード情報の欄に出す。
    pub inspect: Handler<InfoCard>,
}

/// カード情報と、プレイ・墓場のタブ。
pub(super) fn left_panel(
    ui: Ui,
    screen: &PlayScreen,
    info_card: Option<&InfoCard>,
    left_tab: usize,
    input: &SideInput,
) -> AnyElement {
    let palette = ui.palette;
    let me_seat = screen.bottom;
    let op_seat = me_seat.other();
    let labels = ui.labels;

    let mut tabs = h_flex()
        .gap(px(2.))
        .border_b_1()
        .border_color(palette.border);
    for (index, name) in labels.tabs().iter().enumerate() {
        let on = left_tab == index;
        let select_tab = input.select_tab.clone();
        tabs = tabs.child(
            labelled(ids::play_tab(index), Role::Button, name.replace('\n', ""))
                .aria_selected(on)
                .flex_1()
                .min_w_0()
                .px(px(4.))
                .py(px(4.))
                .flex()
                .justify_center()
                .text_size(px(12.))
                .rounded_t(px(4.))
                .when(on, |tab| tab.bg(palette.panel).text_color(palette.text))
                .when(!on, |tab| {
                    tab.text_color(palette.muted)
                        .hover(|style| style.bg(palette.hover))
                })
                .on_click(move |_, window, cx| select_tab(&index, window, cx))
                .child(*name)
                .test_support(),
        );
    }
    let entries: Vec<(Option<u32>, cardsim_app::ListedCardView)> = match left_tab {
        0 | 2 => {
            let seat = if left_tab == 0 { me_seat } else { op_seat };
            screen.plays[seat.index()]
                .iter()
                .map(|played| (Some(played.turn), played.card.clone()))
                .collect()
        }
        _ => {
            let seat = if left_tab == 1 { me_seat } else { op_seat };
            screen.cemetery[seat.index()]
                .iter()
                .map(|card| (None, card.clone()))
                .collect()
        }
    };
    let mut list = v_flex()
        .id(ids::PLAY_LIST)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll();
    if entries.is_empty() {
        list = list.child(muted(palette, labels.no_cards()));
    }
    for (index, (turn, card)) in entries.into_iter().enumerate() {
        let cost = card
            .info
            .as_ref()
            .map_or_else(String::new, |info| info.cost.to_string());
        let info = card.info.clone().map(|info| InfoCard {
            image_key: card.image_key.clone(),
            info,
        });
        let inspect = input.inspect.clone();
        list = list.child(
            labelled(ids::play_list_row(index), Role::ListItem, card.name.clone())
                .flex()
                .gap(px(4.))
                .py(px(3.))
                .border_b_1()
                .border_color(palette.border)
                .text_size(px(12.))
                .hover(|row| row.bg(palette.hover))
                .on_click(move |_, window, cx| {
                    if let Some(card) = &info {
                        inspect(card, window, cx);
                    }
                })
                .child(
                    div()
                        .w(px(30.))
                        .text_color(palette.muted)
                        .child(turn.map_or_else(String::new, |turn| labels.turn_tag(turn))),
                )
                .child(
                    div()
                        .w(px(20.))
                        .flex()
                        .justify_end()
                        .text_color(palette.pp)
                        .child(cost),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(card.name),
                )
                .test_support(),
        );
    }

    v_flex()
        .w(px(LEFT_W))
        .flex_none()
        .h_full()
        .border_r_1()
        .border_color(palette.border)
        .bg(palette.side)
        .child(card_info_panel(ui, info_card))
        .child(
            v_flex()
                .flex_1()
                .min_h(px(120.))
                .p(px(10.))
                .gap(px(4.))
                .child(tabs)
                .child(list),
        )
        .into_any_element()
}

/// 最後にクリックしたカードの情報。
fn card_info_panel(ui: Ui, info_card: Option<&InfoCard>) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let panel = v_flex()
        .id(ids::PLAY_INFO)
        .w_full()
        .h(px(INFO_H))
        .min_h_0()
        .p(px(10.))
        .gap(px(6.))
        .border_b_1()
        .border_color(palette.border)
        .overflow_y_scroll()
        .child(pane_heading(palette, labels.card_info_heading()));
    let Some(card) = info_card else {
        return panel
            .child(muted(palette, labels.card_info_empty()))
            .into_any_element();
    };
    let info = &card.info;
    let follower = info.kind == cardsim_app::CardKind::Follower;
    let picture = art(
        palette,
        ui.art,
        card.image_key.as_deref(),
        ArtSize::Detail,
        ArtBox {
            width: INFO_ART_W,
            height: INFO_ART_W * cardsim_gui_parts::widgets::ART_ASPECT,
            radius: 4.,
        },
    );
    panel
        // 絵が無ければ余白を取らず、最上部に名前を出す。
        .when_some(picture, |panel, picture| {
            panel.child(div().flex().justify_center().child(picture))
        })
        .child(div().text_size(px(15.)).child(info.name.clone()))
        .child(muted(palette, labels.card_kind_cost(info.kind, info.cost)))
        .when(follower, |panel| {
            panel.child(muted(palette, labels.stats_evolved(info.atk, info.life)))
        })
        .when(!info.tribes.is_empty(), |panel| {
            panel.child(muted(palette, labels.tribes(&info.tribes)))
        })
        .when(!info.text.is_empty(), |panel| {
            panel.child(text_box(palette, info.text.clone()))
        })
        .when_some(info.evo_text.clone(), |panel, evo| {
            panel
                .child(muted(palette, labels.evolved_text()))
                .child(text_box(palette, evo))
        })
        .into_any_element()
}
