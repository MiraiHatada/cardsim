//! 外枠：メニューバー・ツールバー・ステータスバーと再生の操作。入力は [`ChromeInput`] で呼び側へ返す。

use cardsim_app::{Button as GameButton, TimelineView};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Entity, HighlightStyle, IntoElement, MouseButton, ParentElement, Role,
    StyledText, TestSupportExt as _, UnderlineStyle, Window, anchored, deferred, div, px,
};

use crate::ids;
use crate::palette::Palette;
use crate::widgets::{Handler, TOOL_H, Ui, labelled, separator, tool_button, with_tooltip};

use super::screen::PlayScreen;
use super::view::Nav;

const MENU_BAR_H: f32 = 26.;

/// 並べ方の大きさ。画面の見本の値に揃える。
pub(super) const TOOLBAR_H: f32 = 44.;

pub(super) const STATUS_BAR_H: f32 = 24.;

/// 外枠の部品が呼び側へ返す入力。`PlayView::chrome_input` が作る。
#[derive(Clone)]
pub(super) struct ChromeInput {
    /// メニューの見出し `usize` 番をクリックした。開いていれば閉じる。
    pub toggle: Handler<usize>,
    /// 開いたメニューの上で、別の見出し `usize` 番にマウスを置いた。
    pub hover_open: Handler<usize>,
    /// 再生の操作をクリックした。
    pub navigate: Handler<Nav>,
    /// 新しい対局のボタンをクリックした。
    pub new_game: Handler<()>,
    /// 記録を保存するボタンをクリックした。
    pub save: Handler<()>,
    /// ターン終了のボタンをクリックした。
    pub end_turn: Handler<()>,
    /// 非公開情報の切り替えをクリックした。
    pub toggle_hidden: Handler<()>,
}

/// 「ファイル(F) 対局(G) 表示(V) ヘルプ(H)」のメニューバー。
/// アクセスキーの文字に下線を引く。
/// 開いたメニューの上で別の見出しにマウスを置くと、そちらを開き直す。
/// `open` は開いているメニューの番号、`popup` はその中身。
pub(super) fn menu_bar(
    ui: Ui,
    open: Option<usize>,
    popup: Option<&Entity<PopupMenu>>,
    input: &ChromeInput,
) -> AnyElement {
    let palette = ui.palette;
    let mut bar = h_flex()
        .id(ids::PLAY_MENU_BAR)
        .w_full()
        .h(px(MENU_BAR_H))
        .flex_none()
        .px(px(4.))
        .bg(palette.menu_bar)
        .border_b_1()
        .border_color(palette.border)
        .text_size(px(13.));
    for (index, (name, key)) in ui.labels.menus().iter().enumerate() {
        let open = open == Some(index);
        let title = ui.labels.menu_title(name, *key);
        // 括弧の中の1文字に下線。`key` はASCIIなので1バイト。
        let key_at = name.len() + 1;
        let underline = HighlightStyle {
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        };
        let heading = div()
            .h(px(MENU_BAR_H))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(3.))
            .when(open, |heading| heading.bg(palette.menu_open))
            .hover(|style| style.bg(palette.hover))
            .child(
                StyledText::new(title.clone()).with_highlights([(key_at..key_at + 1, underline)]),
            );
        let popup = open.then(|| popup.cloned()).flatten();
        let (toggle, hover_open) = (input.toggle.clone(), input.hover_open.clone());
        bar = bar.child(
            div()
                .id(ids::menu(index))
                .relative()
                .role(Role::Button)
                .aria_label(title)
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    toggle(&index, window, cx);
                })
                .on_hover(move |hovered: &bool, window, cx| {
                    if *hovered {
                        hover_open(&index, window, cx);
                    }
                })
                .child(heading)
                .when_some(popup, |item, popup| {
                    item.child(deferred(
                        anchored()
                            .anchor(Anchor::TopLeft)
                            .snap_to_window_with_margin(px(8.))
                            .child(div().occlude().mt(px(2.)).child(popup)),
                    ))
                })
                .test_support(),
        );
    }
    bar.into_any_element()
}

