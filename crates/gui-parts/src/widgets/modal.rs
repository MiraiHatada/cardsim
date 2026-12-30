//! 画面を暗くして中央に置くダイアログの箱。
//!
//! 題と ✕、中身、下のボタンの並びを持つ。画面を知らないので、どの画面のダイアログにも使える。
//! 開いている間は後ろの画面を覆い、Esc と ✕ で閉じる。閉じるのは呼ぶ側の `Handler` が決める。

use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, FocusHandle, IntoElement, KeyDownEvent, MouseButton, ParentElement,
    RenderOnce, Role, SharedString, TestSupportExt as _, Window, div, px, relative,
};

use crate::mark::close_mark;
use crate::palette::Palette;
use crate::widgets::{ButtonRole, Handler, RoleButton};

/// 箱の囲みの線の太さ。箱の幅を決めるときに、中身の幅へ足す。
pub const MODAL_FRAME: f32 = 1.;
/// ダイアログの高さの上限（ウィンドウの高さに対する割合）。
const DIALOG_MAX_H: f32 = 0.9;
/// 題の字の大きさ。
const TITLE_TEXT: f32 = 13.;

/// ダイアログの下に並べるボタン。
pub struct ModalButton {
    /// 要素のID。
    pub id: String,
    pub label: String,
    /// 押せるか。偽なら薄くして押せなくする。
    pub enabled: bool,
    pub role: ButtonRole,
    /// 右端へ離して置くか（「閉じる」など）。
    pub far: bool,
    /// 呼び出し側が指定するフォーカスハンドル。指定がなければボタンが自分で持つ。
    pub focus: Option<FocusHandle>,
    pub press: Handler<()>,
}

impl ModalButton {
    /// 押せるボタン。
    pub fn new(id: impl Into<String>, label: impl Into<String>, press: Handler<()>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            enabled: true,
            role: ButtonRole::Normal,
            far: false,
            focus: None,
            press,
        }
    }

    /// 押せないときは薄くするボタン。
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// 次に進む操作のボタン。
    #[must_use]
    pub fn primary(mut self) -> Self {
        self.role = ButtonRole::Primary;
        self
    }

    /// 取り消せない操作のボタン。
    #[must_use]
    pub fn danger(mut self) -> Self {
        self.role = ButtonRole::Danger;
        self
    }

    /// ボタンのフォーカスハンドルを指定する。
    #[must_use]
    pub fn focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    /// 右端へ離して置くボタン。
    #[must_use]
    pub fn far(mut self) -> Self {
        self.far = true;
        self
    }
}

/// 画面を覆って中央に置く箱。中身の並べ方は呼ぶ側が決める。
///
/// 箱は `id` に `-box` を付けたIDを持ち、テストが大きさを測れる。
/// Tabは箱の中のボタンだけを回り、後ろの画面へは出ない。
#[derive(IntoElement)]
pub(super) struct DialogFrame {
    pub palette: &'static Palette,
    pub id: &'static str,
    /// 支援技術に伝える名前。
    pub name: SharedString,
    /// 箱の幅（枠を含む）。
    pub width: f32,
    pub focus: FocusHandle,
    /// Esc で呼ぶ。
    pub close: Handler<()>,
    /// 後ろの画面を暗くするか。
    pub shaded: bool,
    /// 上から順に並べる要素。
    pub rows: Vec<AnyElement>,
}

impl RenderOnce for DialogFrame {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self {
            palette, id, close, ..
        } = self;
        let layer = div()
            .id(id)
            .role(Role::Dialog)
            .aria_label(self.name)
            // 後ろの画面を押せなくする。中のボタンはそれぞれの要素で受ける。
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .occlude()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .when(self.shaded, |layer| layer.bg(palette.overlay))
            .child(
                div()
                    .id(format!("{id}-box"))
                    .w(px(self.width))
                    .max_w(relative(1.))
                    .max_h(relative(DIALOG_MAX_H))
                    .flex()
                    .flex_col()
                    .rounded(px(4.))
                    .border(px(MODAL_FRAME))
                    .border_color(palette.border)
                    .bg(palette.panel)
                    .text_color(palette.text)
                    .children(self.rows)
                    .test_support(),
            )
            .test_support();
        div()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    close(&(), window, cx);
                }
            })
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(layer)
            .focus_trap(format!("{id}-trap"), &self.focus)
    }
}

/// 画面を暗くして中央に置くダイアログ。題の帯、中身、ボタンの帯を持つ。
#[derive(IntoElement)]
pub struct Modal {
    pub palette: &'static Palette,
    pub id: &'static str,
    pub title: SharedString,
    /// 箱の幅（枠を含む）。画面の領域がそれより狭ければ、領域の幅に縮める。
    /// 中身はこの枠の内側を基準に呼ぶ側が並べる。箱が縮んだときのはみ出しも呼ぶ側が扱う。
    pub width: f32,
    /// ダイアログを開く側が `window.focus` でダイアログ全体か中のボタンにフォーカスを当てる。
    pub focus: FocusHandle,
    pub close_label: SharedString,
    /// ✕ と Esc で呼ぶ。
    pub close: Handler<()>,
    /// 中身。高さは箱の余りまでで、あふれる分は中身の側でスクロールさせる。
    pub body: AnyElement,
    pub buttons: Vec<ModalButton>,
}

impl RenderOnce for Modal {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { palette, id, .. } = self;
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(self.body);
        let buttons = button_row(palette, self.buttons)
            .px(px(10.))
            .py(px(8.))
            .border_t_1()
            .border_color(palette.border);
        DialogFrame {
            palette,
            id,
            name: self.title.clone(),
            width: self.width,
            focus: self.focus,
            close: self.close.clone(),
            // 確認のダイアログが上に重なっている間は、そちらだけが暗くする。二重に暗くすると後ろが見えない。
            shaded: !window.has_active_prompt(),
            rows: vec![
                title_bar(palette, id, self.title, self.close_label, self.close),
                body.into_any_element(),
                buttons.into_any_element(),
            ],
        }
    }
}

/// 題と✕の帯。
fn title_bar(
    palette: &'static Palette,
    id: &str,
    title: SharedString,
    close_label: SharedString,
    close: Handler<()>,
) -> AnyElement {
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
        ))
        .into_any_element()
}

/// 下のボタンの並び。最初の `far` の手前に余白を入れ、そこから先のボタンを右に寄せる。外側の余白は呼び出し側で決める。
pub(super) fn button_row(palette: &'static Palette, buttons: Vec<ModalButton>) -> Div {
    let mut row = h_flex().flex_none().w_full().gap(px(6.)).items_center();
    let mut spaced = false;
    for button in buttons {
        if button.far && !spaced {
            row = row.child(div().flex_1());
            spaced = true;
        }
        let press = button.press;
        row = row.child(
            RoleButton::new(palette, button.id, button.role, button.label)
                .enabled(button.enabled)
                .focus(button.focus)
                .on_click(move |_, window, cx| press(&(), window, cx)),
        );
    }
    row
}
