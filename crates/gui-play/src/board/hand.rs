//! 手札の段と手札のカード。表示データと色を受けて描き、入力は [`BoardInput`] で呼び側へ返す。

use cardsim_app::{Evolution, HandView, Seat, Zone};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::ids;
use cardsim_gui_parts::art::ArtSize;
use cardsim_gui_parts::widgets::{
    ART_RADIUS, ArtBox, BORDER, CARD_RADIUS, HAND_ART_H, HAND_H, HAND_LIMIT, HAND_W, StatLayout,
    StatValues, Ui, card_back, card_strip, cost_badge, hand_overlaps, hand_step, kind_row,
    labelled, name_line, picture_area, stats_row,
};

use super::super::screen::{Mark, PlayScreen};
use super::super::view::InfoCard;
use super::{BoardInput, drag_source, pulse};

/// 手札の段の高さ。裏と表で変えない。
const HAND_ROW_H: f32 = HAND_H;

/// `seat` の手札の段。
pub(crate) fn hand_row(ui: Ui, screen: &PlayScreen, seat: Seat, input: &BoardInput) -> AnyElement {
    let palette = ui.palette;
    let view = screen.board.seat(seat);
    // 裏か表かで大きさも間隔も変えない。画面の位置が動かないようにする。
    let count = view.hand.len();
    let step = hand_step(count);
    let label = ui.labels.hand(seat == screen.bottom);
    let mut row = labelled(
        ids::hand_row(seat),
        Role::Group,
        format!("hand-row-{}", ids::seat(seat)),
    )
    .flex()
    .justify_center()
    .items_center()
    .gap(px(8.))
    .min_h(px(HAND_ROW_H))
    .child(
        v_flex()
            .min_w(px(48.))
            .items_center()
            .text_size(px(12.))
            .text_color(palette.muted)
            .child(label)
            .child(
                div()
                    .text_size(px(18.))
                    .text_color(palette.text)
                    .child(view.hand_len.to_string()),
            ),
    );
    // 重なった手札では体力を内側へ寄せる。その手札の全部のカードで揃える。
    let tight = hand_overlaps(count);
    // 枚数が変わっても入れ物の幅は変えない。カードは左から並べ、右のカードを上にする。
    let mut cards = div().relative().flex_none().w(px(HAND_LIMIT)).h(px(HAND_H));
    for (slot, card) in view.hand.iter().enumerate() {
        let mark = screen.mark(Zone::hand(view.seat, slot));
        cards = cards.child(
            div()
                .absolute()
                .top_0()
                .left(px(slot as f32 * step))
                .w(px(HAND_W))
                .h(px(HAND_H))
                .child(hand_tile(ui, view.seat, slot, card, mark, tight, input)),
        );
    }
    row = row.child(cards);
    row.test_support().into_any_element()
}

