//! 手札の段と手札のカード。表示データと色を受けて描き、入力は `Touch` を通して返す。

use cardsim_app::{Evolution, HandView, PlayingCard, Seat, Zone};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, BoxShadow, Div, ElementId, IntoElement, ParentElement, Role, Stateful,
    TestSupportExt as _, black, div, point, px,
};

use crate::ids;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{
    CARD_RADIUS, CardFace, CardFrame, CardNumbers, CardSize, HAND_H, HAND_W, Handler, InfoCard,
    StatValues, Ui, card as card_part, face_down_card, labelled,
};

use crate::input::Touch;
use crate::lift::{GROWN, lift_shadow, lifted, reading_line};
use crate::overlay::{Spot, large};
use crate::scene::{BoardScene, Mark};
use crate::veil::{card_veil, hold};
use crate::view::pulse;

/// 手札を重ねずに並べる送り。札の間を8空ける。
const STEP: f32 = 108.;
/// 手札を並べる幅。収まらなければ札の大きさを変えずに間隔を詰める。
const ROW_W: f32 = 808.;
/// 体力の右の余白と、重なるときに次の札の左端との間に残す余白。
pub(crate) const STAT_RIGHT: f32 = 7.;
const STAT_CLEAR: f32 = 5.;

/// 手札の `count` 枚を並べたときの、1枚ごとの送り（左端から次の左端まで）。
fn hand_step(count: usize) -> f32 {
    match count {
        0 | 1 => 0.,
        _ => STEP.min((ROW_W - HAND_W) / (count - 1) as f32),
    }
}

/// 次の札に隠れる幅。
fn covered(slot: usize, count: usize) -> f32 {
    if slot + 1 < count {
        (HAND_W - hand_step(count)).max(0.)
    } else {
        0.
    }
}

/// 体力の右の余白。次の札が重なるなら、隠れない所まで内側へ寄せる。
fn stat_right(slot: usize, count: usize) -> f32 {
    match covered(slot, count) {
        0. => STAT_RIGHT,
        covered => covered + STAT_CLEAR,
    }
}

/// 低い窓で上に隠れた札を、マウスを乗せている間だけ下へ出す。
pub(crate) struct Peek {
    /// 隠れている高さ。0なら出さない。
    pub cut: f32,
    /// いま出している札。
    pub out: Option<usize>,
    /// マウスが札に乗ったときと離れたときに呼ぶ。
    pub hover: Handler<(usize, bool)>,
}

/// 対象の選択中に表示するプレイした札の倍率と位置。上の席の手札の下で、場の左の空いた所。
const PLAYING_SCALE: f32 = 1.3;
const PLAYING_LEFT: f32 = 12.;
const PLAYING_TOP: f32 = 160.;

/// `seat` の手札の段。`top` は札の上端。裏か表かで大きさも間隔も変えない。
pub(crate) fn hand_row(
    ui: Ui,
    scene: &BoardScene,
    seat: Seat,
    top: f32,
    peek: Option<&Peek>,
    touch: Touch<'_>,
) -> AnyElement {
    let view = scene.board.seat(seat);
    let marks: Vec<Mark> = (0..view.hand.len())
        .map(|slot| scene.marks.at(Zone::hand(seat, slot)))
        .collect();
    let count = view.hand.len();
    let step = hand_step(count);
    let left = (ROW_W - HAND_W - step * count.saturating_sub(1) as f32) / 2.;
    let out = peek.and_then(|peek| peek.out).filter(|&out| out < count);
    // 右の札を上にする。浮いた札はその上、出した札はどれよりも上。
    let mut order: Vec<usize> = (0..count).filter(|&slot| Some(slot) != out).collect();
    // 【融合】で盤面の上に並べた札は、手札から抜く。残りの札は詰めない。
    if let Some(prompt) = &scene.fusion {
        order.retain(|&slot| {
            let zone = Zone::hand(seat, slot);
            prompt.card != zone && !prompt.offers(zone)
        });
    }
    order.sort_by_key(|&slot| marks[slot].lifted());
    order.extend(out);
    let tiles = order.into_iter().map(|slot| {
        let mark = marks[slot];
        let lift = match peek {
            Some(peek) if out == Some(slot) => peek.cut,
            _ => 0.,
        };
        let right = stat_right(slot, count);
        let tile = hand_tile(ui, seat, slot, &view.hand[slot], mark, right, touch);
        let shadow = |x: f32, y: f32, blur: f32, opacity: f32| BoxShadow {
            color: black().opacity(opacity),
            offset: point(px(x * ui.zoom), px(y * ui.zoom)),
            blur_radius: px(blur * ui.zoom),
            spread_radius: px(0.),
            inset: false,
        };
        // 出した札の元の場所も範囲に残し、札が動いたせいで出入りを繰り返さないようにする。
        let slot_box = div()
            .id(ids::hand_slot(seat, slot))
            .absolute()
            .top_0()
            .left(unit(left + slot as f32 * step))
            .w(unit(HAND_W))
            .h(unit(HAND_H + lift))
            .pt(unit(lift))
            .child(lifted(
                ids::lift(Zone::hand(seat, slot)),
                (HAND_W, HAND_H),
                if mark.lifted() { GROWN } else { 1. },
                div()
                    .rounded(unit(CARD_RADIUS))
                    .shadow(if lift > 0. {
                        vec![shadow(0., 6., 14., 0.7)]
                    } else if mark.lifted() {
                        lift_shadow(ui, mark)
                    } else {
                        vec![shadow(-3., 0., 6., 0.45)]
                    })
                    .child(tile)
                    .when(mark.dark, |tile| {
                        tile.child(card_veil(ui, 0., (HAND_W, HAND_H)))
                    })
                    .into_any_element(),
            ));
        match peek {
            Some(peek) => {
                let hover = peek.hover.clone();
                slot_box
                    // 重なった札では、いちばん上の1枚だけに乗ったとみなす。
                    .occlude()
                    .on_hover(move |&over, window, cx| hover(&(slot, over), window, cx))
            }
            None => slot_box,
        }
    });
    labelled(
        ids::hand_row(seat),
        Role::Group,
        format!("hand-row-{}", ids::seat(seat)),
    )
    .absolute()
    .left(unit(126.))
    .top(unit(top))
    .w(unit(ROW_W))
    .h(unit(HAND_H))
    .children(tiles)
    .test_support()
    .into_any_element()
}

