//! 場の段と場のカード。表示データと色を受けて描き、入力は `Touch` を通して返す。

use cardsim_app::{BoardCardView, Evolution, Seat, Zone};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Div, ElementId, IntoElement, ParentElement, Role, Stateful, TestSupportExt as _,
    div,
};

use crate::ids;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{
    BOARD_W, CardFace, CardFrame, CardNumbers, CardSize, InfoCard, ORNAMENT_H, StatValues, Ui,
    card as card_part, labelled, ornament,
};

use crate::input::Touch;
use crate::lift::{
    GROWN, GROWN_WIDE, lift_shadow, lifted, lifted_while_pointed, reading_line, target_ring,
};
use crate::scene::{BoardScene, Mark};
use crate::veil::{VEIL, card_veil};
use crate::view::{FIELD_ROW_H, FIELD_ROW_W, pulse};

/// 場のカードの間隔。
const BOARD_GAP: f32 = 14.;

/// `seat` の場の段。空いた所のクリックとドロップも受ける。
pub(crate) fn board_row(ui: Ui, scene: &BoardScene, seat: Seat, touch: Touch<'_>) -> AnyElement {
    let palette = ui.palette;
    let view = scene.board.seat(seat);
    let zone = Zone::field(seat);
    let target = scene.marks.at(zone).target;
    let mut row = labelled(
        ids::field(seat),
        Role::Group,
        format!("field-{}", ids::seat(seat)),
    )
    .flex()
    .w(unit(FIELD_ROW_W))
    .justify_center()
    .items_end()
    .gap(unit(BOARD_GAP))
    .h(unit(FIELD_ROW_H))
    .on_click(touch.press_field(seat));
    row = touch.droppable(palette, row, scene.marks.droppers(zone), zone);
    let tiles = view.board.iter().map(|card| {
        let zone = Zone::board(seat, card.slot);
        let mut mark = scene.marks.at(zone);
        // 【モード】では、大きく出した札が使うカードを示すので、場では浮かせない。
        mark.using &= scene.mode.is_none();
        board_tile(ui, seat, card, mark, scene.marks.droppers(zone), touch)
    });
    // 上の席の場は、最も古い0番を右端に描く [rule:order.board]。カードの番号は変えない。
    row = if seat == scene.bottom {
        row.children(tiles)
    } else {
        row.children(tiles.rev())
    };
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
                    .rounded(unit(8.))
                    .border(unit(2.))
                    .border_color(palette.target),
            );
    }
    row.test_support().into_any_element()
}

/// 場のカードの見た目。操作は呼び出し側が付ける。
pub(crate) fn field_card(
    ui: Ui,
    id: ElementId,
    card: &BoardCardView,
    size: CardSize,
    frame: CardFrame,
) -> Stateful<Div> {
    let numbers = if card.is_follower {
        CardNumbers::Stats(StatValues {
            atk: card.stats.atk,
            life: card.stats.life,
            printed_atk: card.stats.printed_atk,
            printed_life: card.stats.printed_life,
            max_life: Some(card.stats.max_life),
        })
    } else {
        // アミュレットの【カウントダウン】や印は、カードの種類に代えて名前と数を表示する。
        let (label, count) = if card.countdown.is_some() {
            (ui.labels.countdown(), card.countdown)
        } else if card.has_sigils {
            (ui.labels.sigil(card.sigil_kind), Some(card.sigils))
        } else {
            (ui.labels.card_kind(card.kind), None)
        };
        CardNumbers::Kind { label, count }
    };
    let face = CardFace {
        name: &card.name,
        class: card.class,
        kind: Some(card.kind),
        image_key: card.image_key.as_deref(),
        evolution: card.evolution,
        cost: Some((card.stats.cost, card.stats.printed_cost)),
        keywords: ui
            .labels
            .keywords(card.keywords)
            .into_iter()
            .map(str::to_string)
            .collect(),
        numbers,
        unusable: false,
    };
    let label = ui.labels.board_card(card).join(" ");
    card_part(ui, id, label, size, &face, frame)
}

