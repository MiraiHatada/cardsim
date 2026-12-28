//! マリガンの場面。暗くした盤面の上に手札を4枚ずつ並べ、上下に払って戻すカードを選ぶ。
//!
//! 何を出すかは [`MulliganView`] だけから決める。
//! 盤面の手番や相手のCPUの進み具合を参照しないので、伏せた相手が決める前と後で画面が変わらない。

use cardsim_app::{
    HandView, Labels, MulliganSeat, MulliganState, MulliganView, OPENING_HAND, Seat,
};
use cardsim_gui_parts::art::ArtSize;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{CardFrame, CardSize, HAND_H, HAND_W, Handler, Ui, labelled};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, BoxShadow, CursorStyle, DispatchPhase, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Role,
    TestSupportExt as _, WeakEntity, black, canvas, div, point, px, svg,
};

use crate::hand::{STAT_RIGHT, hand_card, info_of};
use crate::ids;
use crate::input::InfoCard;
use crate::view::{Board, at};

/// 払ったとみなす縦の移動距離（盤面の等倍の座標）。
const SWIPE: f32 = 24.;
/// 押しただけとみなす移動距離の上限。
const TAP: f32 = 6.;

/// 2つの枠を置く範囲。右の列（山・PP・丸）には掛けない。
const LEFT: f32 = 6.;
const TOP: f32 = 138.;
const WIDTH: f32 = 1048.;
const HEIGHT: f32 = 436.;
const GAP: f32 = 14.;
const FRAME_W: f32 = (WIDTH - GAP) / 2.;
/// 枠の中の左右の余白（枠線を含む）と、見出しの上端と高さ。
const PAD_X: f32 = 19.;
const HEAD_TOP: f32 = 13.;
const HEAD_H: f32 = 30.;
const INNER_W: f32 = FRAME_W - PAD_X * 2.;
/// 段の名前の列の幅。
const NAME_W: f32 = 52.;
const LANE_H: f32 = 160.;
/// 決めるボタンの段の上端と高さ。
const FOOT_TOP: f32 = HEIGHT - 1. - 14. - FOOT_H;
const FOOT_H: f32 = 42.;
/// 戻す札の絵に重ねる丸の直径と、札の上端からの距離。
const MARK: f32 = 46.;
const MARK_TOP: f32 = 20.;
/// 印の矢印の大きさ。
const RETURN_ICON: f32 = 28.;

/// 回る矢印。文字で描くとフォントの余白でずれるので、円の中心を升目の中心 (12,12) に置いた絵にする。
const RETURN_SVG: &str = r#"<svg viewBox="0 0 24 24"><path d="M18.8 15.2A7.5 7.5 0 1 1 17.3 6.7L19 8.4M19 3.6v4.8h-4.8" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

/// 離したときの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Release {
    /// 押しただけ。
    Press,
    /// 段に収まる。`returned` は戻す段か。
    Lane { returned: bool },
}

/// 押してから離すまでの移動量（盤面の等倍の座標）と元の段から、押しただけか、どの段に置くかを判定する。
/// 横の移動は段の判定に使わない。
pub(crate) fn release(dx: f32, dy: f32, returned: bool) -> Release {
    if dx.hypot(dy) <= TAP {
        Release::Press
    } else if dy <= -SWIPE {
        Release::Lane { returned: true }
    } else if dy >= SWIPE {
        Release::Lane { returned: false }
    } else {
        Release::Lane { returned }
    }
}

/// マリガンの場面に描くもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganScene {
    /// 左、右の順。
    pub frames: [MulliganFrame; 2],
}

