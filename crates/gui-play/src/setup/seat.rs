//! 片側の枠。席の呼び名、操作、デッキの名前と判定、コスト曲線、カードの行。

use cardsim_app::{DeckJudgment, DeckView, GameForm};
use cardsim_gui_parts::art::{ArtSize, Drawn};
use cardsim_gui_parts::widgets::{CardRow, Ui, card_row, cost_curve, labelled};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FontWeight, IntoElement, ObjectFit, ParentElement, Role, TestSupportExt as _,
    canvas, div, img, px,
};

use super::pickers::{cpu_name, deck_name};
use super::state::SetupDeck;
use super::{Setup, SetupInput};
use crate::ids;

/// 目印の絵の一辺。
const FACE: f32 = 62.;
/// デッキ名の欄の幅の下限。
const NAME_MIN_W: f32 = 160.;
/// カード一覧の1列あたりの最小幅。2列が入らなければ1列にする。
const COLUMN_MIN_W: f32 = 180.;

/// 枠 `side`（0が左）。
pub(super) fn frame(
    ui: Ui,
    setup: &Setup,
    side: usize,
    input: &SetupInput,
    cx: &App,
) -> AnyElement {
    let palette = ui.palette;
    let seat = ui.labels.setup_seat_name(setup.new_game.form, side);
    let bounds = setup.anchors[side].frame.clone();
    let mut frame = v_flex()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .rounded(px(6.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .child(
            canvas(move |area, _, _| bounds.set(Some(area)), |_, (), _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .child(
            h_flex()
                .flex_none()
                .h(px(32.))
                .px(px(12.))
                .bg(palette.menu_bar)
                .border_b_1()
                .border_color(palette.border)
                .child(
                    labelled(ids::play_seat(side), Role::Label, seat)
                        .font_weight(FontWeight::BOLD)
                        .child(seat)
                        .test_support(),
                ),
        )
        .child(driver(ui, setup, side, input));
    if let Some(deck) = setup.deck(side) {
        let view = &deck.view;
        frame = frame
            .child(head(ui, setup, side, view, input, cx))
            .children(trouble(ui, setup, side, &view.judgment))
            .child(cost_curve(palette, ids::play_curve(side), &view.curve).test_support())
            .child(rows(ui, side, deck));
    }
    frame.into_any_element()
}

/// 操作の欄。人なら「手動」、CPUなら名前と短い説明。
fn driver(ui: Ui, setup: &Setup, side: usize, input: &SetupInput) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let agent = match setup.new_game.form {
        GameForm::AgainstAgent => side == 1,
        GameForm::Manual => false,
        GameForm::Agents => true,
    };
    let row = h_flex()
        .flex_none()
        .h(px(38.))
        .px(px(12.))
        .gap(px(10.))
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .flex_none()
                .text_color(palette.muted)
                .child(labels.driver_heading()),
        );
    if !agent {
        return row
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(labels.driver_manual()),
            )
            .into_any_element();
    }
    row.child(cpu_name(ui, setup, side, input))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(palette.muted)
                .child(labels.agent_kind_note(setup.new_game.agent)),
        )
        .into_any_element()
}

/// デッキ名、クラス、判定、枚数、目印の絵。
fn head(
    ui: Ui,
    setup: &Setup,
    side: usize,
    view: &DeckView,
    input: &SetupInput,
    cx: &App,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let color = match view.judgment {
        DeckJudgment::Usable => palette.text,
        DeckJudgment::Short { .. } => palette.accent,
        DeckJudgment::Unusable { .. } => palette.down,
    };
    let class = labels.class_name(view.class);
    let judgment = labels.deck_judgment(&view.judgment);
    let count = labels.deck_card_count(view.cards);
    let summary = format!("{class} {judgment} {count}");
    let faces = view.faces.iter().map(|key| face(ui, key));
    h_flex()
        .flex_none()
        .p(px(12.))
        .gap(px(12.))
        .border_l_4()
        .border_color(palette.classes.of(view.class))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(NAME_MIN_W))
                .items_start()
                .gap(px(5.))
                .child(deck_name(ui, setup, side, view, input, cx))
                .child(
                    labelled(ids::play_judgment(side), Role::Label, summary)
                        .flex()
                        .gap(px(12.))
                        .child(div().text_color(palette.muted).child(class))
                        .child(div().text_color(color).child(judgment))
                        .child(div().text_color(palette.muted).child(count))
                        .test_support(),
                ),
        )
        // 幅が足りなければ、名前を残して目印の絵を1枚ずつ減らす。入らない絵は次の行へ回して切る。
        // 先頭に幅0の要素を置き、1枚も入らないときは最初の絵から折り返して隠す。
        .child(
            h_flex()
                .min_w_0()
                .h(px(FACE))
                .flex_wrap()
                .overflow_hidden()
                .gap(px(6.))
                .child(div().h(px(FACE)))
                .children(faces),
        )
        .into_any_element()
}