/// 対象の選択中はどちらの席でも、プレイした札を盤面の左に手札より大きく出す。
/// クリックしても何も起きない。
pub(crate) fn played_card(ui: Ui, playing: &PlayingCard) -> AnyElement {
    let card = HandView::FaceUp(playing.card.clone());
    let spot = Spot {
        size: (HAND_W, HAND_H),
        scale: PLAYING_SCALE,
        left: PLAYING_LEFT,
        middle: PLAYING_TOP + HAND_H * PLAYING_SCALE / 2.,
    };
    large(ui, ids::playing(playing.seat), spot, |ui, id| {
        let size = CardSize::hand(HAND_W, STAT_RIGHT);
        hold(
            true,
            hand_card(ui, id, &card, size, CardFrame::Plain, false),
        )
    })
}

/// 手札のカード。`right` は体力の右の余白。
fn hand_tile(
    ui: Ui,
    seat: Seat,
    slot: usize,
    card: &HandView,
    mark: Mark,
    right: f32,
    touch: Touch<'_>,
) -> AnyElement {
    let zone = Zone::hand(seat, slot);
    let on_click = touch.press(zone, info_of(card));
    let id = ids::hand(seat, slot);
    let size = CardSize::hand(HAND_W, right);
    let mut tile = hand_card(ui, id, card, size, mark.frame(), false)
        .aria_selected(mark.selected)
        .on_click(on_click);
    if let HandView::FaceUp(face) = card {
        if mark.source {
            tile = touch.drag_source(tile, zone, face.name.clone(), ui.zoom);
        }
        if mark.target {
            tile = tile.child(pulse(
                ui.palette,
                format!("pulse-hand-{}-{slot}", ids::seat(seat)),
                5.,
            ));
        }
        if mark.reading {
            tile = tile.child(reading_line(ui, zone));
        }
    }
    tile.test_support().into_any_element()
}

/// カード情報の欄に出す内容。伏せた手札は名前を持たないので `None`。
pub(crate) fn info_of(card: &HandView) -> Option<InfoCard> {
    match card {
        HandView::Hidden => None,
        HandView::FaceUp(face) => face.info.clone().map(|info| InfoCard {
            image_key: face.image_key.clone(),
            info,
        }),
    }
}

/// 手札の札の見た目。`dimmed` なら絵を暗くする。操作は呼び出し側が付ける。
pub(crate) fn hand_card(
    ui: Ui,
    id: impl Into<ElementId>,
    card: &HandView,
    size: CardSize,
    frame: CardFrame,
    dimmed: bool,
) -> Stateful<Div> {
    let label = ui.labels.hand_card(card).join(" ");
    let HandView::FaceUp(face) = card else {
        return face_down_card(ui, id, label, size, frame);
    };
    let stats = face.stats;
    let numbers = match stats {
        Some(stats) if stats.is_follower => CardNumbers::Stats(StatValues {
            atk: stats.atk,
            life: stats.life,
            printed_atk: stats.printed_atk,
            printed_life: stats.printed_life,
            max_life: None,
        }),
        Some(stats) => CardNumbers::Kind {
            label: ui.labels.card_kind(stats.kind),
            count: None,
        },
        None => CardNumbers::Blank,
    };
    let part = CardFace {
        name: &face.name,
        class: face.class,
        kind: stats.map(|stats| stats.kind),
        image_key: face.image_key.as_deref(),
        evolution: Evolution::None,
        cost: stats.map(|stats| (stats.cost, stats.printed_cost)),
        keywords: Vec::new(),
        numbers,
        unusable: dimmed,
    };
    card_part(ui, id, label, size, &part, frame)
}