/// 1人分の枠。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganFrame {
    pub seat: Seat,
    pub title: String,
    pub class_line: String,
    pub state: String,
    /// 選んでいる側として枠とPPを青くする。
    pub active: bool,
    pub decided: bool,
    /// 4枚。列の順。
    pub cards: Vec<MulliganCard>,
    /// 上の段の中央に出す案内か、戻した枚数。出さなければ空。
    pub hint: String,
    pub button: Option<MulliganButton>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganCard {
    pub view: HandView,
    /// 戻す段にあるか。
    pub returned: bool,
    /// 払って段を移せるか。
    pub movable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MulliganButton {
    pub label: String,
    /// 決定済みで相手を待つ間は押せない。
    pub enabled: bool,
}

impl MulliganScene {
    /// 盤面の下にいる席 `bottom` を左の枠にする。
    /// `own` があれば席を「自分」「相手」と呼んで手番を添え、無ければ手番の名前で呼ぶ。
    /// 2人とも決めていれば、場面は出さない。
    pub fn new(
        view: &MulliganView,
        bottom: Seat,
        own: Option<Seat>,
        labels: Labels,
    ) -> Option<Self> {
        if view
            .seats
            .iter()
            .all(|seat| seat.state == MulliganState::Decided)
        {
            return None;
        }
        let order = [bottom, bottom.other()];
        let choosing = |seat: &Seat| view.seats[seat.index()].state == MulliganState::Choosing;
        // 両者が「選んでいます」のときは、手札が見える側の枠を青くする。
        let visible = |seat: &Seat| {
            choosing(seat)
                && view.seats[seat.index()]
                    .cards
                    .iter()
                    .any(|card| matches!(card, HandView::FaceUp(_)))
        };
        let active = order
            .into_iter()
            .find(|seat| view.seats[seat.index()].choice.is_some())
            .or_else(|| order.into_iter().find(visible))
            .or_else(|| order.into_iter().find(choosing));
        let frames =
            order.map(|seat| frame(&view.seats[seat.index()], own, active == Some(seat), labels));
        Some(Self { frames })
    }

    /// 選んでいる側の席。
    pub fn choosing(&self) -> Option<Seat> {
        self.frames
            .iter()
            .find(|frame| frame.active)
            .map(|frame| frame.seat)
    }

    /// 枠に出す文字。
    pub fn texts(&self, labels: Labels) -> Vec<String> {
        let mut texts = Vec::new();
        for frame in &self.frames {
            texts.extend([
                frame.title.clone(),
                frame.class_line.clone(),
                frame.state.clone(),
                labels.mulligan_keep_lane(frame.decided).to_string(),
                frame.hint.clone(),
            ]);
            if !frame.decided {
                texts.push(labels.mulligan_return_lane().to_string());
            }
            texts.extend(frame.button.as_ref().map(|button| button.label.clone()));
            for card in &frame.cards {
                texts.extend(labels.hand_card(&card.view));
            }
        }
        texts
    }

    /// 表向きの札の画像キーと画像サイズ。
    pub fn art_keys(&self) -> impl Iterator<Item = (String, ArtSize)> + '_ {
        self.frames
            .iter()
            .flat_map(|frame| &frame.cards)
            .filter_map(|card| match &card.view {
                HandView::FaceUp(face) => face.image_key.clone().map(|key| (key, ArtSize::Card)),
                HandView::Hidden => None,
            })
    }

    /// `seat` の `column` の札を払えるか。
    pub(crate) fn movable(&self, seat: Seat, column: usize) -> bool {
        self.card(seat, column).is_some_and(|card| card.movable)
    }

    fn card(&self, seat: Seat, column: usize) -> Option<&MulliganCard> {
        self.frames
            .iter()
            .find(|frame| frame.seat == seat)?
            .cards
            .get(column)
    }
}

fn frame(seat: &MulliganSeat, own: Option<Seat>, active: bool, labels: Labels) -> MulliganFrame {
    let decided = seat.state == MulliganState::Decided;
    let choice = seat.choice.filter(|_| !decided);
    let swaps = choice.map_or([false; OPENING_HAND], |choice| choice.swaps);
    let queued = choice.is_some_and(|choice| choice.queued);
    let count = swaps.iter().filter(|&&swap| swap).count();
    let (title, class_line) = match own {
        Some(own) => (
            labels.mulligan_own(own == seat.seat).to_string(),
            labels.mulligan_class_line(seat.class, Some(seat.seat)),
        ),
        None => (
            labels.seat(seat.seat).to_string(),
            labels.mulligan_class_line(seat.class, None),
        ),
    };
    let state = match seat.state {
        MulliganState::Decided => labels.mulligan_decided(),
        _ if queued => labels.mulligan_decided(),
        MulliganState::Choosing if choice.is_some() => labels.mulligan_please_choose(),
        MulliganState::Choosing => labels.mulligan_choosing(),
        MulliganState::Waiting => labels.mulligan_next(),
    };
    let hint = if decided {
        labels.mulligan_returned(seat.exchange.as_ref().map_or(0, |e| e.columns.len()))
    } else if choice.is_some() && !queued && count == 0 {
        labels.mulligan_hint().to_string()
    } else {
        String::new()
    };
    let cards = seat
        .cards
        .iter()
        .zip(swaps)
        .map(|(view, returned)| MulliganCard {
            view: view.clone(),
            returned,
            movable: choice.is_some() && !queued && matches!(view, HandView::FaceUp(_)),
        })
        .collect();
    MulliganFrame {
        seat: seat.seat,
        title,
        class_line,
        state: state.to_string(),
        active,
        decided,
        cards,
        hint,
        button: choice.map(|_| MulliganButton {
            label: labels.mulligan_decide(count),
            enabled: !queued,
        }),
    }
}

