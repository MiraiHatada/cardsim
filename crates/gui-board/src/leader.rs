//! リーダーの体力の帯と、両隣のEPとSEP。攻撃の行き先としてクリックでき、カードを落とせる。入力は `Touch` を通して返す。

use cardsim_app::{Keywords, Seat, SeatView, StatRow, Zone};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, BoxShadow, Div, FontWeight, IntoElement, ParentElement, PathBuilder, Rgba, Role,
    Stateful, TestSupportExt as _, canvas, div, point, px,
};

use crate::ids;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::unit::{unit, zoom};
use cardsim_gui_parts::widgets::{Ui, labelled};

use crate::input::Touch;
use crate::reach::{Shape, reach};
use crate::scene::BoardScene;
use crate::veil::{VEIL, hold};
use crate::view::at;

/// 帯の大きさ。角は半円。
const BAR_W: f32 = 160.;
const BAR_H: f32 = 40.;

/// `seat` のリーダー。`top` は帯の上端。
pub(crate) fn leader_bar(
    ui: Ui,
    scene: &BoardScene,
    seat: Seat,
    top: f32,
    touch: Touch<'_>,
) -> Vec<AnyElement> {
    let palette = ui.palette;
    let view = scene.board.seat(seat);
    let zone = Zone::leader(seat);
    let lines = ui.labels.leader(view, &scene.players[seat.index()]);
    let summary = ui.labels.summary(&lines);
    let mark = scene.marks.at(zone);
    let mut bar = labelled(ids::leader(seat), Role::Group, summary)
        .absolute()
        .left(unit(450.))
        .top(unit(top))
        .w(unit(BAR_W))
        .h(unit(BAR_H))
        .rounded(unit(BAR_H / 2.))
        .border(unit(3.))
        .border_color(frame_color(
            palette,
            mark.hovered || mark.target,
            view.leader_barrier,
        ))
        // 効果の内容は横の札に書き、色は補助に使う。複数の効果を見分けられるように、効果ごとに色を付ける場所を変える。
        .bg(if view.leader_damage_taken_bonus > 0 {
            palette.panel2.blend(palette.down.opacity(0.2))
        } else {
            palette.panel2
        })
        .when(view.leader_barrier, |bar| {
            // 帯そのものに付けると、端数の丸めで枠の外へ1画素はみ出す。枠より先に描かれる内側の層に付ける。
            bar.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(unit(BAR_H / 2. - 3.))
                    .shadow(vec![film(palette.accent, ui.zoom)]),
            )
        })
        .flex()
        .items_baseline()
        .justify_center()
        .gap(unit(4.))
        .on_click(touch.press(zone, None));
    bar = touch.droppable(palette, bar, scene.marks.droppers(zone), zone);
    bar = bar
        .child(
            div()
                .text_size(unit(26.))
                .line_height(unit(33.))
                .font_weight(FontWeight::BOLD)
                .text_color(if view.life > 0 {
                    palette.life
                } else {
                    palette.down
                })
                .child(view.life.to_string()),
        )
        .child(
            div()
                .text_size(unit(11.))
                .text_color(palette.muted)
                .child(format!("/{}", view.max_life)),
        );
    if view.leader_zero_shield {
        bar = bar.child(shield(palette.accent));
    }
    if mark.target {
        // 明暗するのは器だけで、体力の枠の光は動かさない。
        bar = bar.shadow(vec![BoxShadow {
            color: palette.target.opacity(0.45).into(),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(4. * ui.zoom),
            inset: false,
        }]);
    }
    let held = scene.marks.dimmed();
    // 同じ席の手札も選べるときは、手札を覆わないようにリーダーの選択範囲を体力の帯に限る。
    let reach = (mark.target && !scene.marks.picks_from_hand(seat)).then(|| {
        let drops = scene.marks.droppers(zone);
        let shape = Shape {
            mirrored: seat == scene.bottom,
        };
        reach(ui, seat, shape, top, drops, touch)
    });
    // 器を出している間は、その中の丸を押してもリーダーを選べるように、クリックを器へ通す。
    let held_points = held && reach.is_none();
    let mut parts: Vec<AnyElement> = reach.into_iter().collect();
    parts.extend([
        points(ui, seat, held_points, StatRow::Ep, view.ep, palette.evolved)
            .left(unit(402.))
            .top(unit(top))
            .into_any_element(),
        bar.test_support().into_any_element(),
        points(
            ui,
            seat,
            held_points,
            StatRow::Sep,
            view.sep,
            palette.super_evolved,
        )
        .left(unit(618.))
        .top(unit(top))
        .into_any_element(),
    ]);
    // 効果の札は、選ぶ間の幕に沈める。
    parts.extend(tags(ui, view, top, seat != scene.bottom).map(|tags| {
        div()
            .when(held, |layer| layer.opacity(1. - VEIL))
            .child(tags)
            .into_any_element()
    }));
    parts
}

