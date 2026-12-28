//! 盤面に重ねる【モード】と【融合】の選択画面に共通の部品。

use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{CARD_RADIUS, Ui};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, Stateful, TestSupportExt as _,
    Window, div, linear_color_stop, linear_gradient,
};

use crate::input::Touch;
use crate::lift::{enlarged, lift_shadow};
use crate::scene::Mark;
use crate::veil::{hold, veil};
use crate::view::at;
use crate::zoom::BOARD_H;

/// 大きく出す札と、選ぶものの並びの中心をそろえる高さ。盤面の真ん中。
pub(crate) const MIDDLE: f32 = BOARD_H / 2.;

/// 押しそこねとみなす余白の幅。【モード】で使う札と選択肢の隙間が埋まる。
pub(crate) const MARGIN: f32 = 18.;

/// 盤面全体を濃さ `depth` で覆う幕。クリックで選択を取り消し、背後の要素には入力を渡さない。
pub(crate) fn backdrop(ui: Ui, id: &'static str, depth: f32, touch: Touch<'_>) -> impl IntoElement {
    let cancel = touch.input.cancel.clone();
    veil(ui, depth)
        .id(id)
        .occlude()
        .on_click(move |_, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            cancel(&(), window, cx);
        })
}

/// `(left, top)` を左上とする幅 `width`、高さ `height` の領域と周囲の余白 `MARGIN`。
/// 余白のクリックは押しそこねとみなし、選択を取り消さない。
/// 広い空きはクリックで取り消せるように、全体を囲わず部品ごとに余白を設ける。
pub(crate) fn quiet_area(
    id: impl Into<ElementId>,
    (left, top): (f32, f32),
    (width, height): (f32, f32),
) -> impl IntoElement {
    let area = at(left - MARGIN, top - MARGIN)
        .id(id)
        .w(unit(width + 2. * MARGIN))
        .h(unit(height + 2. * MARGIN));
    hold(true, area)
}

/// 見出し。左右の端へ向かって透ける帯に載せる。
pub(crate) fn heading(ui: Ui, text: String) -> impl IntoElement {
    let solid = ui.palette.panel2;
    let clear = solid.opacity(0.);
    let half = |angle, left: f32| {
        at(left, 0.).w(unit(120.)).h_full().bg(linear_gradient(
            angle,
            linear_color_stop(clear, 0.),
            linear_color_stop(solid, 1.),
        ))
    };
    at(230., 150.)
        .w(unit(600.))
        .h(unit(36.))
        .child(half(90., 0.))
        .child(at(120., 0.).w(unit(360.)).h_full().bg(solid))
        .child(half(270., 480.))
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(unit(17.))
                .child(text),
        )
}

/// 札を広げて置く場所。
#[derive(Clone, Copy)]
pub(crate) struct Spot {
    /// 等倍の大きさ。
    pub size: (f32, f32),
    pub scale: f32,
    /// 広げた後の左端。
    pub left: f32,
    /// 広げた後の真ん中の高さ。
    pub middle: f32,
}

/// 札 `draw` を `spot` に広げて置く。`draw` に渡す `Ui` の倍率は、広げた分も含む。
pub(crate) fn large(
    ui: Ui,
    id: ElementId,
    spot: Spot,
    draw: impl FnOnce(Ui, ElementId) -> Stateful<Div>,
) -> AnyElement {
    let Spot { size, scale, .. } = spot;
    let ui = Ui {
        zoom: ui.zoom * scale,
        ..ui
    };
    let lift = cardsim_gui_parts::id(format!("lift-{id}"));
    // 広げる要素は中心を動かさないので、広がる分だけ内側に置く。
    let left = spot.left + size.0 * (scale - 1.) / 2.;
    at(left, spot.middle - size.1 / 2.)
        .child(enlarged(
            lift,
            size,
            scale,
            div()
                .rounded(unit(CARD_RADIUS))
                .shadow(lift_shadow(ui, Mark::default()))
                .child(draw(ui, id).test_support())
                .into_any_element(),
        ))
        .into_any_element()
}
