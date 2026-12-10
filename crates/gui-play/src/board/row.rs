//! 場の段と場のカード。表示データと色を受けて描き、入力は [`BoardInput`] で呼び側へ返す。

use cardsim_app::{BoardCardView, Evolution, Seat, Zone};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px};

use crate::ids;
use cardsim_gui_parts::art::card_art_size;
use cardsim_gui_parts::widgets::{
    ART_H, ART_RADIUS, ArtBox, BOARD_W, BORDER, CARD_H, CARD_RADIUS, ORNAMENT_H, StatLayout,
    StatValues, Ui, WIDE_W, card_strip, cost_badge, empty_slot, keyword_chips, kind_row, labelled,
    name_line, ornament, picture_area, stats_row,
};

use super::super::screen::{Mark, PlayScreen};
use super::super::view::InfoCard;
use super::{BOARD_GAP, BoardInput, FIELD_ROW_H, drag_source, droppable, pulse};

/// `seat` の場の段。空いた所のクリックとドロップも受ける。
pub(crate) fn board_row(ui: Ui, screen: &PlayScreen, seat: Seat, input: &BoardInput) -> AnyElement {
    let palette = ui.palette;
    let view = screen.board.seat(seat);
    let zone = Zone::field(seat);
    let target = screen.mark(zone).target;
    let press = input.press.clone();
    let mut row = labelled(
        ids::field(seat),
        Role::Group,
        format!("field-{}", ids::seat(seat)),
    )
    .flex()
    .w(px(super::row_width(screen, seat)))
    .justify_center()
    .items_end()
    .gap(px(BOARD_GAP))
    .h(px(FIELD_ROW_H))
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        press(&zone, window, cx);
    });
    row = droppable(ui, row, screen.droppers(zone), zone, input);
    for slot in 0..5 {
        row = row.child(match view.board_card(slot) {
            Some(card) => {
                let zone = Zone::board(seat, card.slot);
                board_tile(
                    ui,
                    seat,
                    card,
                    screen.mark(zone),
                    screen.droppers(zone),
                    input,
                )
            }
            None => empty_slot(palette, BOARD_W, CARD_H).into_any_element(),
        });
    }
    if target {
        row = row
            .child(pulse(
                palette,
                format!("pulse-field-{}", ids::seat(seat)),
                8.,
            ))
            // 対象の枠は行の高さを変えないよう、上に重ねる。
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .rounded(px(8.))
                    .border_2()
                    .border_color(palette.target),
            );
    }
    row.test_support().into_any_element()
}

