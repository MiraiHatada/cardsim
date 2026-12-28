//! 対象などを選んでいる途中に、盤面を暗くする幕。
//!
//! 選択に使わない部品を幕で覆う。場と手札は幕の上に描き、選べない札だけに1枚ずつ同じ幕を重ねる。
//! 暗い所をクリックすると、盤面の余白をクリックしたときと同じく選択を取り消す。

use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{CARD_RADIUS, Ui};
use gpui_kit::prelude::*;
use gpui_kit::{Div, IntoElement, Stateful, div};

/// 幕の濃さ。場が読める程度に留める。
pub(crate) const VEIL: f32 = 0.62;
/// 盤面がうっすら見えるだけの濃さ。大きく並べた札の後ろに敷く。
pub(crate) const DEEP: f32 = 0.8;

/// 盤面の全体を覆う幕。倍率を掛けた盤面の外の余白まで届かせる。
pub(crate) fn veil(ui: Ui, depth: f32) -> Div {
    div()
        .absolute()
        .left(unit(-1000.))
        .right(unit(-1000.))
        .top(unit(-200.))
        .bottom(unit(-200.))
        .bg(ui.palette.veil.opacity(depth))
}

/// 札1枚に重ねる幕。
pub(crate) fn card_veil(ui: Ui, top: f32, size: (f32, f32)) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .top(unit(top))
        .w(unit(size.0))
        .h(unit(size.1))
        .rounded(unit(CARD_RADIUS))
        .bg(ui.palette.veil.opacity(VEIL))
}

/// 選択中（`on`）も明るく残す部品。クリックが背後の幕に届いて選択を取り消さないようにする。
pub(crate) fn hold(on: bool, element: Stateful<Div>) -> Stateful<Div> {
    element.when(on, |element| {
        element.on_click(|_, _, cx| cx.stop_propagation())
    })
}