/// 払っている途中の札。位置はウィンドウの座標。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Swipe {
    pub seat: Seat,
    pub column: usize,
    pub from: Point<Pixels>,
    pub at: Point<Pixels>,
    /// 押したときの盤面の倍率。
    pub zoom: f32,
}

impl Swipe {
    /// 押した所からの移動量（盤面の等倍の座標）。
    pub(crate) fn moved(self) -> (f32, f32) {
        (
            (self.at.x - self.from.x).as_f32() / self.zoom,
            (self.at.y - self.from.y).as_f32() / self.zoom,
        )
    }

    fn lifted(self) -> bool {
        let (dx, dy) = self.moved();
        dx.hypot(dy) > TAP
    }
}

impl Board {
    fn start_swipe(&mut self, seat: Seat, column: usize, at: Point<Pixels>, zoom: f32) {
        self.swipe = Some(Swipe {
            seat,
            column,
            from: at,
            at,
            zoom,
        });
    }

    fn move_swipe(&mut self, event: &MouseMoveEvent, cx: &mut gpui_kit::Context<Self>) {
        let Some(swipe) = self.swipe.as_mut() else {
            return;
        };
        // マウスボタンを離したイベントを受け取れなかったら、段を変えずにドラッグを終える。
        if event.pressed_button != Some(MouseButton::Left) {
            self.swipe = None;
        } else {
            swipe.at = event.position;
        }
        cx.notify();
    }

    /// 札を離したときに画面へ通知する操作を返す。
    fn release_swipe(
        &mut self,
        event: &MouseUpEvent,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Option<Released> {
        let mut swipe = self.swipe.take()?;
        swipe.at = event.position;
        cx.notify();
        let mulligan = self.scene.as_ref()?.mulligan.as_ref()?;
        let card = mulligan.card(swipe.seat, swipe.column)?;
        let (dx, dy) = swipe.moved();
        match release(dx, dy, card.returned) {
            Release::Press => info_of(&card.view).map(|info| {
                Released::Inspect((swipe.seat, info), self.input.mulligan_inspect.clone())
            }),
            Release::Lane { returned } => (returned != card.returned).then(|| {
                Released::Swap(
                    (swipe.seat, swipe.column, returned),
                    self.input.mulligan_swap.clone(),
                )
            }),
        }
    }
}

/// 札を離したときの操作。盤面の借用を終えてから画面に通知する。
enum Released {
    Inspect((Seat, InfoCard), Handler<(Seat, InfoCard)>),
    Swap((Seat, usize, bool), Handler<(Seat, usize, bool)>),
}

impl Released {
    fn report(self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) {
        match self {
            Released::Inspect(card, inspect) => inspect(&card, window, cx),
            Released::Swap(change, swap) => swap(&change, window, cx),
        }
    }
}

/// 盤面に重ねる2つの枠。`board` は払う操作の状態を持つ盤面。
pub(crate) fn mulligan_layer(
    ui: Ui,
    scene: &MulliganScene,
    swipe: Option<Swipe>,
    board: &WeakEntity<Board>,
    input: &crate::input::BoardInput,
) -> AnyElement {
    let mut layer = at(LEFT, TOP).w(unit(WIDTH)).h(unit(HEIGHT));
    for (index, frame) in scene.frames.iter().enumerate() {
        layer = layer.child(frame_box(
            ui,
            frame,
            index as f32 * (FRAME_W + GAP),
            swipe.filter(|swipe| swipe.seat == frame.seat),
            board,
            input,
        ));
    }
    let (moved, released) = (board.clone(), board.clone());
    layer
        .child(
            // 札の外や窓の外でも払い終えられるように、ウィンドウ全体の操作を受ける。
            canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    let board = moved.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            board
                                .update(cx, |board, cx| board.move_swipe(event, cx))
                                .ok();
                        }
                    });
                    let board = released.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                            let released = board
                                .update(cx, |board, cx| board.release_swipe(event, cx))
                                .ok()
                                .flatten();
                            if let Some(released) = released {
                                released.report(window, cx);
                            }
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        )
        .into_any_element()
}

/// 枠の左端から札の左端までの距離。段の名前の右に札を等間隔で並べる。
fn column_left(column: usize) -> f32 {
    let gap = (INNER_W - NAME_W - HAND_W * OPENING_HAND as f32) / OPENING_HAND as f32;
    PAD_X + NAME_W + gap + (HAND_W + gap) * column as f32
}

