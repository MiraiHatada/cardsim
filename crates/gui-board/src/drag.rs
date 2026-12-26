use cardsim_app::Zone;
use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::CardFrame;
use gpui_kit::prelude::*;
use gpui_kit::{Context, IntoElement, ParentElement, Render, SharedString, Window, div, px};

/// ドラッグ中にカーソルへ付ける絵の幅。
const PREVIEW_W: f32 = 76.;

/// ドラッグするカードの位置と名前。
#[derive(Clone, Debug)]
pub struct DragCard {
    pub from: Zone,
    pub name: SharedString,
}

/// ドラッグ中にカーソルに付いて動く絵。
pub struct DragPreview {
    name: SharedString,
    drawn: Box<dyn Fn(&mut Window)>,
}

impl DragPreview {
    /// 画面側でフレームの間隔を測れるように、絵を描くたびに `drawn` を呼ぶ。
    pub fn new(name: SharedString, drawn: impl Fn(&mut Window) + 'static) -> Self {
        Self {
            name,
            drawn: Box::new(drawn),
        }
    }
}

impl Render for DragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        (self.drawn)(window);
        div()
            .w(px(PREVIEW_W))
            .h(px(48.))
            .rounded(px(6.))
            .border_2()
            .border_color(CardFrame::Picked.color(palette))
            .bg(palette.card)
            .opacity(0.9)
            .flex()
            .items_center()
            .justify_center()
            .p(px(4.))
            .text_size(px(11.))
            .text_color(palette.text)
            .child(self.name.clone())
    }
}
