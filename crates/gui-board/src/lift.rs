//! 使用中の札や選択の対象を浮かせる要素。

use std::time::Duration;

use cardsim_app::Zone;
use cardsim_gui_parts::unit::{REM, unit};
use cardsim_gui_parts::widgets::{CARD_RADIUS, Ui};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, BoxShadow, Corners, Element, ElementId,
    GlobalElementId, Hsla, InspectorElementId, LayoutId, MouseMoveEvent, Pixels, Style,
    TestSupportExt as _, Window, black, div, point, px, size,
};

use crate::ids;
use crate::scene::Mark;

/// 浮くのにかける時間。
const APPEAR: Duration = Duration::from_millis(120);
/// 浮いた札の倍率。幅の広い超進化は、横へ広がる量を普通の札にそろえる。
pub(crate) const GROWN: f32 = 1.05;
pub(crate) const GROWN_WIDE: f32 = 1.03;

fn ease_out(t: f32) -> f32 {
    1. - (1. - t) * (1. - t)
}

/// 札を、中心を動かさずに広げて描く要素。まわりの札の場所は変えない。
///
/// 浮いていない札も必ずこれで包む。途中で外すと子要素までのIDの並びが変わり、押している状態が失われる。
pub(crate) struct Lifted {
    id: ElementId,
    /// 等倍の大きさ。
    size: (f32, f32),
    /// 浮き切ったときの倍率。浮かせないなら1。
    scale: f32,
    /// 広がる動きを見せず、初めから `scale` で描くか。
    at_once: bool,
    /// マウスが札の上にある間だけ浮かせるなら、札の上に空けてある高さ。
    pointed_below: Option<f32>,
    child: Option<AnyElement>,
}

pub(crate) fn lifted(id: ElementId, size: (f32, f32), scale: f32, child: AnyElement) -> Lifted {
    Lifted {
        id,
        size,
        scale,
        at_once: false,
        pointed_below: None,
        child: Some(child),
    }
}

/// マウスが札の上にある間だけ `scale` 倍に浮く札。ドラッグ中も同じ。`above` は、大きさのうち札の上に空けてある高さ。
pub(crate) fn lifted_while_pointed(
    id: ElementId,
    size: (f32, f32),
    above: f32,
    scale: f32,
    child: AnyElement,
) -> Lifted {
    Lifted {
        pointed_below: Some(above),
        ..lifted(id, size, scale, child)
    }
}

/// 拡大前の札の範囲と、その範囲にカーソルがあるか。
pub(crate) struct Pointed {
    card: Bounds<Pixels>,
    over: bool,
}

/// `bounds` から上の `above` を除いた、札の範囲。
fn below(bounds: Bounds<Pixels>, above: Pixels) -> Bounds<Pixels> {
    Bounds::from_corners(
        point(bounds.left(), bounds.top() + above),
        bounds.bottom_right(),
    )
}

/// 初めから `scale` 倍で描く札。字も枠も同じ倍率になる。
pub(crate) fn enlarged(id: ElementId, size: (f32, f32), scale: f32, child: AnyElement) -> Lifted {
    Lifted {
        at_once: true,
        ..lifted(id, size, scale, child)
    }
}

impl Element for Lifted {
    type RequestLayoutState = ();
    type PrepaintState = (AnyElement, Pixels, Bounds<Pixels>, Option<Pointed>);

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = unit(self.size.0).into();
        style.size.height = unit(self.size.1).into();
        style.flex_shrink = 0.;
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        let pointed = self.pointed_below.map(|above| {
            let card = below(bounds, unit(above).to_pixels(window.rem_size()));
            let over = card.contains(&window.mouse_position());
            Pointed { card, over }
        });
        let on = self.scale != 1. && pointed.as_ref().is_none_or(|pointed| pointed.over);
        let progress = window.with_element_state(
            id.expect("the element has an id"),
            |since: Option<Option<_>>, window| {
                if !on {
                    return (0., None);
                }
                if self.at_once {
                    return (1., None);
                }
                let since = since.flatten().unwrap_or(now);
                let passed = now.duration_since(since).as_secs_f32() / APPEAR.as_secs_f32();
                if still || passed >= 1. {
                    return (1., Some(since));
                }
                window.request_animation_frame();
                (ease_out(passed), Some(since))
            },
        );
        let scale = 1. + (self.scale - 1.) * progress;
        let rem = window.rem_size() * scale;
        let area = size(bounds.size.width * scale, bounds.size.height * scale);
        let origin = point(
            bounds.origin.x - (area.width - bounds.size.width) / 2.,
            bounds.origin.y - (area.height - bounds.size.height) / 2.,
        );
        let mut child = self.child.take().expect("prepaint runs once");
        window.with_rem_size(Some(rem), |window| {
            child.prepaint_as_root(origin, area.map(AvailableSpace::Definite), window, cx);
        });
        (child, rem, Bounds::new(origin, area), pointed)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (child, rem, drawn, pointed): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(Pointed { card, over }) = *pointed {
            let view = window.current_view();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase.bubble() && card.contains(&event.position) != over {
                    cx.notify(view);
                }
            });
            if over {
                let above = self.pointed_below.unwrap_or_default();
                let card = below(*drawn, unit(above).to_pixels(*rem));
                let radius = unit(CARD_RADIUS).to_pixels(*rem);
                let shadow = drop_shadow(*rem / px(REM));
                window.paint_drop_shadows(card, Corners::all(radius), &[shadow]);
            }
        }
        window.with_rem_size(Some(*rem), |window| child.paint(window, cx));
    }
}

/// 浮いた札の影。`mark` が橙の輪の付く札なら、輪も重ねる。
pub(crate) fn lift_shadow(ui: Ui, mark: Mark) -> Vec<BoxShadow> {
    let mut shadows = vec![drop_shadow(ui.zoom)];
    if mark.ringed() {
        shadows.push(target_ring(ui));
    }
    shadows
}

/// カード情報に出している札の、枠のすぐ内側の細い線。枠の色は取れる行動を示すので変えない。
/// 点滅する光は「選べる」の意味に使うので、動かさない。
pub(crate) fn reading_line(ui: Ui, zone: Zone) -> impl IntoElement {
    div()
        .id(ids::reading(zone))
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(unit(CARD_RADIUS - 2.))
        .border(unit(1.5))
        .border_color(ui.palette.text.opacity(0.9))
        .test_support()
}

/// 枠を太く見せる橙の輪。
pub(crate) fn target_ring(ui: Ui) -> BoxShadow {
    shadow(ui.palette.target.opacity(0.45).into(), 0., 0., 2., ui.zoom)
}

fn drop_shadow(zoom: f32) -> BoxShadow {
    shadow(black().opacity(0.65), 4., 10., 2., zoom)
}

fn shadow(color: Hsla, y: f32, blur: f32, spread: f32, zoom: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(y * zoom)),
        blur_radius: px(blur * zoom),
        spread_radius: px(spread * zoom),
        inset: false,
    }
}
