use gpui_kit::prelude::*;
use gpui_kit::{App, IntoElement, ParentElement, SharedString, Window, div, px};

use crate::palette::Palette;

use super::{ButtonRole, RoleButton};

/// ツールバーのボタンの高さ。
pub const TOOL_H: f32 = 34.;

/// 欄の見出し。
pub fn pane_heading(palette: &'static Palette, text: impl Into<SharedString>) -> gpui_kit::Div {
    div()
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(text.into())
}

/// 控えめな説明の文。
pub fn muted(palette: &'static Palette, text: impl Into<SharedString>) -> gpui_kit::Div {
    div()
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(text.into())
}

/// カード情報の欄の文面の枠。
pub fn text_box(palette: &'static Palette, text: String) -> impl IntoElement {
    div()
        .p(px(8.))
        .rounded(px(5.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .text_size(px(12.))
        .child(text)
}

/// ツールバーの区切り。
pub fn separator(palette: &'static Palette) -> impl IntoElement {
    div().w(px(1.)).h(px(26.)).mx(px(6.)).bg(palette.border)
}

/// ツールバーのボタン。記号を表示し、指定があれば文字を添える。
/// 無効なボタンは薄く描き、観測した要素に `disabled` を付ける。
pub fn tool_button(
    palette: &'static Palette,
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    enabled: bool,
    selected: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    RoleButton::new(palette, id, ButtonRole::Tool { selected }, label)
        .icon(icon)
        .enabled(enabled)
        .on_click(on_click)
}
