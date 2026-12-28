//! 下の右の欄：対戦ログと再生の操作。入力は [`DockInput`] で呼び側へ返す。

use cardsim_app::{DeckRow, TimelineEntry, TimelineView};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FontWeight, IntoElement, ParentElement, Role, ScrollHandle, TestSupportExt as _,
    div, px,
};

use crate::ids;
use cardsim_gui_parts::widgets::{ButtonRole, Ui, labelled, pane_heading};

use super::super::toolbar::{position, transport};
use super::DockInput;

const LOG_W: f32 = 380.;

/// 下の右：対戦ログと、その下の再生の操作。`scroll` はログのスクロールの位置。
/// `deck` があれば、ログと再生の操作の代わりに、見出しとデッキの残りを出す。
/// `can` は、再生の操作で前へ戻れるか、次へ進めるか。
pub(crate) fn log_pane(
    ui: Ui,
    timeline: &TimelineView,
    can: [bool; 2],
    deck: Option<(&str, &[DeckRow])>,
    scroll: &ScrollHandle,
    input: &DockInput,
) -> AnyElement {
    let palette = ui.palette;
    let current = timeline.current;
    let mut log = v_flex()
        .id(ids::PLAY_LOG)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .gap(px(1.));
    for entry in &timeline.entries {
        let line = ui.labels.log_row(entry);
        log = log.child(match entry {
            TimelineEntry::Step { index, number, .. } => {
                let index = *index;
                let step = timeline.session_step(index).unwrap_or(index);
                let selected = index == current;
                let go_to = input.go_to.clone();
                let row = labelled(ids::play_step(index), Role::ListItem, line.clone())
                    .aria_selected(selected)
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .text_size(px(13.));
                // 手ではない行（エクストラPPの有効化・解除）は、消費が確定した有効化と同じ色で出す。
                let row = if number.is_some() {
                    row
                } else {
                    row.text_color(palette.accent)
                };
                row.when(selected, |row| {
                    row.bg(palette.selected).text_color(palette.accent)
                })
                .hover(|row| row.bg(palette.hover))
                .on_click(move |_, window, cx| go_to(&step, window, cx))
                .child(line)
                .test_support()
                .into_any_element()
            }
            // 消費が確定したエクストラPPの有効化。手ではないので行を押しても動かさない。
            TimelineEntry::ExtraPpArmed { .. } => div()
                .px(px(6.))
                .py(px(2.))
                .text_size(px(13.))
                .text_color(palette.accent)
                .child(line)
                .into_any_element(),
            TimelineEntry::Mulligan | TimelineEntry::Turn { .. } => div()
                .pt(px(6.))
                .text_size(px(12.))
                .text_color(palette.header)
                .child(line)
                .into_any_element(),
            // 手の中の経過と効果の段の頭。行動の行より控えめに、字を小さくして字下げする。
            TimelineEntry::Effect { .. } | TimelineEntry::Moment { .. } => div()
                .pl(px(16.))
                .text_size(px(11.))
                .text_color(palette.muted)
                .child(line)
                .into_any_element(),
        });
    }

    let pane = v_flex()
        .w(px(LOG_W))
        .flex_none()
        .h_full()
        .p(px(8.))
        .gap(px(6.));
    if let Some((title, rows)) = deck {
        let count = rows.iter().map(|row| row.remaining).sum();
        return pane
            .child(
                h_flex()
                    .justify_between()
                    .child(pane_heading(palette, ui.labels.mulligan_deck(title)))
                    .child(pane_heading(palette, ui.labels.mulligan_deck_count(count))),
            )
            .child(deck_rows(ui, rows))
            .into_any_element();
    }
    pane.child(pane_heading(palette, ui.labels.battle_log()))
        .child(log.role(Role::List).test_support())
        .child(
            h_flex()
                .gap(px(4.))
                .pt(px(6.))
                .items_center()
                .border_t_1()
                .border_color(palette.border)
                .children(transport(
                    ui,
                    can,
                    [
                        ids::PLAY_LOG_FIRST,
                        ids::PLAY_LOG_PREVIOUS,
                        ids::PLAY_LOG_NEXT,
                        ids::PLAY_LOG_LAST,
                    ],
                    ButtonRole::Normal,
                    &input.navigate,
                ))
                .child(position(ui, timeline)),
        )
        .into_any_element()
}

