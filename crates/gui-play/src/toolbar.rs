//! ツールバー、枠のステータスバーに出す状態、再生の操作。入力は [`ToolbarInput`] で呼び側へ返す。

use cardsim_app::{Button as GameButton, TimelineView};
use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement, Role, TestSupportExt as _, Window, div, px,
};

use crate::ids;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{
    Handler, TOOL_H, Ui, labelled, separator, tool_button, with_tooltip,
};

use super::screen::PlayScreen;
use super::view::Nav;

/// 並べ方の大きさ。画面の見本の値に揃える。
pub(super) const TOOLBAR_H: f32 = 44.;

/// ツールバーが呼び側へ返す入力。`PlayView::toolbar_input` が作る。
#[derive(Clone)]
pub(super) struct ToolbarInput {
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

/// ツールバー：再生の操作と手の位置、新しい対局、記録を保存、ターン終了、非公開情報。
pub(super) fn toolbar(ui: Ui, screen: &PlayScreen, input: &ToolbarInput) -> AnyElement {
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

/// ステータスバーの左に出す状態：手番か結果、状況、通知、相手・seed・手数・非公開情報。
/// 相手（CPU）の席が無ければ「相手：…」は出さない。
/// 読むだけのとき、相手のCPUの設定は記録の相手でないので、記録の両方のプレイヤーを出す。
/// 記録のずれは別の行に出す。
/// `opponent` は相手のCPUの呼び名（`Labels::agent_name`）。
pub(super) fn status(ui: Ui, screen: &PlayScreen, opponent: &str) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let opponent_line = if screen.read_only {
        Some(labels.record_players(&screen.players).into_any_element())
    } else if screen.has_opponent {
        let text = labels.opponent_agent(opponent);
        Some(
            labelled(ids::PLAY_OPPONENT, Role::Status, text.clone())
                .child(text)
                .test_support()
                .into_any_element(),
        )
    } else {
        None
    };
    h_flex()
        .size_full()
        .gap(px(16.))
        .items_center()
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
        .children(opponent_line)
        .when_some(screen.seed, |bar, seed| {
            let text = labels.seed_value(seed);
            bar.child(
                labelled(ids::PLAY_SEED_VALUE, Role::Status, text.clone())
                    .child(text)
                    .test_support(),
            )
        })
        .child(labels.step_number(screen.timeline.moves))
        .child(labels.hidden_state(screen.show_hidden))
        .into_any_element()
}
/// 手の位置（表示中の手 / 手数）。選択と、エクストラPPの有効化・解除を数えない。
pub(super) fn position(ui: Ui, timeline: &TimelineView) -> impl IntoElement {
    div()
        .px(px(6.))
        .text_size(px(12.))
        .text_color(ui.palette.muted)
        .child(ui.labels.position(timeline.current_move, timeline.moves))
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
        timeline.can_go_forward(),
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
    with_tooltip(button, Some(tooltip.to_string()))
        .test_support()
        .a11y_disabled(!enabled)
}
