//! 盤面に重ねる【融合】の素材。
//!
//! 融合するカードを左に大きく出し、素材にできる手札を右に並べる。どのカードに融合するのかを、並びから分かるようにする。

use cardsim_app::{FusionPrompt, HandView, Zone};
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{CardFrame, CardSize, HAND_H, HAND_W, Ui, labelled};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, FontWeight, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Role,
    TestSupportExt as _, black, canvas, div, point,
};

use crate::hand::{STAT_RIGHT, hand_card, info_of};
use crate::ids;
use crate::input::Touch;
use crate::lift::GROWN;
use crate::overlay::{MARGIN, MIDDLE, Spot, backdrop, heading, large, quiet_area};
use crate::scene::BoardScene;
use crate::veil::{DEEP, hold};
use crate::view::at;

/// 融合するカードの左端と倍率。
const CARD_LEFT: f32 = 70.;
const CARD_SCALE: f32 = 2.15;
/// 素材の並びの真ん中と、1段の枚数。手札は9枚までなので、素材は2段に収まる。
const CENTER: f32 = 594.;
const COLUMNS: usize = 4;
const SCALE: f32 = 1.12;
const COLUMN_GAP: f32 = 20.;
const ROW_GAP: f32 = 12.;
/// 4枚並べた段の幅。
const ROW_W: f32 = COLUMNS as f32 * (HAND_W * SCALE + COLUMN_GAP) - COLUMN_GAP;
/// 「決定」のボタン。段の数で動かさない。
const BUTTON_TOP: f32 = 530.;
const BUTTON_W: f32 = 180.;
const BUTTON_H: f32 = 42.;

/// 【融合】の素材を選ぶ場面。暗い所のクリックは選択をやめ、融合するカードのクリックは何もしない。
pub(crate) fn fuse_layer(
    ui: Ui,
    scene: &BoardScene,
    prompt: &FusionPrompt,
    touch: Touch<'_>,
) -> AnyElement {
    let hand = &scene.board.seat(prompt.card.seat).hand;
    let card_of = |zone: Zone| match zone.place {
        cardsim_app::Place::Hand(slot) => hand.get(slot),
        _ => None,
    };
    let base = card_of(prompt.card).map(|card| {
        let spot = Spot {
            size: (HAND_W, HAND_H),
            scale: CARD_SCALE,
            left: CARD_LEFT,
            middle: MIDDLE,
        };
        large(ui, ids::zone(prompt.card), spot, |ui, id| {
            let size = CardSize::hand(HAND_W, STAT_RIGHT);
            hold(true, hand_card(ui, id, card, size, CardFrame::Plain, false))
        })
    });
    let count = prompt.materials.len();
    let materials = prompt
        .materials
        .iter()
        .enumerate()
        .filter_map(|(index, material)| {
            let zone = Zone::hand(prompt.card.seat, material.slot);
            let (left, middle) = place_of(index, count);
            // 枠はどの素材も橙なので、行動一覧で指している素材は大きさで見分ける。
            let grown = if scene.marks.at(zone).hovered {
                GROWN
            } else {
                1.
            };
            let scale = SCALE * grown;
            let spot = Spot {
                size: (HAND_W, HAND_H),
                scale,
                left: left - HAND_W * (scale - SCALE) / 2.,
                middle,
            };
            Some(tile(ui, zone, card_of(zone)?, material.picked, spot, touch))
        });
    let ready = prompt.materials.iter().any(|material| material.picked);
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(backdrop(ui, "board-fuse-veil", DEEP, touch))
        .child(quiet_area(
            "board-fuse-card-area",
            (CARD_LEFT, MIDDLE - HAND_H * CARD_SCALE / 2.),
            // 4枚の段の左の札まで、隙間を残さない。
            (
                CENTER - ROW_W / 2. - 2. * MARGIN - CARD_LEFT,
                HAND_H * CARD_SCALE,
            ),
        ))
        .children(
            prompt
                .materials
                .chunks(COLUMNS)
                .enumerate()
                .map(|(row, tiles)| {
                    let first = row * COLUMNS;
                    let (left, middle) = place_of(first, count);
                    let (right, _) = place_of(first + tiles.len() - 1, count);
                    let height = HAND_H * SCALE;
                    quiet_area(
                        ("board-fuse-row-area", row),
                        (left, middle - height / 2.),
                        (right + HAND_W * SCALE - left, height),
                    )
                }),
        )
        .child(quiet_area(
            "board-fuse-button-area",
            (CENTER - BUTTON_W / 2., BUTTON_TOP),
            (BUTTON_W, BUTTON_H),
        ))
        .child(heading(ui, ui.labels.fuse_heading().to_string()))
        .children(base)
        .children(materials)
        .child(decide_button(ui, ready, touch))
        .into_any_element()
}

