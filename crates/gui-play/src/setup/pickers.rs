//! 名前の真下に開く一覧（デッキとCPU）。

use std::cell::Cell;
use std::rc::Rc;

use cardsim_app::{AgentKind, DeckId, DeckView};
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Handler, Ui, labelled};
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Selectable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Div, ElementId, Focusable as _, FontWeight, IntoElement,
    ParentElement, Pixels, RenderOnce, Role, SharedString, Stateful, StyleRefinement,
    TestSupportExt as _, Window, canvas, div, px,
};

use super::state::{Anchors, SetupDeck, matches};
use super::{Picker, Setup, SetupInput};
use crate::ids;

/// デッキの一覧の幅と高さの上限。
const DECK_W: f32 = 400.;
const DECK_MAX_H: f32 = 480.;
/// デッキ一覧の下端と枠の下端の間に残す余白。
const BOTTOM_GAP: f32 = 10.;
/// ボタンと一覧の間隔。
const DROP_GAP: f32 = 4.;
/// CPUの一覧の幅と行の高さ。
const CPU_W: f32 = 360.;
const CPU_ROW_H: f32 = 52.;

/// 一覧を開くボタン。`Popover` のトリガーに使う。
#[derive(IntoElement)]
struct Trigger {
    body: AnyElement,
    selected: bool,
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for Trigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.body
    }
}

