use crate::ids;
use cardsim_app::Zone;
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::CardFrame;
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, IntoElement, ParentElement, Render, SharedString, TestSupportExt as _, Window, div, px,
};

/// ドラッグ中にカーソルへ付ける絵の、等倍での幅。
const PREVIEW_W: f32 = 76.;

/// ドラッグするカードの位置と名前と、盤面の倍率。カーソルに付く絵は盤面の外で描くので、倍率を持ち運ぶ。
#[derive(Clone, Debug)]
pub struct DragCard {
    pub from: Zone,
    pub name: SharedString,
    pub scale: f32,
}

/// ドラッグ中にカーソルに付いて動く絵。
pub struct DragPreview {
    name: SharedString,
    scale: f32,
    drawn: Box<dyn Fn(&mut Window)>,
}

impl DragPreview {
    /// 画面側でフレームの間隔を測れるように、絵を描くたびに `drawn` を呼ぶ。
    pub fn new(card: &DragCard, drawn: impl Fn(&mut Window) + 'static) -> Self {
        Self {
            name: card.name.clone(),
            scale: card.scale,
            drawn: Box::new(drawn),
        }
    }
}

impl Render for DragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        (self.drawn)(window);
        let at_scale = |value: f32| px(value * self.scale);
        div()
            .id(ids::DRAG_PREVIEW)
            .w(at_scale(PREVIEW_W))
            .h(at_scale(48.))
            .rounded(at_scale(6.))
            .border(at_scale(2.))
            .border_color(CardFrame::Picked.color(palette))
            .bg(palette.card)
            .opacity(0.9)
            .flex()
            .items_center()
            .justify_center()
            .p(at_scale(4.))
            .text_size(at_scale(11.))
            .text_color(palette.text)
            .child(self.name.clone())
            .test_support()
    }
}