/// デッキの残りを2列に並べる。左の列を上から下まで埋めてから右の列に移る。
/// 欄が狭いので、3列にすると名前が読めない。
fn deck_rows(ui: Ui, rows: &[DeckRow]) -> AnyElement {
    let palette = ui.palette;
    let per_column = rows.len().div_ceil(2).max(1);
    let line = |index: usize, row: &DeckRow| {
        labelled(
            ids::deck_left(index),
            Role::ListItem,
            format!("{} {} {}", row.cost, row.name, row.remaining),
        )
        .h(px(25.))
        .flex_none()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(palette.border)
        .text_size(px(12.))
        .child(
            div()
                .flex_none()
                .size(px(20.))
                .rounded_full()
                .bg(palette.cost)
                .text_color(palette.cost_text)
                .flex()
                .items_center()
                .justify_center()
                .font_weight(FontWeight::BOLD)
                .child(row.cost.to_string()),
        )
        .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
        .child(row.remaining.to_string())
        .test_support()
    };
    let lines: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| line(index, row))
        .collect();
    let mut lines = lines.into_iter().peekable();
    let mut grid = h_flex().items_start().gap(px(12.));
    while lines.peek().is_some() {
        grid = grid.child(
            v_flex()
                .flex_1()
                .min_w_0()
                .children(lines.by_ref().take(per_column)),
        );
    }
    v_flex()
        .id(ids::PLAY_DECK_LEFT)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(grid)
        .role(Role::List)
        .test_support()
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use cardsim_app::{Labels, Seat};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Bounds, Context, Render, TestAppContext, Window, WindowBounds,
        WindowOptions,
    };

    use cardsim_gui_parts::art::ArtStore;

    use super::*;

    /// 部品の入力を文字の並びに書き留める。
    fn recording(log: &Rc<RefCell<Vec<String>>>) -> DockInput {
        let (a, b) = (log.clone(), log.clone());
        DockInput {
            hover: Rc::new(|_, _, _| {}),
            press: Rc::new(|_, _, _| {}),
            button: Rc::new(|_, _, _| {}),
            go_to: Rc::new(move |index: &usize, _, _| {
                a.borrow_mut().push(format!("go_to {index}"));
            }),
            navigate: Rc::new(move |nav, _, _| {
                b.borrow_mut().push(format!("navigate {nav:?}"));
            }),
        }
    }

    /// 開始時の盤面と2手を並べ、1手目を表示中にする。
    fn timeline() -> TimelineView {
        TimelineView::from_entries(
            vec![
                TimelineEntry::Mulligan,
                TimelineEntry::Step {
                    index: 0,
                    number: Some(0),
                    description: "start".to_string(),
                },
                TimelineEntry::Turn {
                    turn: 1,
                    seat: Seat::First,
                    at: None,
                },
                TimelineEntry::Step {
                    index: 1,
                    number: Some(1),
                    description: "one".to_string(),
                },
                TimelineEntry::Step {
                    index: 2,
                    number: Some(2),
                    description: "two".to_string(),
                },
            ],
            1,
            3,
            2,
            1,
            None,
        )
    }

    struct Host {
        timeline: TimelineView,
        scroll: ScrollHandle,
        art: ArtStore,
        log: Rc<RefCell<Vec<String>>>,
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
            div().size_full().child(log_pane(
                ui,
                &self.timeline,
                [true, true],
                None,
                &self.scroll,
                &input,
            ))
        }
    }

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Rc<RefCell<Vec<String>>>) {
        cx.update(cardsim_gui_frame::init);
        let log = Rc::new(RefCell::new(Vec::new()));
        let host_log = log.clone();
        let bounds = cx.update(|cx| Bounds::maximized(None, cx));
        let (handle, _) = crate::test_window::open(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|_| Host {
                    timeline: timeline(),
                    scroll: ScrollHandle::new(),
                    art: ArtStore::new(None),
                    log: host_log,
                })
            },
        );
        (handle, log)
    }

    /// ログの行のクリックは、その手の番号を返す。
    #[gpui_kit::test]
    fn a_click_on_a_log_step_reports_its_index(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::play_step(2), cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), ["go_to 2"]);
    }

    /// 再生の操作は動ける向きだけ働く。1手目の表示では前も次もクリックできる。
    #[gpui_kit::test]
    fn the_transport_buttons_report_their_direction(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(ids::PLAY_LOG_FIRST, cx);
            window.click(ids::PLAY_LOG_PREVIOUS, cx);
            window.click(ids::PLAY_LOG_NEXT, cx);
            window.click(ids::PLAY_LOG_LAST, cx);
        })
        .expect("the window is open");
        assert_eq!(
            *log.borrow(),
            [
                "navigate First",
                "navigate Previous",
                "navigate Next",
                "navigate Last"
            ]
        );
    }
}
