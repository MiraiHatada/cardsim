//! 畳める欄の部品：見出しの右の畳むボタンと、畳んだ欄の帯。
//!
//! 欄そのものは呼ぶ側が持ち、ここは開閉の見た目だけを作る。画面を知らないので、どの畳める欄にも使える。
//! 帯は縦書きの名前（文字を1つずつ縦に並べる）と、効いている条件の数の印を持つ。

use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::palette::Palette;
use crate::widgets::Handler;
use crate::widgets::labelled;

/// 帯の幅。
pub const STRIP_W: f32 = 30.;
/// 畳むボタンの記号の大きさ。
const FOLD_TEXT: f32 = 12.;
/// 畳むボタンの高さ。欄の見出しに収める。
const FOLD_H: f32 = 20.;
/// 帯の名前の字の大きさ。
const STRIP_TEXT: f32 = 12.;
/// 帯の名前の行の高さ。字の大きさに近づけて詰める。
const STRIP_LINE: f32 = STRIP_TEXT * 1.1;
/// 帯の数の印の字の大きさ。
const BADGE_TEXT: f32 = 11.;

/// 畳める欄の入力。
#[derive(Clone)]
pub struct FoldInput {
    /// 欄を畳む。
    pub fold: Handler<()>,
    /// 畳んだ帯を開く。
    pub unfold: Handler<()>,
}

/// 欄の見出しの右に置く、畳むボタン。`label` は「«」の記号。
pub fn fold_button(
    palette: &'static Palette,
    id: &'static str,
    label: &str,
    input: &FoldInput,
) -> AnyElement {
    let fold = input.fold.clone();
    labelled(id, Role::Button, label.to_string())
        .flex_none()
        .h(px(FOLD_H))
        .px(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .text_size(px(FOLD_TEXT))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .on_click(move |_, window, cx| fold(&(), window, cx))
        .child(label.to_string())
        .test_support()
        .into_any_element()
}

/// 畳んだ欄の帯に出すもの。
pub struct FoldStrip<'a> {
    /// 縦書きの名前。
    pub name: &'a str,
    /// 開くボタンの記号（「»」）。
    pub unfold: &'a str,
    /// 読み上げの文。
    pub a11y: String,
    /// 効いている条件の数。0なら印を出さない。
    pub count: usize,
}

/// 畳んだ欄の帯。帯のどこを押しても開く。
pub fn fold_strip(
    palette: &'static Palette,
    id: &'static str,
    strip: &FoldStrip<'_>,
    input: &FoldInput,
) -> AnyElement {
    let unfold = input.unfold.clone();
    let badge = (strip.count > 0).then(|| {
        div()
            .px(px(5.))
            .rounded(px(8.))
            .bg(palette.accent)
            .text_color(palette.background)
            .text_size(px(BADGE_TEXT))
            .child(strip.count.to_string())
    });
    labelled(id, Role::Button, strip.a11y.clone())
        .w(px(STRIP_W))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .pt(px(6.))
        .bg(palette.panel2)
        .border_r_1()
        .border_color(palette.border)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .on_click(move |_, window, cx| unfold(&(), window, cx))
        .child(
            div()
                .text_size(px(STRIP_TEXT))
                .text_color(palette.text)
                .child(strip.unfold.to_string()),
        )
        .child(
            v_flex()
                .items_center()
                .gap(px(1.))
                .text_size(px(STRIP_TEXT))
                .line_height(px(STRIP_LINE))
                .text_color(palette.text)
                .children(
                    strip
                        .name
                        .chars()
                        .map(|letter| div().child(letter.to_string())),
                ),
        )
        .children(badge)
        .test_support()
        .into_any_element()
}