/// `count` 枚のうち `index` 番目の札の左端と中心の高さ。各段を左右中央にそろえる。
fn place_of(index: usize, count: usize) -> (f32, f32) {
    let (width, height) = (HAND_W * SCALE, HAND_H * SCALE);
    let (row, column) = (index / COLUMNS, index % COLUMNS);
    let rows = count.div_ceil(COLUMNS);
    let in_row = (count - row * COLUMNS).min(COLUMNS);
    let row_width = in_row as f32 * (width + COLUMN_GAP) - COLUMN_GAP;
    let from_middle = row as f32 - (rows - 1) as f32 / 2.;
    (
        CENTER - row_width / 2. + column as f32 * (width + COLUMN_GAP),
        MIDDLE + from_middle * (height + ROW_GAP),
    )
}

/// 素材の候補。押すとチェックが付き、もう一度押すと外れる。
fn tile(
    ui: Ui,
    zone: Zone,
    card: &HandView,
    picked: bool,
    spot: Spot,
    touch: Touch<'_>,
) -> AnyElement {
    large(ui, ids::zone(zone), spot, |ui, id| {
        let size = CardSize::hand(HAND_W, STAT_RIGHT);
        hand_card(ui, id, card, size, CardFrame::Target, false)
            .aria_selected(picked)
            .on_click(touch.press(zone, info_of(card)))
            .when(picked, |tile| tile.child(check(ui)))
    })
}

/// 選んだ素材に重ねる大きなチェック。どの絵の上でも読めるように暗い縁を付け、下の絵が分かるように少し透かす。
fn check(ui: Ui) -> impl IntoElement {
    let color = ui.palette.accent;
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, (), window, _| {
            let at = |x: f32, y: f32| {
                bounds.origin + point(bounds.size.width * x, bounds.size.height * y)
            };
            let mut stroke = |width: f32, color: Hsla| {
                let mut path = PathBuilder::stroke(bounds.size.width * width);
                path.move_to(at(0.2, 0.44));
                path.line_to(at(0.42, 0.62));
                path.line_to(at(0.82, 0.24));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            stroke(0.2, black().opacity(0.55));
            stroke(0.13, Hsla::from(color).opacity(0.92));
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// 「決定」のボタン。素材を1枚も選んでいなければ押せない。
fn decide_button(ui: Ui, ready: bool, touch: Touch<'_>) -> impl IntoElement {
    let palette = ui.palette;
    let label = ui.labels.fuse_decide();
    let button = labelled(ids::FUSE, Role::Button, label)
        .size_full()
        .rounded(unit(6.))
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.primary)
        .text_color(palette.on_fill)
        .text_size(unit(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label);
    let button = match touch.press_fuse(ready) {
        Some(press) => button
            .hover(|button| button.bg(palette.primary_hover))
            .active(|button| button.bg(palette.primary_pressed))
            .on_click(press),
        // 無効なボタンは盤面が透けない色で暗くする。押しても選択を取り消さない。
        None => hold(
            true,
            button
                .bg(palette.panel2)
                .border(unit(1.))
                .border_color(palette.button_border)
                .text_color(palette.muted),
        ),
    };
    at(CENTER - BUTTON_W / 2., BUTTON_TOP)
        .w(unit(BUTTON_W))
        .h(unit(BUTTON_H))
        .child(button.test_support())
}
