//! リーダーを選べる間、体力のまわりに出す器の形の光と、クリックやドロップでリーダーを選べる範囲。
//!
//! 光っている所に加え、狙いが少しずれても拾えるように、器の奥の手札の段も範囲に入れる。攻撃でも効果でも同じ範囲にする。
//! 形と濃さは器の左上を原点とする等倍の座標で決める。上の席では場に近い下の縁を丸くし、下の席では上下を反転する。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cardsim_app::{Seat, Zone};
use cardsim_gui_parts::art::painted;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::Ui;
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Bounds, IntoElement, ParentElement, Pixels, Point,
    RenderImage, Rgba, TestSupportExt as _, canvas, div, img,
};

use crate::drag::DragCard;
use crate::ids;
use crate::input::Touch;
use crate::zoom::BOARD_H;

pub(crate) const REACH_W: f32 = 560.;
pub(crate) const REACH_H: f32 = 150.;
/// 体力の帯の上端から、器の上端までの距離。
const ABOVE_FAR: f32 = 103.;
const ABOVE_NEAR: f32 = 7.;
/// 盤面での器の左端と、入力を受ける要素の左端と幅。幅は手札の段に合わせる。
const REACH_LEFT: f32 = 250.;
const AREA_LEFT: f32 = 126.;
const AREA_W: f32 = 808.;
/// 盤面の端から、手札の場に近い側の縁までの距離。
const HAND_DEPTH_FAR: f32 = 136.;
const HAND_DEPTH_NEAR: f32 = 142.;
/// 角の丸み（横、縦）。奥の角と、場の側の角。
const BACK_CORNER: (f32, f32) = (40., 40.);
const FRONT_CORNER: (f32, f32) = (200., 118.);
/// 光の中心は、場の側の縁からこれだけ奥。
const LIGHT_INSET: f32 = 27.;
/// 光の楕円の半径。
const LIGHT: (f32, f32) = (REACH_W * 0.62, REACH_H);
/// 明暗の1周期と、いちばん暗いときの不透明度。
const BREATH: Duration = Duration::from_millis(2400);
const DIM: f32 = 0.45;
/// 絵を等倍の何倍の細かさで作るか。
const FINENESS: f32 = 2.;

/// 器の内側か。`mirrored` は下の席で真。
fn contains(x: f32, y: f32, mirrored: bool) -> bool {
    let y = if mirrored { REACH_H - y } else { y };
    if !(0. ..=REACH_W).contains(&x) || !(0. ..=REACH_H).contains(&y) {
        return false;
    }
    let from_side = x.min(REACH_W - x);
    let outside = |(rx, ry): (f32, f32), from_edge: f32| {
        let (dx, dy) = ((rx - from_side) / rx, (ry - from_edge) / ry);
        dx > 0. && dy > 0. && dx * dx + dy * dy > 1.
    };
    !outside(BACK_CORNER, y) && !outside(FRONT_CORNER, REACH_H - y)
}

/// リーダーを選べる範囲の取り方。
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    /// 下の席なら器の上下を反転する。
    pub mirrored: bool,
}

impl Shape {
    /// 入力を受ける要素の上端と高さ。盤面の端から器の場に近い縁までを覆う。
    fn area(self, bar_top: f32) -> (f32, f32) {
        if self.mirrored {
            let top = bar_top - ABOVE_NEAR;
            (top, BOARD_H - top)
        } else {
            (0., bar_top - ABOVE_FAR + REACH_H)
        }
    }

    /// 要素の上端から器の上端までの距離。
    fn bowl_top(self, height: f32) -> f32 {
        if self.mirrored { 0. } else { height - REACH_H }
    }

    /// 要素の中の点がリーダーを指すか。
    fn takes(self, x: f32, y: f32, height: f32) -> bool {
        let depth = if self.mirrored { height - y } else { y };
        let hand = if self.mirrored {
            HAND_DEPTH_NEAR
        } else {
            HAND_DEPTH_FAR
        };
        depth <= hand
            || contains(
                x - (REACH_LEFT - AREA_LEFT),
                y - self.bowl_top(height),
                self.mirrored,
            )
    }
}

/// `(位置, 値)` の間を線形補間する。範囲外では最も近い端の値を返す。
fn between(stops: &[(f32, f32)], at: f32) -> f32 {
    let mut before = stops[0];
    for &stop in stops {
        if at <= stop.0 {
            let width = stop.0 - before.0;
            let part = if width > 0. {
                (at - before.0) / width
            } else {
                1.
            };
            return before.1 + (stop.1 - before.1) * part;
        }
        before = stop;
    }
    before.1
}

/// 器の中の光の濃さ。奥の手札へ向かって溶ける。
fn light(x: f32, y: f32) -> f32 {
    let (dx, dy) = (
        (x - REACH_W / 2.) / LIGHT.0,
        (y - (REACH_H - LIGHT_INSET)) / LIGHT.1,
    );
    let glow = between(
        &[(0., 0.82), (0.45, 0.5), (1., 0.24)],
        (dx * dx + dy * dy).sqrt(),
    );
    let depth = (REACH_H - y) / REACH_H;
    glow * between(
        &[(0., 1.), (0.34, 1.), (0.42, 0.5), (0.68, 0.22), (1., 0.)],
        depth,
    )
}

