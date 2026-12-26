//! 盤面を領域に合わせてまとめて拡大する要素。

use cardsim_gui_parts::unit::REM;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Style, Window, point, px, relative, size,
};

/// 等倍の盤面の大きさ。
pub(crate) const BOARD_W: f32 = 1236.;
pub(crate) const BOARD_H: f32 = 720.;
const MIN_SCALE: f32 = 0.9;

/// 領域への収め方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    pub scale: f32,
    /// 上に隠れる高さ（等倍の寸法）。
    pub cut: f32,
}

impl Fit {
    /// 幅と高さの両方に収まる倍率を1%単位で切り捨てる。下限は90%。
    pub(crate) fn of(width: f32, height: f32) -> Self {
        let room = (height / BOARD_H).min(width / BOARD_W);
        let scale = ((room * 100.).floor() / 100.).max(MIN_SCALE);
        Self {
            scale,
            cut: (BOARD_H - height / scale).ceil().max(0.),
        }
    }
}

type Build = Box<dyn FnOnce(Fit, &mut Window, &mut App) -> AnyElement>;

/// 渡された領域いっぱいに広がり、中身を拡大して下揃え・左右中央に置く。
pub(crate) struct Zoom {
    build: Option<Build>,
}

pub(crate) fn zoomed(
    build: impl FnOnce(Fit, &mut Window, &mut App) -> AnyElement + 'static,
) -> Zoom {
    Zoom {
        build: Some(Box::new(build)),
    }
}

impl Element for Zoom {
    type RequestLayoutState = ();
    type PrepaintState = (AnyElement, Pixels);

    fn id(&self) -> Option<ElementId> {
        None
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
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let build = self.build.take().expect("prepaint runs once");
        let fit = Fit::of(bounds.size.width.as_f32(), bounds.size.height.as_f32());
        let rem = px(REM * fit.scale);
        let area = size(px(BOARD_W * fit.scale), px(BOARD_H * fit.scale));
        let origin = point(
            bounds.origin.x + ((bounds.size.width - area.width) / 2.).max(px(0.)),
            bounds.origin.y + bounds.size.height - area.height,
        );
        let content = window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.with_rem_size(Some(rem), |window| {
                let mut content = build(fit, window, cx);
                content.prepaint_as_root(origin, area.map(AvailableSpace::Definite), window, cx);
                content
            })
        });
        (content, rem)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        (content, rem): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.with_rem_size(Some(*rem), |window| content.paint(window, cx));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 盤面の領域は、窓から左の一覧84・左の列404と、上下の欄の合計380を引いた分。
    #[test]
    fn the_board_fits_the_area_and_never_shrinks_below_nine_tenths() {
        let window = |width: f32, height: f32| Fit::of(width - 84. - 404., height - 380.);
        // 高さの比は652/720≒0.906。
        assert_eq!(
            window(1920., 1032.),
            Fit {
                scale: 0.9,
                cut: 0.
            }
        );
        // 570/720は下限を割り、720−570/0.9＝86.7が隠れる。
        assert_eq!(
            window(1600., 950.),
            Fit {
                scale: 0.9,
                cut: 87.
            }
        );
        assert_eq!(window(1920., 1100.), Fit { scale: 1., cut: 0. });
        // 高さの比は1012/720≒1.406、幅の比は2072/1236≒1.676。
        let large = window(2560., 1392.);
        assert_eq!(large.scale, 1.4);
        // 幅が先に足りなくなる。
        assert_eq!(window(1800., 1392.).scale, 1.06);
        assert_eq!(Fit::of(100., 100.).scale, 0.9);
    }
}