/// 体力の帯の枠。行き先の橙を【バリア】の青より優先する。【バリア】は内側の膜にも残る。
fn frame_color(palette: &Palette, targeted: bool, barrier: bool) -> Rgba {
    if targeted {
        palette.target
    } else if barrier {
        palette.accent
    } else {
        palette.life
    }
}

/// 【バリア】の膜。枠の内側へにじませる。
fn film(color: Rgba, zoom: f32) -> BoxShadow {
    BoxShadow {
        color: color.opacity(0.75).into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(9. * zoom),
        spread_radius: px(zoom),
        inset: true,
    }
}

/// ダメージを0にする能力の盾。体力の数字の左の空きに置く。
fn shield(color: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let zoom = zoom(window);
            let at = |x: f32, y: f32| bounds.origin + point(px(x * zoom), px(y * zoom));
            let mut path = PathBuilder::fill();
            path.move_to(at(10., 0.));
            path.line_to(at(20., 4.));
            path.line_to(at(20., 12.));
            path.cubic_bezier_to(at(10., 24.), at(20., 18.), at(15., 22.));
            path.cubic_bezier_to(at(0., 12.), at(5., 22.), at(0., 18.));
            path.line_to(at(0., 4.));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color.opacity(0.8));
            }
        },
    )
    .absolute()
    .left(unit(17.))
    .top(unit(5.))
    .w(unit(20.))
    .h(unit(24.))
}

/// リーダーに掛かっている効果の札。上の段に有利な効果、下の段に不利な効果を並べる。
/// 自分はSEPの右、相手（`mirrored`）はEPの左に置き、リーダーに近い側から外へ伸ばす。
fn tags(ui: Ui, view: &SeatView, top: f32, mirrored: bool) -> Option<AnyElement> {
    const WIDTH: f32 = 380.;
    let palette = ui.palette;
    let mut good = Vec::new();
    if view.leader_barrier {
        good.extend(
            ui.labels
                .keywords(Keywords::BARRIER)
                .into_iter()
                .map(str::to_string),
        );
    }
    if view.leader_zero_shield {
        good.push(ui.labels.leader_zero_shield().to_string());
    }
    let bonus = view.leader_damage_taken_bonus;
    let bad: Vec<String> = (bonus > 0)
        .then(|| ui.labels.leader_damage_taken(bonus))
        .into_iter()
        .collect();
    if good.is_empty() && bad.is_empty() {
        return None;
    }
    let label = [good.as_slice(), bad.as_slice()].concat().join(" ");
    let line = |names: Vec<String>, color: Rgba| {
        let line = h_flex().gap(unit(4.));
        let line = if mirrored {
            line.flex_row_reverse()
        } else {
            line
        };
        line.children(names.into_iter().map(move |name| {
            div()
                .px(unit(6.))
                .rounded(unit(3.))
                .border(unit(1.))
                .border_color(color)
                .text_color(color)
                .text_size(unit(11.))
                .line_height(unit(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(name)
        }))
    };
    let column = labelled(ids::leader_tags(view.seat), Role::Group, label)
        .absolute()
        .left(unit(if mirrored { 394. - WIDTH } else { 666. }))
        .top(unit(top))
        .w(unit(WIDTH))
        .h(unit(BAR_H))
        .flex()
        .flex_col()
        .justify_center()
        .gap(unit(3.));
    let column = if mirrored {
        column.items_end()
    } else {
        column.items_start()
    };
    Some(
        column
            .when(!good.is_empty(), |column| {
                column.child(line(good, palette.accent))
            })
            .when(!bad.is_empty(), |column| {
                column.child(line(bad, palette.down))
            })
            .test_support()
            .into_any_element(),
    )
}

/// EPかSEPの丸。
fn points(ui: Ui, seat: Seat, held: bool, name: StatRow, count: u8, ring: Rgba) -> Stateful<Div> {
    let id = ids::points(seat, if name == StatRow::Ep { "ep" } else { "sep" });
    hold(held, at(0., 0.).id(id))
        .size(unit(40.))
        .rounded_full()
        .border(unit(2.))
        .border_color(ring)
        .bg(ui.palette.background)
        .child(
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(unit(17.))
                        .line_height(unit(17.))
                        .font_weight(FontWeight::BOLD)
                        .child(count.to_string()),
                )
                .child(
                    div()
                        .mt(unit(1.))
                        .text_size(unit(9.))
                        .line_height(unit(9.))
                        .text_color(ui.palette.muted)
                        .child(ui.labels.stat(name)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use cardsim_gui_parts::palette::DARK;

    use super::*;

    /// 攻撃や効果の対象に選べる間は【バリア】の有無によらず橙。それ以外は【バリア】があれば青、無ければ緑。
    #[test]
    fn the_frame_shows_the_target_before_the_barrier() {
        assert_eq!(frame_color(&DARK, true, true), DARK.target);
        assert_eq!(frame_color(&DARK, true, false), DARK.target);
        assert_eq!(frame_color(&DARK, false, true), DARK.accent);
        assert_eq!(frame_color(&DARK, false, false), DARK.life);
    }
}
