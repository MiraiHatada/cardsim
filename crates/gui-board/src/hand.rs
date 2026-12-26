//! 手札の段と手札のカード。表示データと色を受けて描き、入力は `Touch` を通して返す。

use cardsim_app::{Evolution, HandView, Seat, Zone};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, BoxShadow, IntoElement, ParentElement, Role, TestSupportExt as _, black, div,
    point, px,
};

use crate::ids;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{
    CardFace, CardNumbers, CardSize, HAND_H, HAND_W, Handler, StatValues, Ui, card as card_part,
    face_down_card, labelled,
};

use crate::input::{InfoCard, Touch};
use crate::scene::{BoardScene, Mark};
use crate::view::pulse;

/// 手札を重ねずに並べる送り。札の間を8空ける。
const STEP: f32 = 108.;
/// 手札を並べる幅。収まらなければ札の大きさを変えずに間隔を詰める。
const ROW_W: f32 = 808.;
/// 体力の右の余白と、重なるときに次の札の左端との間に残す余白。
const STAT_RIGHT: f32 = 7.;
const STAT_CLEAR: f32 = 5.;

/// 手札の `count` 枚を並べたときの、1枚ごとの送り（左端から次の左端まで）。
fn hand_step(count: usize) -> f32 {
    match count {
        0 | 1 => 0.,
        _ => STEP.min((ROW_W - HAND_W) / (count - 1) as f32),
    }
}

/// 体力の右の余白。次の札が重なるなら、隠れない所まで内側へ寄せる。
fn stat_right(slot: usize, count: usize) -> f32 {
    let step = hand_step(count);
    if slot + 1 < count && step < HAND_W {
        HAND_W + STAT_CLEAR - step
    } else {
        STAT_RIGHT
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
    let count = view.hand.len();
    let step = hand_step(count);
    let left = (ROW_W - HAND_W - step * count.saturating_sub(1) as f32) / 2.;
    let out = peek.and_then(|peek| peek.out).filter(|&out| out < count);
    // 右の札を上にする。出した札はどれよりも上。
    let order = (0..count).filter(|&slot| Some(slot) != out).chain(out);
    let tiles = order.map(|slot| {
        let mark = scene.marks.at(Zone::hand(seat, slot));
        let lift = match peek {
            Some(peek) if out == Some(slot) => peek.cut,
            _ => 0.,
        };
        let tile = hand_tile(
            ui,
            seat,
            slot,
            &view.hand[slot],
            mark,
            stat_right(slot, count),
            touch,
        );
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
            .child(
                div()
                    .rounded(unit(7.))
                    .shadow(vec![if lift > 0. {
                        shadow(0., 6., 14., 0.7)
                    } else {
                        shadow(-3., 0., 6., 0.45)
                    }])
                    .child(tile),
            );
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
    let palette = ui.palette;
    let zone = Zone::hand(seat, slot);
    let lines = ui.labels.hand_card(card);
    // 伏せた手札は名前を持たないので、カード情報の欄に出さず前の詳細をそのまま残す。
    let info = match card {
        HandView::Hidden => None,
        HandView::FaceUp(face) => face.info.clone().map(|info| InfoCard {
            image_key: face.image_key.clone(),
            info,
        }),
    };
    let on_click = touch.press(zone, info);
    let (id, label) = (ids::hand(seat, slot), lines.join(" "));
    let size = CardSize::hand(HAND_W, right);
    match card {
        HandView::Hidden => face_down_card(ui, id, label, size, mark.frame())
            .on_click(on_click)
            .test_support()
            .into_any_element(),
        HandView::FaceUp(face) => {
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
                unusable: false,
            };
            let mut tile = card_part(ui, id, label, size, &part, mark.frame()).on_click(on_click);
            if mark.swap {
                tile = tile.child(
                    div()
                        .absolute()
                        .top(unit(30.))
                        .left_0()
                        .w_full()
                        .flex()
                        .justify_center()
                        .bg(palette.label_on_art)
                        .text_color(palette.down_on_art)
                        .child(ui.labels.swap()),
                );
            }
            if mark.source {
                tile = touch.drag_source(tile, zone, face.name.clone());
            }
            if mark.target {
                tile = tile.child(pulse(
                    palette,
                    format!("pulse-hand-{}-{slot}", ids::seat(seat)),
                    5.,
                ));
            }
            tile.test_support().into_any_element()
        }
    }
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
                evo_text: None,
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
