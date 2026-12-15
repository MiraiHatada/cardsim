use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, IntoElement, ParentElement, Role, SharedString, TestSupportExt as _, Window, div, px,
};

use crate::palette::Palette;

use super::labelled;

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
    label: Option<&'static str>,
    enabled: bool,
    selected: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let name = label.map_or_else(|| icon.to_string(), |label| format!("{icon} {label}"));
    labelled(id, Role::Button, name)
        .h(px(TOOL_H))
        .min_w(px(TOOL_H))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(4.))
        .border_1()
        .border_color(if selected {
            palette.border
        } else {
            palette.border_none
        })
        .text_size(px(13.))
        .when(selected, |button| button.bg(palette.panel))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover).border_color(palette.border))
                .on_click(on_click)
        })
        .when(!enabled, |button| button.opacity(0.4))
        .child(div().text_color(palette.tool_icon).child(icon))
        .when_some(label, gpui_kit::ParentElement::child)
        .test_support()
        .a11y_disabled(!enabled)
}
