//! 画面を暗くして中央に置くダイアログの箱。
//!
//! 題と ✕、中身、下のボタンの並びを持つ。画面を知らないので、どの画面のダイアログにも使える。
//! 開いている間は後ろの画面を覆い、Esc と ✕ で閉じる。閉じるのは呼ぶ側の `Handler` が決める。

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FocusHandle, IntoElement, KeyDownEvent, MouseButton, ParentElement, Role,
    SharedString, TestSupportExt as _, div, px, relative,
};

use crate::mark::close_mark;
use crate::palette::Palette;
use crate::widgets::{Handler, labelled};

/// 箱の囲みの線の太さ。箱の幅を決めるときに、中身の幅へ足す。
pub const MODAL_FRAME: f32 = 1.;
/// ダイアログの高さの上限（ウィンドウの高さに対する割合）。
const DIALOG_MAX_H: f32 = 0.9;
/// 題の字の大きさ。
const TITLE_TEXT: f32 = 13.;
/// ボタンの高さ。
const BUTTON_H: f32 = 26.;

/// ダイアログの下に並べるボタン。
pub struct ModalButton {
    /// 要素のID。
    pub id: String,
    pub label: String,
    /// 押せるか。偽なら薄くして押せなくする。
    pub enabled: bool,
    /// 右端へ離して置くか（「閉じる」など）。
    pub far: bool,
    pub press: Handler<()>,
}

impl ModalButton {
    /// 押せるボタン。
    pub fn new(id: impl Into<String>, label: impl Into<String>, press: Handler<()>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled: true,
            far: false,
            press,
        }
    }

    /// 押せないときは薄くするボタン。
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// 右端へ離して置くボタン。
    #[must_use]
    pub fn far(mut self) -> Self {
        self.far = true;
        self
    }
}

/// 画面を暗くして中央に置くダイアログ。
///
/// `width` は箱の幅（枠を含む）。画面の領域がそれより狭ければ、領域の幅に縮める。
/// 中身は `width` の枠の内側を基準に呼ぶ側が並べる。箱が縮んだときのはみ出しも呼ぶ側が扱う。
/// `focus` はダイアログのルートが持つフォーカスで、開く側が `window.focus` で当てる。
/// `close` は ✕ と Esc で呼ぶ。`body` の高さは箱の余りまでで、あふれる分は `body` の側でスクロールさせる。
/// 箱は `id` に `-box` を付けたIDを持ち、テストが大きさを測れる。
pub fn modal(
    palette: &'static Palette,
    id: &'static str,
    title: impl Into<SharedString>,
    width: f32,
    focus: &FocusHandle,
    close_label: impl Into<SharedString>,
    close: Handler<()>,
    body: AnyElement,
    buttons: Vec<ModalButton>,
) -> AnyElement {
    let title = title.into();
    let close_label = close_label.into();
    let dismiss = close.clone();
    let buttons = button_row(palette, buttons);
    div()
        .id(id)
        .role(Role::Dialog)
        .aria_label(title.clone())
        .track_focus(focus)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                dismiss(&(), window, cx);
            }
        })
        // 後ろの画面を押せなくする。中のボタンはそれぞれの要素で受ける。
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .occlude()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.overlay)
        .child(
            div()
                .id(format!("{id}-box"))
                .w(px(width))
                .max_w(relative(1.))
                .max_h(relative(DIALOG_MAX_H))
                .flex()
                .flex_col()
                .rounded(px(4.))
                .border(px(MODAL_FRAME))
                .border_color(palette.border)
                .bg(palette.panel)
                .text_color(palette.text)
                .child(
                    h_flex()
                        .flex_none()
                        .h(px(30.))
                        .px(px(10.))
                        .gap(px(8.))
                        .items_center()
                        .border_b_1()
                        .border_color(palette.border)
                        .bg(palette.menu_bar)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(TITLE_TEXT))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .child(title),
                        )
                        .child(close_mark(
                            palette,
                            format!("{id}-close"),
                            close_label,
                            22.,
                            None,
                            close,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .child(body),
                )
                .child(buttons)
                .test_support(),
        )
        .test_support()
        .into_any_element()
}

/// 下のボタンの並び。`far` のボタンの前に伸びる余白を置き、右端へ離す。
fn button_row(palette: &'static Palette, buttons: Vec<ModalButton>) -> AnyElement {
    let mut row = h_flex()
        .flex_none()
        .w_full()
        .gap(px(6.))
        .items_center()
        .px(px(10.))
        .py(px(8.))
        .border_t_1()
        .border_color(palette.border);
    let mut spaced = false;
    for button in buttons {
        if button.far && !spaced {
            row = row.child(div().flex_1());
            spaced = true;
        }
        row = row.child(modal_button(palette, button));
    }
    row.into_any_element()
}

/// 下に並べるボタン1つ。押せないときは薄くする。
fn modal_button(palette: &'static Palette, button: ModalButton) -> AnyElement {
    let press = button.press;
    let styled = labelled(button.id, Role::Button, button.label.clone())
        .h(px(BUTTON_H))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .text_size(px(12.))
        .when(button.enabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .on_click(move |_, window, cx| press(&(), window, cx))
        })
        .when(!button.enabled, |button| button.opacity(0.4))
        .child(button.label);
    styled.test_support().into_any_element()
}