/// 手札のカード。`tight` は重なった手札で体力を内側へ寄せるか。
fn hand_tile(
    ui: Ui,
    seat: Seat,
    slot: usize,
    card: &HandView,
    mark: Mark,
    tight: bool,
    input: &BoardInput,
) -> AnyElement {
    let palette = ui.palette;
    let zone = Zone::hand(seat, slot);
    let lines = ui.labels.hand_card(card);
    let border = if mark.selected {
        palette.picked
    } else if mark.swap {
        palette.swap
    } else if mark.hovered || mark.target {
        palette.target
    } else if mark.source {
        palette.source
    } else {
        palette.border
    };
    // 伏せた手札は名前を持たないので、右の欄に出さず前の詳細をそのまま残す。
    let info = match card {
        HandView::Hidden => None,
        HandView::FaceUp(face) => face.info.clone().map(|info| InfoCard {
            image_key: face.image_key.clone(),
            info,
        }),
    };
    let (inspect, press) = (input.inspect.clone(), input.press.clone());
    let tile = labelled(ids::hand(seat, slot), Role::Image, lines.join(" "))
        .aria_selected(mark.selected || mark.swap)
        .w(px(HAND_W))
        .h(px(HAND_H))
        .rounded(px(CARD_RADIUS))
        .border(px(BORDER))
        .border_color(border)
        .overflow_hidden()
        .flex()
        .flex_col()
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            // マリガンでも手が確定する操作でも、クリックしたカードを右の欄に表示する。
            if let Some(card) = &info {
                inspect(card, window, cx);
            }
            cx.stop_propagation();
            press(&zone, window, cx);
        });
    match card {
        HandView::Hidden => tile
            .bg(palette.card_back_dark)
            .child(card_back(palette))
            .test_support()
            .into_any_element(),
        HandView::FaceUp(face) => {
            let stats = face.stats;
            let cost = stats.map(|stats| (stats.cost, stats.printed_cost));
            let hand_layout = StatLayout {
                in_hand: true,
                tight,
            };
            let mut tile = tile.bg(palette.panel2);
            let mut picture = picture_area(
                palette,
                ui.art,
                face.image_key.as_deref(),
                ArtSize::Card,
                &face.name,
                ArtBox {
                    width: HAND_W - BORDER * 2.,
                    height: HAND_ART_H,
                    radius: ART_RADIUS,
                },
                false,
            );
            if let Some((cost, printed)) = cost {
                picture = picture.child(cost_badge(palette, cost, printed));
            }
            tile = tile.child(picture).child(
                card_strip(palette, Evolution::None)
                    .child(name_line(&face.name, true))
                    .child(match stats {
                        Some(stats) if stats.is_follower => stats_row(
                            palette,
                            StatValues {
                                atk: stats.atk,
                                life: stats.life,
                                printed_atk: stats.printed_atk,
                                printed_life: stats.printed_life,
                                max_life: None,
                            },
                            hand_layout,
                        ),
                        Some(stats) => {
                            kind_row(palette, ui.labels.card_kind(stats.kind), None, hand_layout)
                        }
                        None => div().into_any_element(),
                    }),
            );
            if mark.swap {
                tile = tile.child(
                    div()
                        .absolute()
                        .top(px(30.))
                        .left_0()
                        .w_full()
                        .flex()
                        .justify_center()
                        .bg(palette.overlay)
                        .text_color(palette.swap)
                        .child(ui.labels.swap()),
                );
            }
            if mark.source {
                tile = drag_source(tile, zone, face.name.clone(), input);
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
    use std::cell::RefCell;
    use std::rc::Rc;

    use cardsim_app::{CardId, CardInfo, CardKind, HandCardView, HandStats, Labels};
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Bounds, Context, Render, TestAppContext, Window, WindowBounds,
        WindowOptions,
    };

    use crate::drag::DragPreview;
    use cardsim_gui_parts::art::ArtStore;

    use super::*;

    /// 部品の入力を文字の並びに書き留める。
    fn recording(log: &Rc<RefCell<Vec<String>>>) -> BoardInput {
        let (a, b, c, d) = (log.clone(), log.clone(), log.clone(), log.clone());
        BoardInput {
            inspect: Rc::new(move |card: &InfoCard, _, _| {
                a.borrow_mut().push(format!("inspect {}", card.info.name));
            }),
            press: Rc::new(move |zone: &Zone, _, _| {
                b.borrow_mut().push(format!("press {}", ids::zone(*zone)));
            }),
            drop: Rc::new(move |&(from, onto): &(Zone, Zone), _, _| {
                c.borrow_mut()
                    .push(format!("drop {} {}", ids::zone(from), ids::zone(onto)));
            }),
            drag: Rc::new(move |card, _, cx| {
                d.borrow_mut()
                    .push(format!("drag {}", ids::zone(card.from)));
                cx.new(|_| DragPreview::new(card.name.clone(), Rc::default(), Rc::default()))
            }),
        }
    }

    fn face_up(name: &str) -> HandView {
        HandView::FaceUp(HandCardView {
            id: CardId::new(1),
            name: name.to_string(),
            image_key: None,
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
        })
    }

    /// 先攻の手札の0番（表・つかめる）と1番（裏）を並べる。
    struct Host {
        cards: [HandView; 2],
        art: ArtStore,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ui = Ui {
                palette: cardsim_gui_parts::palette::current(cx),
                labels: Labels::JA,
                art: &self.art,
            };
            let input = recording(&self.log);
            let source = Mark {
                source: true,
                ..Mark::default()
            };
            div()
                .size_full()
                .flex()
                .gap(px(40.))
                .child(hand_tile(
                    ui,
                    Seat::First,
                    0,
                    &self.cards[0],
                    source,
                    false,
                    &input,
                ))
                .child(hand_tile(
                    ui,
                    Seat::First,
                    1,
                    &self.cards[1],
                    Mark::default(),
                    false,
                    &input,
                ))
        }
    }

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Rc<RefCell<Vec<String>>>) {
        cx.update(cardsim_gui_frame::init);
        let log = Rc::new(RefCell::new(Vec::new()));
        let host_log = log.clone();
        let window = cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::maximized(None, cx))),
                    ..Default::default()
                },
                cx,
                |_, cx| {
                    cx.new(|_| Host {
                        cards: [face_up("a"), HandView::Hidden],
                        art: ArtStore::new(None),
                        log: host_log,
                    })
                },
            )
            .expect("open the test window")
            .0
        });
        let handle = window.downcast::<Root>().expect("a Base Root").into();
        (handle, log)
    }

    /// 表のカードのクリックは、右の欄に出してから場所を返す。順は `PlayView` の処理が頼る。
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

    /// 裏のカードのクリックは右の欄を変えず、場所だけを返す。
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