/// ツールバー：再生の操作と手の位置、新しい対局、記録を保存、ターン終了、非公開情報。
pub(super) fn toolbar(ui: Ui, screen: &PlayScreen, input: &ChromeInput) -> AnyElement {
    let palette = ui.palette;
    let end_turn = screen
        .buttons
        .iter()
        .any(|(button, action)| *button == GameButton::EndTurn && action.is_some());
    let (new_game, save, end_turn_input, toggle_hidden) = (
        input.new_game.clone(),
        input.save.clone(),
        input.end_turn.clone(),
        input.toggle_hidden.clone(),
    );
    h_flex()
        .h(px(TOOLBAR_H))
        .flex_none()
        .w_full()
        .px(px(8.))
        .gap(px(4.))
        .items_center()
        .border_b_1()
        .border_color(palette.border)
        .bg(palette.toolbar)
        .children(transport(
            ui,
            &screen.timeline,
            [
                ids::PLAY_FIRST,
                ids::PLAY_PREVIOUS,
                ids::PLAY_NEXT,
                ids::PLAY_LAST,
            ],
            TOOL_H,
            &input.navigate,
        ))
        .child(
            labelled(ids::PLAY_POSITION, Role::Label, screen.position())
                .child(position(ui, &screen.timeline))
                .test_support(),
        )
        .child(separator(palette))
        .child(tool_button(
            palette,
            ids::PLAY_NEW,
            "＋",
            Some(ui.labels.new_game()),
            true,
            false,
            move |_, window, cx| new_game(&(), window, cx),
        ))
        .child(tool_button(
            palette,
            ids::PLAY_SAVE,
            "⇩",
            Some(ui.labels.save_record()),
            !screen.read_only,
            false,
            move |_, window, cx| save(&(), window, cx),
        ))
        .child(separator(palette))
        .child(tool_button(
            palette,
            ids::PLAY_TOOL_END_TURN,
            "⏎",
            Some(ui.labels.end_turn()),
            end_turn,
            false,
            move |_, window, cx| end_turn_input(&(), window, cx),
        ))
        .child(separator(palette))
        .child(tool_button(
            palette,
            ids::PLAY_TOGGLE_HIDDEN,
            "◐",
            Some(if screen.show_hidden {
                ui.labels.hide_hidden()
            } else {
                ui.labels.show_hidden()
            }),
            true,
            screen.show_hidden,
            move |_, window, cx| toggle_hidden(&(), window, cx),
        ))
        .into_any_element()
}

/// ステータスバー：手番か結果、状況、通知、相手・seed・手数・非公開情報。
/// 読むだけのとき、相手のCPUの設定は記録の相手でないので、記録の両方のプレイヤーを出す。
/// 記録のずれは別の行に出す。
/// `opponent` は相手のCPUの名前。
pub(super) fn status_bar(ui: Ui, screen: &PlayScreen, opponent: &str) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    h_flex()
        .h(px(STATUS_BAR_H))
        .flex_none()
        .w_full()
        .px(px(10.))
        .gap(px(16.))
        .items_center()
        .border_t_1()
        .border_color(palette.border)
        .bg(palette.status_bar)
        .text_size(px(12.))
        .text_color(palette.muted)
        .child(
            labelled(ids::PLAY_PHASE, Role::Label, screen.phase())
                .text_color(palette.accent)
                .child(screen.phase())
                .test_support(),
        )
        .child(
            labelled(ids::PLAY_STATUS, Role::Status, screen.status())
                .when(screen.thinking, |status| status.text_color(palette.notice))
                .child(screen.status())
                .test_support(),
        )
        .when_some(
            screen
                .notice
                .as_ref()
                .filter(|_| screen.record_problem().is_none()),
            |bar, notice| {
                let text = labels.notice(notice);
                bar.child(
                    labelled(ids::PLAY_NOTICE, Role::Status, text.clone())
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(palette.notice)
                        .child(text)
                        .test_support(),
                )
            },
        )
        .child(div().flex_1())
        .child(if screen.read_only {
            labels.record_players(&screen.players)
        } else {
            labels.opponent_agent(opponent)
        })
        .when_some(screen.seed, |bar, seed| {
            let text = labels.seed_value(seed);
            bar.child(
                labelled(ids::PLAY_SEED_VALUE, Role::Status, text.clone())
                    .child(text)
                    .test_support(),
            )
        })
        .child(labels.step_number(screen.timeline.total.saturating_sub(1)))
        .child(labels.hidden_state(screen.show_hidden))
        .into_any_element()
}
/// 手の位置（表示中の手 / 手数）。
pub(super) fn position(ui: Ui, timeline: &TimelineView) -> impl IntoElement {
    div()
        .px(px(6.))
        .text_size(px(12.))
        .text_color(ui.palette.muted)
        .child(ui.labels.position(timeline.current, last_step(timeline)))
}