/// 場のカード。`drops` はこのカードへ落とせるカードの位置。
fn board_tile(
    ui: Ui,
    seat: Seat,
    card: &BoardCardView,
    mark: Mark,
    drops: &[Zone],
    touch: Touch<'_>,
) -> AnyElement {
    let palette = ui.palette;
    let zone = Zone::board(seat, card.slot);
    let size = if card.evolution == Evolution::SuperEvolved {
        CardSize::super_evolved()
    } else {
        CardSize::tile(BOARD_W)
    };
    let info = card.info.clone().map(|info| InfoCard {
        image_key: card.image_key.clone(),
        info,
    });
    // 進化の飾りはカードの上に重ねて張り出す（見本の`.orn`はz-index 2）。
    let mut wrapper = div()
        .relative()
        .flex_none()
        .w(unit(size.width()))
        .h(unit(FIELD_ROW_H))
        .pt(unit(ORNAMENT_H));
    let mut tile = field_card(ui, ids::board(seat, card.slot), card, size, mark.frame())
        .aria_selected(mark.selected)
        .on_click(touch.press(zone, info));
    if mark.lifted() {
        tile = tile.shadow(lift_shadow(ui, mark));
    } else if mark.ringed() {
        tile = tile.shadow(vec![target_ring(ui)]);
    }
    if mark.source {
        tile = touch.drag_source(tile, zone, card.name.clone(), ui.zoom);
    }
    tile = touch.droppable(palette, tile, drops, zone);
    if mark.target {
        tile = tile.child(pulse(
            palette,
            format!("pulse-board-{}-{}", ids::seat(seat), card.slot),
            6.,
        ));
    }
    if mark.reading {
        tile = tile.child(reading_line(ui, zone));
    }
    wrapper = wrapper.child(tile.test_support());
    if let Some(ornament) = ornament(palette, card.evolution) {
        wrapper = wrapper.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(mark.dark, |layer| layer.opacity(1. - VEIL))
                .child(ornament),
        );
    }
    if mark.dark {
        wrapper = wrapper.child(card_veil(ui, ORNAMENT_H, (size.width(), size.height())));
    }
    let grown = match card.evolution {
        Evolution::SuperEvolved => GROWN_WIDE,
        _ => GROWN,
    };
    let (id, room) = (ids::lift(zone), (size.width(), FIELD_ROW_H));
    let tile = wrapper.into_any_element();
    if mark.attacked && touch.operable {
        lifted_while_pointed(id, room, ORNAMENT_H, grown, tile)
    } else {
        lifted(id, room, if mark.lifted() { grown } else { 1. }, tile)
    }
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use cardsim_app::{
        BoardStats, CardId, CardInfo, CardKind, InstanceId, Keywords, Labels, Seat, Zone,
    };
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, Context, Render, TestAppContext, Window};

    use crate::testing::{self, Log, recording};
    use cardsim_gui_parts::art::ArtStore;

    use super::*;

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
            class: None,
            evolution: Evolution::None,
            keywords: Keywords::default(),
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
                evolved: None,
                alt_forms: Vec::new(),
            }),
            counts: Vec::new(),
        }
    }

    /// 先攻の場の0番（つかめる）と1番（0番を落とせる）を並べる。
    struct Host {
        cards: [BoardCardView; 2],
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
                .child(board_tile(
                    ui,
                    Seat::First,
                    &self.cards[0],
                    source,
                    &[],
                    touch,
                ))
                .child(board_tile(
                    ui,
                    Seat::First,
                    &self.cards[1],
                    Mark::default(),
                    &[Zone::board(Seat::First, 0)],
                    touch,
                ))
        }
    }

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Log) {
        let log = Log::default();
        let host = Host {
            cards: [follower(0, "a"), follower(1, "b")],
            art: ArtStore::new(None),
            log: log.clone(),
        };
        (testing::open(cx, move || host), log)
    }

    /// 場のカードをクリックすると、場所を返す前にカードの詳細を返す。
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