#[cfg(test)]
mod tests {
    use cardsim_app::{CardId, CardInfo, CardKind, HandCardView, HandStats, Labels};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, Context, Render, TestAppContext, Window};

    use crate::testing::{self, Log, recording};
    use cardsim_gui_parts::art::ArtStore;

    use super::*;

    fn face_up(name: &str) -> HandView {
        HandView::FaceUp(HandCardView {
            instance: cardsim_app::InstanceId(0),
            id: CardId::new(1),
            name: name.to_string(),
            image_key: None,
            class: None,
            stats: Some(HandStats {
                cost: 2,
                printed_cost: 2,
                kind: CardKind::Follower,
                is_follower: true,
                atk: 2,
                life: 2,
                printed_atk: 2,
                printed_life: 2,
            }),
            info: Some(CardInfo {
                id: CardId::new(1),
                name: name.to_string(),
                cost: 2,
                kind: CardKind::Follower,
                atk: 2,
                life: 2,
                tribes: Vec::new(),
                text: String::new(),
                evolved: None,
                alt_forms: Vec::new(),
            }),
            counts: Vec::new(),
        })
    }

    /// 先攻の手札の0番（表・つかめる）と1番（裏）を並べる。
    struct Host {
        cards: [HandView; 2],
        art: ArtStore,
        log: Log,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ui = Ui {
                palette: cardsim_gui_parts::palette::current(cx),
                labels: Labels::JA,
                art: &self.art,
                zoom: 1.,
            };
            let input = recording(&self.log);
            let touch = Touch {
                input: &input,
                operable: true,
            };
            let source = Mark {
                source: true,
                ..Mark::default()
            };
            div()
                .size_full()
                .flex()
                .gap(gpui_kit::px(40.))
                .child(hand_tile(
                    ui,
                    Seat::First,
                    0,
                    &self.cards[0],
                    source,
                    STAT_RIGHT,
                    touch,
                ))
                .child(hand_tile(
                    ui,
                    Seat::First,
                    1,
                    &self.cards[1],
                    Mark::default(),
                    STAT_RIGHT,
                    touch,
                ))
        }
    }

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Log) {
        let log = Log::default();
        let host = Host {
            cards: [face_up("a"), HandView::Hidden],
            art: ArtStore::new(None),
            log: log.clone(),
        };
        (testing::open(cx, move || host), log)
    }

    /// 7枚までは間隔を8ずつ空け、8枚以上は幅808に収める。
    #[test]
    fn the_hand_spreads_to_seven_and_overlaps_to_fit_808() {
        for (count, step) in [(1, 0.), (2, 108.), (7, 108.), (8, 708. / 7.), (9, 88.5)] {
            assert_eq!(hand_step(count), step, "{count}");
        }
        assert_eq!(hand_step(9) * 8. + 100., 808.);
    }

    /// 9枚では次の札が11.5だけ重なるので、体力の右の余白をさらに5足して16.5にする。右端の札だけは7のまま。
    #[test]
    fn a_covered_card_moves_its_life_clear_of_the_next_card() {
        assert_eq!(stat_right(0, 7), 7.);
        assert_eq!(stat_right(0, 9), 16.5);
        assert_eq!(stat_right(7, 9), 16.5);
        assert_eq!(stat_right(8, 9), 7.);
    }

    /// 表向きのカードをクリックすると、場所を返す前にカードの詳細を返す。
    #[gpui_kit::test]
    fn a_click_on_a_face_up_hand_card_inspects_it_and_then_presses_its_zone(
        cx: &mut TestAppContext,
    ) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::hand(Seat::First, 0), cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), ["inspect a", "press hand-first-0"]);
    }

    /// 裏のカードのクリックはカード情報の欄を変えず、場所だけを返す。
    #[gpui_kit::test]
    fn a_click_on_a_face_down_hand_card_only_presses_its_zone(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::hand(Seat::First, 1), cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), ["press hand-first-1"]);
    }

    /// つかめる手札は、つかみ始めたことを返す。
    #[gpui_kit::test]
    fn dragging_a_source_hand_card_reports_the_drag(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.drag_to(ids::hand(Seat::First, 0), ids::hand(Seat::First, 1), cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), ["drag hand-first-0"]);
    }
}
