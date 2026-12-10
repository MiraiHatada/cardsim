use std::rc::Rc;
use std::time::Duration;

use cardsim_app::Zone;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Entity, IntoElement, ParentElement,
    TestSupportExt as _, Window, div, pulsating_between, px, relative,
};

use crate::ids;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Handler, Ui};

use super::drag::{DragCard, DragPreview};
use super::screen::PlayScreen;
use super::view::InfoCard;

mod hand;
mod leader;
mod row;

pub(crate) use hand::hand_row;
pub(crate) use leader::leader_panel;
pub(crate) use row::board_row;

/// 場の段の高さ。カードの高さに進化の飾りの分を足した、常に同じ高さ。
pub(crate) const FIELD_ROW_H: f32 =
    cardsim_gui_parts::widgets::CARD_H + cardsim_gui_parts::widgets::ORNAMENT_H;

/// 場のカードの間隔。
const BOARD_GAP: f32 = 10.;

/// 場の段の幅。スロット5つ分とその間隔で決まる。キャッシュする子のビューの大きさにも使う。
pub(crate) fn row_width(screen: &PlayScreen, seat: cardsim_app::Seat) -> f32 {
    let view = screen.board.seat(seat);
    (0..5)
        .map(|slot| match view.board_card(slot) {
            Some(card) if card.evolution == cardsim_app::Evolution::SuperEvolved => {
                cardsim_gui_parts::widgets::WIDE_W
            }
            _ => cardsim_gui_parts::widgets::BOARD_W,
        })
        .sum::<f32>()
        + BOARD_GAP * 4.
}

/// 盤面の部品が呼び側へ返す入力。`PlayView::board_input` が作る。
#[derive(Clone)]
pub(super) struct BoardInput {
    /// カードをクリックした。右の欄に出す。`press` より先に呼ぶ。
    pub inspect: Handler<InfoCard>,
    /// 盤面の場所をクリックした。
    pub press: Handler<Zone>,
    /// `.0` のカードを `.1` に落とした。
    pub drop: Handler<(Zone, Zone)>,
    /// カードをつかみ始めた。カーソルに付ける絵を返す。
    pub drag: DragHandler,
}

/// つかんだカードを受け、カーソルに付ける絵を返す関数。
pub(super) type DragHandler = Rc<dyn Fn(&DragCard, &mut Window, &mut App) -> Entity<DragPreview>>;

/// 点滅の1周期（ミリ秒）。
const PULSE_MS: u64 = 900;

/// 場の欄。
/// 上から相手の手札・場、自分の場・手札の順に並べる。
/// `stages` は上の手札・上の場・下の場・下の手札の子のビュー。
/// `cancel` は場の行とカードの外をクリックしたときの選択の解除。
pub(super) fn field(
    ui: Ui,
    screen: &PlayScreen,
    stages: [AnyElement; 4],
    cancel: Handler<()>,
) -> AnyElement {
    let palette = ui.palette;
    let mut field = v_flex()
        .id(ids::PLAY_FIELD)
        .flex_1()
        .min_w_0()
        .items_center()
        .py(px(4.))
        .px(px(12.))
        .gap(px(6.))
        .overflow_y_scroll()
        .test_support()
        // 場の行とカードの外をクリックすると選択を解く。中のクリックできるものは伝播を止める。
        .on_click(move |_, window, cx| cancel(&(), window, cx));
    if screen.over {
        field = field.child(
            div()
                .w_full()
                .py(px(6.))
                .rounded(px(6.))
                .border_2()
                .border_color(palette.accent)
                .flex()
                .justify_center()
                .text_size(px(20.))
                .text_color(palette.accent)
                .child(screen.phase()),
        );
    }
    // 相手の手札と自分の手札を上下で対にし、その左にリーダー（攻撃の行き先）を置く。
    let [top_hand, top_field, bottom_field, bottom_hand] = stages;
    field
        .justify_center()
        .child(top_hand)
        .child(top_field)
        .child(
            div()
                .id(ids::PLAY_FIELD_GAP)
                .h(px(1.))
                .w(relative(0.8))
                .flex_none()
                .bg(palette.border)
                .test_support(),
        )
        .child(bottom_field)
        .child(bottom_hand)
        .into_any_element()
}
/// `element` を `froms` のカードの落とし先にする。ドラッグ中に指している間は色を付ける。
fn droppable(
    ui: Ui,
    element: gpui_kit::Stateful<gpui_kit::Div>,
    froms: Vec<Zone>,
    onto: Zone,
    input: &BoardInput,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    if froms.is_empty() {
        return element;
    }
    let palette = ui.palette;
    let hover = froms.clone();
    let drop = input.drop.clone();
    element
        .drag_over::<DragCard>(move |style, drag, _, _| {
            if hover.contains(&drag.from) {
                style.bg(palette.drop_hover)
            } else {
                style
            }
        })
        .can_drop(move |value, _, _| {
            value
                .downcast_ref::<DragCard>()
                .is_some_and(|drag| froms.contains(&drag.from))
        })
        .on_drop(move |drag: &DragCard, window, cx| {
            cx.stop_propagation();
            drop(&(drag.from, onto), window, cx);
        })
}

/// `tile` をつかめるようにする。カーソルに付ける絵は呼び側が作る。
fn drag_source(
    tile: gpui_kit::Stateful<gpui_kit::Div>,
    from: Zone,
    name: String,
    input: &BoardInput,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let drag = input.drag.clone();
    tile.on_drag(
        DragCard {
            from,
            name: name.into(),
        },
        move |card, _offset, window, cx| drag(card, window, cx),
    )
}

/// 行き先・選べる対象の上に重ねる点滅する枠。
pub(super) fn pulse(palette: &'static Palette, id: String, radius: f32) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(px(radius))
        .border_2()
        .border_color(palette.target)
        .with_animation(
            ids::id(id),
            Animation::new(Duration::from_millis(PULSE_MS))
                .repeat_synced()
                .with_easing(pulsating_between(0.25, 1.0)),
            gpui_kit::Styled::opacity,
        )
}
