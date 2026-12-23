use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cardsim_app::Zone;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, IntoElement, ParentElement, Render, SharedString, WeakEntity, Window,
    div, px,
};

use cardsim_gui_parts::palette;
use cardsim_gui_parts::widgets::CardFrame;

use super::view::{Metrics, PlayView};

/// ドラッグ中にカーソルへ付ける絵の幅。
const PREVIEW_W: f32 = 76.;

/// ドラッグするカードの位置。
#[derive(Clone, Debug)]
pub struct DragCard {
    pub from: Zone,
    pub name: SharedString,
}

/// ドラッグを始める。
/// gpui がドラッグの絵を求めた時点を始まりとして画面の状態を更新し、カーソルに付ける絵を返す。
pub(super) fn start_drag(
    view: &WeakEntity<PlayView>,
    drag: &DragCard,
    metrics: &Rc<RefCell<Metrics>>,
    drag_frames: &Rc<Cell<bool>>,
    cx: &mut App,
) -> Entity<DragPreview> {
    view.update(cx, |view, cx| view.drag_started(drag.from, cx))
        .ok();
    let preview = DragPreview::new(drag.name.clone(), metrics.clone(), drag_frames.clone());
    cx.new(|_| preview)
}

/// ドラッグ中にカーソルに付いて動く絵。描くたびに時刻を記録する（ドラッグ中のフレームの間隔）。
pub struct DragPreview {
    name: SharedString,
    metrics: Rc<RefCell<Metrics>>,
    drag_frames: Rc<Cell<bool>>,
}

impl DragPreview {
    pub(super) fn new(
        name: SharedString,
        metrics: Rc<RefCell<Metrics>>,
        drag_frames: Rc<Cell<bool>>,
    ) -> Self {
        Self {
            name,
            metrics,
            drag_frames,
        }
    }
}

impl Render for DragPreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        // 測定のときだけ毎フレーム描き直させる。実機ではマウスの移動が絵を進める。
        if self.drag_frames.get() {
            window.request_animation_frame();
        }
        let mut metrics = self.metrics.borrow_mut();
        if let Some(started) = metrics.drag_started {
            let at = started.elapsed().as_secs_f64() * 1000.0;
            if let Some(frames) = metrics.drags.last_mut() {
                frames.push(at);
            }
        }
        div()
            .w(px(PREVIEW_W))
            .h(px(48.))
            .rounded(px(6.))
            .border_2()
            .border_color(CardFrame::Picked.color(palette))
            .bg(palette.panel2)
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