/// 段の上端。戻す段が上。
fn lane_top(returned: bool) -> f32 {
    let upper = HEAD_TOP + HEAD_H;
    if returned { upper } else { upper + LANE_H }
}

fn frame_box(
    ui: Ui,
    frame: &MulliganFrame,
    left: f32,
    swipe: Option<Swipe>,
    board: &WeakEntity<Board>,
    input: &crate::input::BoardInput,
) -> AnyElement {
    let palette = ui.palette;
    let label = [
        frame.title.as_str(),
        frame.class_line.as_str(),
        frame.state.as_str(),
        frame.hint.as_str(),
    ]
    .join(" ");
    let mut element = labelled(ids::mulligan(frame.seat), Role::Group, label)
        .aria_selected(frame.active)
        .absolute()
        .left(unit(left))
        .top_0()
        .w(unit(FRAME_W))
        .h(unit(HEIGHT))
        .rounded(unit(8.))
        .border(unit(1.))
        .border_color(if frame.active {
            palette.accent
        } else {
            palette.border
        })
        .bg(palette.background)
        .occlude()
        .child(header(ui, frame))
        .child(
            div()
                .absolute()
                .left(unit(PAD_X - 1.))
                .top(unit(lane_top(false) - 1.))
                .w(unit(INNER_W))
                .h(unit(1.))
                .bg(palette.border),
        )
        .children(lane_names(ui, frame))
        .child(
            at(PAD_X - 1., lane_top(true) - 1.)
                .w(unit(INNER_W))
                .h(unit(LANE_H))
                .flex()
                .items_center()
                .justify_center()
                .text_size(unit(14.))
                .text_color(palette.muted)
                .child(frame.hint.clone()),
        );
    let held = swipe
        .filter(|swipe| swipe.lifted())
        .map(|swipe| swipe.column);
    // 同じ枠のほかの札に隠れないように、持ち上げた札は最後に描く。
    let order = (0..frame.cards.len())
        .filter(|&column| Some(column) != held)
        .chain(held);
    for column in order {
        let offset = swipe.filter(|_| Some(column) == held).map(Swipe::moved);
        element = element.child(spot(
            ui,
            frame.seat,
            column,
            &frame.cards[column],
            offset,
            board,
            input,
        ));
    }
    if let Some(button) = &frame.button {
        element = element.child(decide_button(ui, frame.seat, button, input));
    }
    element.test_support().into_any_element()
}

fn header(ui: Ui, frame: &MulliganFrame) -> impl IntoElement {
    let palette = ui.palette;
    at(PAD_X - 1., HEAD_TOP - 1.)
        .w(unit(INNER_W))
        .h(unit(HEAD_H))
        .flex()
        .items_baseline()
        .gap(unit(10.))
        .child(
            div()
                .text_size(unit(18.))
                .font_weight(FontWeight::BOLD)
                .child(frame.title.clone()),
        )
        .child(
            div()
                .text_size(unit(13.))
                .text_color(palette.muted)
                .child(frame.class_line.clone()),
        )
        .child(
            div()
                .ml_auto()
                .text_size(unit(13.))
                .text_color(if frame.active {
                    palette.accent
                } else {
                    palette.muted
                })
                .child(frame.state.clone()),
        )
}

fn lane_names(ui: Ui, frame: &MulliganFrame) -> Vec<AnyElement> {
    let name = |returned: bool, text: &'static str| {
        at(PAD_X + 3., lane_top(returned) - 1.)
            .h(unit(LANE_H))
            .flex()
            .items_center()
            .text_size(unit(14.))
            .text_color(ui.palette.muted)
            .child(text)
            .into_any_element()
    };
    let mut names = Vec::new();
    if !frame.decided {
        names.push(name(true, ui.labels.mulligan_return_lane()));
    }
    names.push(name(false, ui.labels.mulligan_keep_lane(frame.decided)));
    names
}