/// 最後の手（0は開始時の盤面）。
fn last_step(timeline: &TimelineView) -> usize {
    timeline.total.saturating_sub(1)
}

/// `|◀ ◀ ▶ ▶|` の4つ。ツールバーとログの欄の下で同じ働きをする。端の手では動けない向きをクリックできない。
pub(super) fn transport(
    ui: Ui,
    timeline: &TimelineView,
    ids: [&'static str; 4],
    height: f32,
    navigate: &Handler<Nav>,
) -> Vec<AnyElement> {
    let navs = [Nav::First, Nav::Previous, Nav::Next, Nav::Last];
    let icons = ["|◀", "◀", "▶", "▶|"];
    let labels = ui.labels;
    let tooltips = [
        labels.replay_first(),
        labels.replay_previous(),
        labels.replay_next(),
        labels.replay_last(),
    ];
    let current = timeline.current;
    let enabled = [
        current > 0,
        current > 0,
        timeline.can_go_forward(),
        timeline.can_go_last(),
    ];
    ids.into_iter()
        .zip(navs)
        .zip(icons)
        .zip(tooltips)
        .zip(enabled)
        .map(|((((id, nav), icon), tooltip), enabled)| {
            let navigate = navigate.clone();
            transport_button(
                ui.palette,
                id,
                icon,
                tooltip,
                enabled,
                height,
                move |_, window, cx| navigate(&nav, window, cx),
            )
            .into_any_element()
        })
        .collect()
}
/// 再生の操作のボタン（記号だけ）。クリックできないときは薄く描く。
fn transport_button(
    palette: &'static Palette,
    id: &'static str,
    icon: &'static str,
    tooltip: &'static str,
    enabled: bool,
    size: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let button = labelled(id, Role::Button, icon)
        .w(px(size.max(30.)))
        .h(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .text_size(px(13.))
        .text_color(palette.tool_icon)
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .on_click(on_click)
        })
        .when(!enabled, |button| button.opacity(0.4))
        .child(icon);
    with_tooltip(button, Some(tooltip.to_string())).test_support()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use cardsim_app::Labels;
    use gpui_kit::base::Root;
    use gpui_kit::test::{TestEventExt as _, TestWindowExt as _};
    use gpui_kit::{
        AnyWindowHandle, Bounds, Context, Render, TestAppContext, WindowBounds, WindowOptions,
        point,
    };

    use crate::art::ArtStore;

    use super::*;

    /// 部品の入力を文字の並びに書き留める。
    fn recording(log: &Rc<RefCell<Vec<String>>>) -> ChromeInput {
        let (a, b) = (log.clone(), log.clone());
        ChromeInput {
            toggle: Rc::new(move |index: &usize, _, _| {
                a.borrow_mut().push(format!("toggle {index}"));
            }),
            hover_open: Rc::new(move |index: &usize, _, _| {
                b.borrow_mut().push(format!("hover_open {index}"));
            }),
            navigate: Rc::new(|_, _, _| {}),
            new_game: Rc::new(|(), _, _| {}),
            save: Rc::new(|(), _, _| {}),
            end_turn: Rc::new(|(), _, _| {}),
            toggle_hidden: Rc::new(|(), _, _| {}),
        }
    }

    struct Host {
        art: ArtStore,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ui = Ui {
                palette: crate::palette::current(cx),
                labels: Labels::JA,
                art: &self.art,
            };
            let input = recording(&self.log);
            div().size_full().child(menu_bar(ui, None, None, &input))
        }
    }

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Rc<RefCell<Vec<String>>>) {
        cx.update(crate::init);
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

    /// 見出しにマウスを置くと開き直しを、押すと開閉を、見出しの番号つきで返す。
    #[gpui_kit::test]
    fn the_menu_headings_report_hover_and_press_with_their_index(cx: &mut TestAppContext) {
        let (handle, log) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let file = point(px(36.), px(13.));
            window.pointer_move(file, None, cx);
            window.pointer_down(file, MouseButton::Left, cx);
        })
        .expect("the window is open");
        assert_eq!(*log.borrow(), ["hover_open 0", "toggle 0"]);
    }
}