/// 場のカード。`drops` はこのカードへ落とせるカードの位置。
fn board_tile(
    ui: Ui,
    seat: Seat,
    card: &BoardCardView,
    mark: Mark,
    drops: Vec<Zone>,
    input: &BoardInput,
) -> AnyElement {
    let palette = ui.palette;
    let zone = Zone::board(seat, card.slot);
    let lines = ui.labels.board_card(card);
    let border = if mark.selected {
        palette.picked
    } else if mark.hovered || mark.target {
        palette.target
    } else if mark.source {
        palette.source
    } else {
        palette.border
    };
    let wide = card.evolution == Evolution::SuperEvolved;
    let width = if wide { WIDE_W } else { BOARD_W };
    let keywords: Vec<String> = ui
        .labels
        .keywords(card.keywords)
        .into_iter()
        .map(str::to_string)
        .collect();
    let art_size = card_art_size(card.evolution);
    let picture = picture_area(
        palette,
        ui.art,
        card.image_key.as_deref(),
        art_size,
        &card.name,
        ArtBox {
            width: width - BORDER * 2.,
            height: ART_H,
            radius: ART_RADIUS,
        },
        card.dimmed,
    )
    .child(cost_badge(
        palette,
        card.stats.cost,
        card.stats.printed_cost,
    ))
    .when(!keywords.is_empty(), |picture| {
        picture.child(keyword_chips(palette, keywords))
    });
    let layout = StatLayout {
        in_hand: false,
        tight: false,
    };
    let stats = if card.is_follower {
        stats_row(
            palette,
            StatValues {
                atk: card.stats.atk,
                life: card.stats.life,
                printed_atk: card.stats.printed_atk,
                printed_life: card.stats.printed_life,
                max_life: Some(card.stats.max_life),
            },
            layout,
        )
    } else {
        // カウントダウンがあるアミュレットは、種類の名前ではなく「カウントダウン」と数。
        let label = if card.countdown.is_some() {
            ui.labels.countdown()
        } else {
            ui.labels.card_kind(card.kind)
        };
        kind_row(palette, label, card.countdown, layout)
    };
    // 盤面が変わる前のカードを右の欄に出す。
    let info = card.info.clone().map(|info| InfoCard {
        image_key: card.image_key.clone(),
        info,
    });
    let (inspect, press) = (input.inspect.clone(), input.press.clone());
    // 進化の飾りはカードの上に重ねて張り出す（見本の`.orn`はz-index 2）。
    let mut wrapper = div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(FIELD_ROW_H))
        .pt(px(ORNAMENT_H));
    let mut tile = labelled(ids::board(seat, card.slot), Role::Image, lines.join(" "))
        .aria_selected(mark.selected)
        .w(px(width))
        .h(px(CARD_H))
        .rounded(px(CARD_RADIUS))
        .border(px(BORDER))
        .border_color(border)
        .bg(palette.panel2)
        .overflow_hidden()
        .flex()
        .flex_col()
        .cursor_pointer()
        .child(picture)
        .child(
            card_strip(palette, card.evolution)
                .child(name_line(&card.name, false))
                .child(stats),
        )
        .on_click(move |_, window, cx| {
            if let Some(card) = &info {
                inspect(card, window, cx);
            }
            cx.stop_propagation();
            press(&zone, window, cx);
        });
    if mark.source {
        tile = drag_source(tile, zone, card.name.clone(), input);
    }
    tile = droppable(ui, tile, drops, zone, input);
    if mark.target {
        tile = tile.child(pulse(
            palette,
            format!("pulse-board-{}-{}", ids::seat(seat), card.slot),
            6.,
        ));
    }
    wrapper = wrapper.child(tile.test_support());
    if let Some(ornament) = ornament(palette, card.evolution) {
        wrapper = wrapper.child(ornament);
    }
    wrapper.into_any_element()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use cardsim_app::{
        BoardStats, CardId, CardInfo, CardKind, InstanceId, Keywords, Labels, Seat, Zone,
    };
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Bounds, Context, Render, TestAppContext, Window, WindowBounds,
        WindowOptions,
    };

    use crate::drag::DragPreview;
    use crate::ids;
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

    fn follower(slot: usize, name: &str) -> BoardCardView {
        let stats = BoardStats {
            atk: 2,
            life: 2,
            max_life: 2,
            cost: 2,
            printed_cost: 2,
            printed_atk: 2,
            printed_life: 2,
        };
        BoardCardView {
            slot,
            instance: InstanceId(slot as u32 + 1),
            id: CardId::new(1),
            name: name.to_string(),
            image_key: None,
            evolution: Evolution::None,
            keywords: Keywords::default(),
            dimmed: false,
            is_follower: true,
            kind: CardKind::Follower,
            stats,
            countdown: None,
            sigils: 0,
            has_sigils: false,
            sigil_kind: None,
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
        }
    }

    /// 先攻の場の0番（つかめる）と1番（0番を落とせる）を並べる。
    struct Host {
        cards: [BoardCardView; 2],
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
                .child(board_tile(
                    ui,
                    Seat::First,
                    &self.cards[0],
                    source,
                    Vec::new(),
                    &input,
                ))
                .child(board_tile(
                    ui,
                    Seat::First,
                    &self.cards[1],
                    Mark::default(),
                    vec![Zone::board(Seat::First, 0)],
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
                        cards: [follower(0, "a"), follower(1, "b")],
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

    /// クリックはカードを右の欄に出してから場所を返す。順は `PlayView` の処理が頼る。
    #[gpui_kit::test]
    fn a_click_on_a_board_card_inspects_it_and_then_presses_its_zone(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::board(Seat::First, 1), cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), ["inspect b", "press board-first-1"]);
    }

    /// つかめるカードを落とせるカードへ運ぶと、つかんだことと落とした先を返す。
    #[gpui_kit::test]
    fn dragging_a_source_onto_a_drop_target_reports_the_drag_and_the_drop(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.drag_to(ids::board(Seat::First, 0), ids::board(Seat::First, 1), cx);
        })
        .expect("the window is open");
        assert_eq!(
            *log.borrow(),
            ["drag board-first-0", "drop board-first-0 board-first-1"]
        );
    }
}