/// 1枚の札。`offset` があれば持ち上げて、段の位置から `offset` ずらす。
fn spot(
    ui: Ui,
    seat: Seat,
    column: usize,
    card: &MulliganCard,
    offset: Option<(f32, f32)>,
    board: &WeakEntity<Board>,
    input: &crate::input::BoardInput,
) -> AnyElement {
    let id = ids::mulligan_card(seat, column);
    let size = CardSize::hand(HAND_W, STAT_RIGHT);
    let frame = if card.returned {
        CardFrame::Picked
    } else {
        CardFrame::Plain
    };
    // 戻す札は絵を暗くする。
    let tile = hand_card(ui, id, &card.view, size, frame, card.returned);
    let tile = if card.returned {
        tile.child(return_mark(ui))
    } else {
        tile
    };
    let tile = if card.movable {
        let board = board.clone();
        let zoom = ui.zoom;
        tile.cursor(if offset.is_some() {
            CursorStyle::ClosedHand
        } else {
            CursorStyle::OpenHand
        })
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            board
                .update(cx, |board, cx| {
                    board.start_swipe(seat, column, event.position, zoom);
                    cx.notify();
                })
                .ok();
        })
    } else if let Some(info) = info_of(&card.view) {
        let inspect = input.mulligan_inspect.clone();
        tile.on_click(move |_, window, cx| {
            cx.stop_propagation();
            inspect(&(seat, info.clone()), window, cx);
        })
    } else {
        tile
    };
    let (dx, dy) = offset.unwrap_or_default();
    let shadow = offset.map(|_| BoxShadow {
        color: black().opacity(0.7),
        offset: point(px(0.), px(8. * ui.zoom)),
        blur_radius: px(18. * ui.zoom),
        spread_radius: px(0.),
        inset: false,
    });
    at(
        column_left(column) + dx - 1.,
        lane_top(card.returned) + (LANE_H - HAND_H) / 2. + dy - 1.,
    )
    .w(unit(HAND_W))
    .h(unit(HAND_H))
    .child(
        div()
            .rounded(unit(7.))
            .when_some(shadow, |shadowed, shadow| shadowed.shadow(vec![shadow]))
            .child(tile.test_support()),
    )
    .into_any_element()
}

fn return_mark(ui: Ui) -> impl IntoElement {
    let palette = ui.palette;
    at((HAND_W - MARK) / 2. - 2., MARK_TOP - 2.)
        .size(unit(MARK))
        .rounded_full()
        .bg(palette.pick_art)
        .flex()
        .items_center()
        .justify_center()
        .shadow(vec![BoxShadow {
            color: black().opacity(0.7),
            offset: point(px(0.), px(2. * ui.zoom)),
            blur_radius: px(8. * ui.zoom),
            spread_radius: px(0.),
            inset: false,
        }])
        .child(
            svg()
                .data(RETURN_SVG.as_bytes())
                .size(unit(RETURN_ICON))
                .text_color(palette.on_pick_art),
        )
}

fn decide_button(
    ui: Ui,
    seat: Seat,
    button: &MulliganButton,
    input: &crate::input::BoardInput,
) -> impl IntoElement {
    let palette = ui.palette;
    let decide = input.mulligan_decide.clone();
    let element = labelled(ids::PLAY_MULLIGAN, Role::Button, button.label.clone())
        .h(unit(40.))
        .min_w(unit(200.))
        .px(unit(16.))
        .rounded(unit(6.))
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.primary)
        .text_color(palette.on_fill)
        .text_size(unit(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(button.label.clone());
    let element = if button.enabled {
        element
            .hover(|button| button.bg(palette.primary_hover))
            .active(|button| button.bg(palette.primary_pressed))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                decide(&seat, window, cx);
            })
    } else {
        element.opacity(0.4)
    };
    at(PAD_X - 1., FOOT_TOP - 1.)
        .w(unit(INNER_W))
        .h(unit(FOOT_H))
        .flex()
        .items_center()
        .justify_center()
        .child(element.test_support())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 縦に24以上動けばその向きの段に入り、それより短ければ今の段に戻る。横の移動は段を変えない。
    #[test]
    fn a_vertical_move_of_at_least_the_swipe_distance_changes_the_lane() {
        let lane = |returned| Release::Lane { returned };
        assert_eq!(release(0., -24., false), lane(true));
        assert_eq!(release(0., -23., false), lane(false));
        assert_eq!(release(0., 24., true), lane(false));
        assert_eq!(release(0., 23., true), lane(true));
        // 同じ向きに払い直しても段は変わらない。
        assert_eq!(release(0., -60., true), lane(true));
        assert_eq!(release(0., 60., false), lane(false));
        assert_eq!(release(100., 0., false), lane(false));
        assert_eq!(release(100., 0., true), lane(true));
    }

    /// 移動距離が6以内なら押しただけとみなし、段を変えない。
    #[test]
    fn a_move_within_the_tap_distance_is_only_a_press() {
        assert_eq!(release(0., 0., false), Release::Press);
        assert_eq!(release(6., 0., false), Release::Press);
        assert_eq!(release(0., -6., true), Release::Press);
        assert_eq!(release(7., 0., false), Release::Lane { returned: false });
        assert_eq!(release(0., -7., true), Release::Lane { returned: true });
    }
}