/// 目印の絵1枚。
fn face(ui: Ui, key: &str) -> gpui_kit::Div {
    let frame = div()
        .flex_none()
        .size(px(FACE))
        .rounded(px(6.))
        .border_1()
        .border_color(ui.palette.border)
        .overflow_hidden();
    match ui.art.drawn(Some(key), ArtSize::Card) {
        Drawn::Picture(image) => frame.child(
            img(image)
                .size_full()
                .rounded(px(6.))
                .object_fit(ObjectFit::Cover),
        ),
        Drawn::Emblem | Drawn::Blank => frame.bg(ui.palette.placeholder),
    }
}

/// デッキを対局に使えない理由を示す帯。
fn trouble(ui: Ui, setup: &Setup, side: usize, judgment: &DeckJudgment) -> Option<AnyElement> {
    let palette = ui.palette;
    let (background, line) = match judgment {
        DeckJudgment::Usable => return None,
        DeckJudgment::Short { .. } => (palette.selected, palette.accent),
        DeckJudgment::Unusable { .. } => (palette.error_background, palette.down),
    };
    let lines = ui.labels.deck_trouble(judgment, setup.new_game.format);
    let text = lines.join("\n");
    Some(
        labelled(ids::play_trouble(side), Role::Status, text)
            .flex_none()
            .px(px(12.))
            .py(px(8.))
            .bg(background)
            .border_t_1()
            .border_color(palette.border)
            .font_weight(FontWeight::BOLD)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(3.))
                    .h_full()
                    .bg(line),
            )
            .children(lines.into_iter().map(|line| div().child(line)))
            .test_support()
            .into_any_element(),
    )
}

/// カードの行を2列に並べる。左の列から順に下へ進み、入りきらなければスクロールする。
/// 枠が狭ければ右の列を左の列の下へ回す。並びの順は変わらない。
fn rows(ui: Ui, side: usize, deck: &SetupDeck) -> AnyElement {
    let view = &deck.view;
    let split = view.rows.len().div_ceil(2);
    let column = |from: usize, rows: &[cardsim_app::DeckViewRow]| {
        let lines = rows.iter().enumerate().map(|(offset, row)| {
            let cost = i32::from(row.cost);
            let count = u8::try_from(row.copies).unwrap_or(u8::MAX);
            let card = CardRow {
                name: &row.name,
                cost: Some((cost, cost)),
                image_key: row.image_key.as_deref(),
                count,
                mark: row.unusable.then(|| {
                    cardsim_gui_parts::widgets::RowMark::Unusable(ui.labels.unusable_mark())
                }),
                picked: false,
            };
            let label = format!("{} {}", row.name, row.copies);
            card_row(ui, ids::play_card(side, from + offset), label, &card, None).test_support()
        });
        v_flex().flex_1().min_w(px(COLUMN_MIN_W)).children(lines)
    };
    let (left, right) = view.rows.split_at(split);
    h_flex()
        // デッキを替えたら先頭から見せる。
        .id(ids::play_cards(side, deck.stored.id))
        .flex_1()
        .min_h_0()
        .flex_wrap()
        .items_start()
        .content_start()
        .overflow_y_scroll()
        .border_t_1()
        .border_color(ui.palette.border)
        .child(column(0, left))
        .child(column(split, right))
        .into_any_element()
}
