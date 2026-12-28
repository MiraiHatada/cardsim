//! 盤面に重ねる【モード】の選択肢。
//!
//! 場のカードは選ばないので盤面全体を暗くし、使う札を大きく出してその横に選択肢を縦に並べる。

use cardsim_app::{HandView, ModeOption, ModePrompt};
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{
    BOARD_W, CARD_H, CardFrame, CardSize, HAND_H, HAND_W, Ui, labelled,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::hand::{STAT_RIGHT, hand_card};
use crate::ids;
use crate::input::Touch;
use crate::overlay::{MARGIN, MIDDLE, Spot, backdrop, heading, large, quiet_area};
use crate::row::field_card;
use crate::scene::BoardScene;
use crate::veil::{VEIL, hold};
use crate::view::at;

/// 使う札の左端と幅。
const CARD_LEFT: f32 = 190.;
const CARD_W: f32 = 175.;
/// 選択肢の列の左端と幅。
const LEFT: f32 = 400.;
const WIDTH: f32 = 470.;
const OPTION_H: f32 = 62.;
const GAP: f32 = 16.;

/// 【モード】の場面。暗い所のクリックは選択をやめ、選択肢の間と使う札のクリックは何もしない。
pub(crate) fn mode_layer(
    ui: Ui,
    scene: &BoardScene,
    prompt: &ModePrompt,
    touch: Touch<'_>,
) -> AnyElement {
    let picked = prompt.modes.iter().filter(|mode| mode.picked).count();
    let options = div()
        .id("board-modes")
        .w_full()
        .p(unit(MARGIN))
        .flex()
        .flex_col()
        .gap(unit(GAP))
        .children(prompt.modes.iter().map(|mode| option(ui, mode, touch)));
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(backdrop(ui, "board-mode-veil", VEIL, touch))
        .child(heading(ui, ui.labels.mode_heading(prompt.count, picked)))
        .child(quiet_area(
            "board-mode-card-area",
            (CARD_LEFT, MIDDLE - CARD_W * HAND_H / HAND_W / 2.),
            (CARD_W, CARD_W * HAND_H / HAND_W),
        ))
        .children(used_card(ui, scene))
        .child(
            // 並びの上と下は、クリックが後ろの幕に届くように何も受けない。
            at(LEFT - MARGIN, 0.)
                .w(unit(WIDTH + 2. * MARGIN))
                .h(unit(MIDDLE * 2.))
                .flex()
                .items_center()
                .child(hold(true, options)),
        )
        .into_any_element()
}

/// 使う札。プレイした札か、場で【進化時】や【アクト】を使っている札。
fn used_card(ui: Ui, scene: &BoardScene) -> Option<AnyElement> {
    if let Some(playing) = &scene.playing {
        let card = HandView::FaceUp(playing.card.clone());
        let id = ids::playing(playing.seat);
        return Some(large(ui, id, spot((HAND_W, HAND_H)), |ui, id| {
            let size = CardSize::hand(HAND_W, STAT_RIGHT);
            hold(
                true,
                hand_card(ui, id, &card, size, CardFrame::Plain, false),
            )
        }));
    }
    let (card, seat) = (scene.acting.as_ref()?, scene.marks.using?.seat);
    let size = CardSize::tile(BOARD_W);
    Some(large(
        ui,
        ids::playing(seat),
        spot((BOARD_W, CARD_H)),
        |ui, id| hold(true, field_card(ui, id, card, size, CardFrame::Plain)),
    ))
}

/// 使う札の位置と倍率。元の大きさ `size` から幅 `CARD_W` に拡大する。
fn spot(size: (f32, f32)) -> Spot {
    Spot {
        size,
        scale: CARD_W / size.0,
        left: CARD_LEFT,
        middle: MIDDLE,
    }
}

/// どの選択肢も押せるので枠は目立たせず、選んだものだけ青くする。もう一度押すと外れる。
fn option(ui: Ui, mode: &ModeOption, touch: Touch<'_>) -> impl IntoElement {
    let palette = ui.palette;
    let press = touch.press_mode(mode.index);
    labelled(ids::mode(mode.index), Role::Button, mode.text.clone())
        .w_full()
        .min_h(unit(OPTION_H))
        .px(unit(16.))
        .py(unit(10.))
        .flex()
        .items_center()
        .gap(unit(12.))
        .border(unit(2.))
        .rounded(unit(6.))
        .bg(palette.panel2)
        .text_size(unit(16.))
        .line_height(unit(24.))
        .border_color(if mode.picked {
            palette.accent
        } else {
            palette.button_border
        })
        .child(div().flex_1().min_w(px(0.)).child(mode.text.clone()))
        .when_some(press, |option, press| {
            option
                // ホバーの色は半透明なので、後ろの札が透けないように地の色へ重ねる。
                .hover(|option| option.bg(palette.panel2.blend(palette.hover)))
                .on_click(press)
        })
        .test_support()
}