/// 色と向きごとの絵。描画のたびに作ると、画面の側に絵がたまり続ける。
static PICTURES: Mutex<Vec<(u32, bool, Arc<RenderImage>)>> = Mutex::new(Vec::new());

fn picture(color: Rgba, mirrored: bool) -> Arc<RenderImage> {
    let key = u32::from(color);
    let mut pictures = PICTURES.lock().expect("no panic while drawing the glow");
    if let Some((_, _, image)) = pictures.iter().find(|p| (p.0, p.1) == (key, mirrored)) {
        return image.clone();
    }
    let size = |length: f32| (length * FINENESS) as u32;
    let image = painted(size(REACH_W), size(REACH_H), |px, py| {
        // 1画素を4×4に分けて縁を滑らかにする。
        let mut inside = 0.;
        for step in 0..16_u8 {
            let part = |n: u8| (f32::from(n) + 0.5) / 4.;
            let x = (px as f32 + part(step % 4)) / FINENESS;
            let y = (py as f32 + part(step / 4)) / FINENESS;
            inside += f32::from(u8::from(contains(x, y, mirrored))) / 16.;
        }
        let (x, y) = ((px as f32 + 0.5) / FINENESS, (py as f32 + 0.5) / FINENESS);
        let y = if mirrored { REACH_H - y } else { y };
        color.opacity(inside * light(x, y))
    });
    pictures.push((key, mirrored, image.clone()));
    image
}

/// 光の不透明度。`t` は1周期の中の位置で、始まりがいちばん明るい。
fn breath(t: f32) -> f32 {
    let ease = |t: f32| t * t * (3. - 2. * t);
    let dark = if t < 0.5 {
        ease(t * 2.)
    } else {
        ease(2. - t * 2.)
    };
    1. - (1. - DIM) * dark
}

/// `seat` のリーダーを選ぶ器。`bar_top` は体力の帯の上端。手札より後、体力の帯より前に描く。
pub(crate) fn reach(
    ui: Ui,
    seat: Seat,
    shape: Shape,
    bar_top: f32,
    drops: &[Zone],
    touch: Touch<'_>,
) -> AnyElement {
    let zone = Zone::leader(seat);
    let (top, height) = shape.area(bar_top);
    let place: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let inside = {
        let place = place.clone();
        move |at: Point<Pixels>| {
            let bounds = place.get();
            // クリックの処理は盤面の倍率の外で呼ばれるので、描いた大きさから倍率を求める。
            let scale = bounds.size.width.as_f32() / AREA_W;
            let from = at - bounds.origin;
            scale > 0. && shape.takes(from.x.as_f32() / scale, from.y.as_f32() / scale, height)
        }
    };
    let press = touch.press(zone, None);
    let pressed = inside.clone();
    let mut area = div()
        .id(ids::reach(seat))
        .absolute()
        .left(unit(AREA_LEFT))
        .top(unit(top))
        .w(unit(AREA_W))
        .h(unit(height))
        .child(
            canvas(move |bounds, _, _| place.set(bounds), |_, (), _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .child(
            img(picture(ui.palette.target, shape.mirrored))
                .absolute()
                .left(unit(REACH_LEFT - AREA_LEFT))
                .top(unit(shape.bowl_top(height)))
                .w(unit(REACH_W))
                .h(unit(REACH_H))
                .with_animation(
                    cardsim_gui_parts::id(format!("reach-light-{}", ids::seat(seat))),
                    Animation::new(BREATH).repeat_synced().with_easing(breath),
                    gpui_kit::Styled::opacity,
                ),
        )
        // 範囲の外は下の札に渡す。
        .on_click(move |event, window, cx| {
            if pressed(event.position()) {
                press(event, window, cx);
            }
        });
    if touch.operable && !drops.is_empty() {
        let froms: Rc<[Zone]> = drops.into();
        let drop = touch.input.drop.clone();
        area = area
            .can_drop(move |value, window, _| {
                value
                    .downcast_ref::<DragCard>()
                    .is_some_and(|drag| froms.contains(&drag.from))
                    && inside(window.mouse_position())
            })
            .on_drop(move |drag: &DragCard, window, cx| {
                cx.stop_propagation();
                drop(&(drag.from, zone), window, cx);
            });
    }
    area.test_support().into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 場の側の角は横200・縦118の楕円、奥の角は半径40の円で欠ける。
    #[test]
    fn the_shape_is_a_bowl_with_round_corners() {
        for (x, y, expected) in [
            (280., 1., true),
            (280., 149., true),
            // 奥の角。円の中心は（40, 40）。
            (5., 5., false),
            (14., 14., true),
            (555., 5., false),
            // 場の側の角。楕円の中心は（200, 32）で、x＝60では下端が32＋118×√(1−0.49)＝116.3。
            (60., 115., true),
            (60., 118., false),
            (500., 115., true),
            (500., 118., false),
            (-1., 70., false),
            (280., 151., false),
        ] {
            assert_eq!(contains(x, y, false), expected, "({x}, {y})");
            assert_eq!(contains(x, 150. - y, true), expected, "mirrored ({x}, {y})");
        }
    }

    /// 1周期の始まりが明るく、半分でいちばん暗い。動きを止める設定では始まりの姿のままになる。
    #[test]
    fn the_light_starts_bright_and_dims_halfway() {
        assert_eq!(breath(0.), 1.);
        assert!((breath(0.5) - 0.45).abs() < 1e-6);
        assert_eq!(breath(1.), 1.);
    }
}