/// 一覧を開くボタンの枠と文字。開いている間は地をホバーの色にする。
fn trigger(
    ui: Ui,
    id: ElementId,
    label: impl Into<SharedString>,
    open: bool,
    bounds: Option<Rc<Cell<Option<Bounds<Pixels>>>>>,
) -> Stateful<Div> {
    let palette = ui.palette;
    let label = label.into();
    labelled(id, Role::Button, label.clone())
        .flex()
        .items_center()
        .gap(px(10.))
        .max_w_full()
        .px(px(8.))
        .py(px(2.))
        .border_1()
        .border_color(palette.border)
        .rounded(px(5.))
        .cursor_default()
        .when(open, |button| button.bg(palette.hover))
        .hover(|style| style.bg(palette.hover))
        .when_some(bounds, |button, bounds| {
            button.child(
                canvas(move |area, _, _| bounds.set(Some(area)), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
        })
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        )
        .child(div().flex_none().text_color(palette.muted).child("▾"))
}

/// 一覧の背景と枠。青は選んでいる行だけに使うので、枠は入力欄と同じ灰色にする。
fn surface(palette: &'static Palette, id: &'static str, width: f32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .w(px(width))
        .overflow_hidden()
        .bg(palette.panel2)
        .border_1()
        .border_color(palette.field_border)
        .rounded(px(6.))
        .shadow_lg()
        .text_size(px(13.))
        .text_color(palette.text)
}

/// 枠 `side` のデッキの名前。押すとデッキの一覧が開く。
pub(super) fn deck_name(
    ui: Ui,
    setup: &Setup,
    side: usize,
    view: &DeckView,
    input: &SetupInput,
    cx: &App,
) -> AnyElement {
    let picker = Picker::Deck(side);
    let open = setup.open == Some(picker);
    let body = trigger(
        ui,
        ids::play_change(side),
        view.name.clone(),
        open,
        Some(setup.anchors[side].name.clone()),
    )
    .ml(px(-9.))
    .mt(px(-4.))
    .mb(px(-2.))
    .text_size(px(20.))
    .font_weight(FontWeight::BOLD)
    .test_support()
    .into_any_element();
    let anchors = setup.anchors[side].clone();
    let rows = open.then(|| DeckRows::new(ui, setup, side, input, cx));
    let search = setup.search_field.as_ref().map(|field| field.input.clone());
    let on_change = input.open.clone();
    let mut popover = Popover::new(ids::id(format!("play-deck-popover-{side}")))
        .appearance(false)
        // ボタンの親要素を欄の幅いっぱいに広げる。指定しないとデッキ名が最小幅まで縮む。
        .trigger_style(StyleRefinement::default().flex().w_full())
        .open(open)
        .on_open_change(move |open, window, cx| on_change(&(picker, *open), window, cx))
        .trigger(Trigger {
            body,
            selected: false,
        });
    // 一覧を開いたら検索欄にフォーカスを移す。
    if let Some(search) = &search {
        popover = popover.track_focus(&search.focus_handle(cx));
    }
    let Some(rows) = rows else {
        return popover.into_any_element();
    };
    let rows = Rc::new(rows);
    let palette = ui.palette;
    let toggle = input.toggle_unusable.clone();
    let unusable = ui.labels;
    popover
        .content(move |_, window, _| {
            let height = deck_list_height(&anchors, window.viewport_size().height);
            let search_area = div()
                .id(ids::PLAY_DECK_SEARCH)
                .flex_none()
                .p(px(8.))
                .border_b_1()
                .border_color(palette.border)
                .when_some(search.clone(), |area, search| {
                    // 開いている間はいつもここに打てるので、フォーカスの枠を出さない。
                    area.child(Input::new(&search).appearance(false))
                })
                .test_support();
            let list = v_flex()
                .id("play-deck-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows.listed.iter().map(|row| row.element(palette)))
                .children(
                    rows.unusable_open
                        .then(|| rows.unusable.iter().map(|row| row.element(palette)))
                        .into_iter()
                        .flatten(),
                );
            // 使用不可のデッキしかなければ畳めないので、開閉の行を出さない。
            let fold = (!rows.unusable.is_empty() && !rows.listed.is_empty()).then(|| {
                let mark = if rows.unusable_open { "▾" } else { "▸" };
                let text = unusable.unusable_decks(rows.unusable.len());
                let toggle = toggle.clone();
                labelled(ids::PLAY_DECK_UNUSABLE, Role::Button, text.clone())
                    .flex_none()
                    .px(px(12.))
                    .py(px(7.))
                    .border_t_1()
                    .border_color(palette.border)
                    .text_color(palette.muted)
                    .hover(|style| style.bg(palette.hover))
                    .on_click(move |_, window, cx| toggle(&(), window, cx))
                    .child(format!("{mark}　{text}"))
                    .test_support()
            });
            surface(palette, ids::PLAY_DECK_PICKER, DECK_W)
                .h(px(height))
                .child(search_area)
                .child(list)
                .children(fold)
                .test_support()
        })
        .into_any_element()
}

/// 一覧の高さ。枠の下端も窓の下端も越えないようにする。位置が分からないうちは上限にする。
fn deck_list_height(anchors: &Anchors, window_bottom: Pixels) -> f32 {
    anchors
        .frame
        .get()
        .zip(anchors.name.get())
        .map_or(DECK_MAX_H, |(frame, name)| {
            let bottom = frame.bottom().min(window_bottom);
            let room = bottom - name.bottom() - px(BOTTOM_GAP + DROP_GAP);
            room.as_f32().clamp(0., DECK_MAX_H)
        })
}

/// デッキの一覧の中身。開いている間だけ作る。
struct DeckRows {
    listed: Vec<DeckRow>,
    /// 下の1行に畳むデッキ。
    unusable: Vec<DeckRow>,
    unusable_open: bool,
}

impl DeckRows {
    fn new(ui: Ui, setup: &Setup, side: usize, input: &SetupInput, cx: &App) -> Self {
        let query = setup.search(cx);
        let row = |deck: &SetupDeck| DeckRow {
            id: deck.stored.id,
            side,
            name: deck.view.name.clone(),
            color: ui.palette.classes.of(deck.view.class),
            tags: deck
                .stored
                .tags
                .iter()
                .map(|tag| format!("#{tag}"))
                .collect::<Vec<_>>()
                .join(" "),
            used: deck
                .used
                .map_or_else(String::new, |used| ui.labels.deck_used(used.used)),
            selected: setup.new_game.decks[side] == Some(deck.stored.id),
            unusable: deck.folded(),
            press: input.pick_deck.clone(),
        };
        let found = setup
            .decks
            .iter()
            .filter(|deck| matches(deck, ui.labels, &query));
        let (unusable, listed): (Vec<_>, Vec<_>) = found.partition(|deck| deck.folded());
        // 使用不可のデッキしかないときは、一覧が空に見えないように畳まずに表示する。
        let unusable_open = setup.unusable_open || listed.is_empty();
        Self {
            listed: listed.into_iter().map(row).collect(),
            unusable: unusable.into_iter().map(row).collect(),
            unusable_open,
        }
    }
}

/// デッキの一覧の1行。
struct DeckRow {
    id: DeckId,
    side: usize,
    name: String,
    color: gpui_kit::Rgba,
    tags: String,
    used: String,
    selected: bool,
    /// 使用不可の行は薄く出す。選ぶことはできる。
    unusable: bool,
    press: Handler<(usize, DeckId)>,
}

impl DeckRow {
    fn element(&self, palette: &'static Palette) -> AnyElement {
        let press = self.press.clone();
        let (side, id) = (self.side, self.id);
        let label = [&self.name, &self.tags, &self.used]
            .into_iter()
            .filter(|text| !text.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let cell = |text: &str| {
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(text.to_string())
        };
        labelled(ids::play_deck(id), Role::ListItem, label)
            .aria_selected(self.selected)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(30.))
            .px(px(12.))
            .border_b_1()
            .border_color(palette.border)
            .when(self.unusable, |row| row.text_color(palette.spent))
            .when(self.selected, |row| {
                row.bg(palette.selected).child(mark(palette))
            })
            .when(!self.selected, |row| {
                row.hover(|style| style.bg(palette.hover))
            })
            .on_click(move |_, window, cx| press(&(side, id), window, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(7.))
                    .child(div().flex_none().size(px(9.)).rounded_full().bg(self.color))
                    .child(cell(&self.name).min_w_0()),
            )
            .child(
                cell(&self.tags)
                    .flex_none()
                    .w(px(60.))
                    .text_color(palette.muted),
            )
            .child(
                cell(&self.used)
                    .flex_none()
                    .w(px(76.))
                    .flex()
                    .justify_end()
                    .text_color(palette.muted),
            )
            .test_support()
            .into_any_element()
    }
}

/// 選んでいる行の左端の印。
fn mark(palette: &'static Palette) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .w(px(3.))
        .h_full()
        .bg(palette.accent)
}

/// 枠 `side` のCPUの名前。押すとCPUの一覧が開く。
pub(super) fn cpu_name(ui: Ui, setup: &Setup, side: usize, input: &SetupInput) -> AnyElement {
    let picker = Picker::Agent(side);
    let open = setup.open == Some(picker);
    let labels = ui.labels;
    let palette = ui.palette;
    let name = labels.driver_cpu(setup.new_game.agent);
    let body = trigger(ui, ids::play_cpu(side), name, open, None)
        .font_weight(FontWeight::BOLD)
        .test_support()
        .into_any_element();
    let on_change = input.open.clone();
    let press = input.pick_agent.clone();
    let chosen = setup.new_game.agent;
    Popover::new(ids::id(format!("play-cpu-popover-{side}")))
        .appearance(false)
        .open(open)
        .on_open_change(move |open, window, cx| on_change(&(picker, *open), window, cx))
        .trigger(Trigger {
            body,
            selected: false,
        })
        .content(move |_, _, _| {
            let rows = AgentKind::ALL.into_iter().map(|kind| {
                let press = press.clone();
                let title = labels.agent_kind_name(kind.name()).to_string();
                let note = labels.agent_kind_note(kind);
                labelled(
                    ids::play_agent(kind.name()),
                    Role::ListItem,
                    format!("{title} {note}"),
                )
                .aria_selected(kind == chosen)
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(3.))
                .h(px(CPU_ROW_H))
                .px(px(12.))
                .border_b_1()
                .border_color(palette.border)
                .when(kind == chosen, |row| {
                    row.bg(palette.selected).child(mark(palette))
                })
                .when(kind != chosen, |row| {
                    row.hover(|style| style.bg(palette.hover))
                })
                .on_click(move |_, window, cx| press(&kind, window, cx))
                .child(div().font_weight(FontWeight::BOLD).child(title))
                .child(div().text_color(palette.muted).child(note))
                .test_support()
            });
            surface(palette, ids::PLAY_CPU_PICKER, CPU_W)
                .children(rows)
                .test_support()
        })
        .into_any_element()
}
