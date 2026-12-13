//! 枠の要素：メニューバー、左の一覧、ステータスバー。入力は [`Handler`] で呼び側へ返す。

use cardsim_app::{Labels, MenuName, ScreenName};
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Handler, labelled};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Entity, HighlightStyle, IntoElement, MouseButton, ParentElement, Role,
    StyledText, TestSupportExt as _, UnderlineStyle, anchored, deferred, div, px, relative,
};

use crate::ids;

/// 並べ方の大きさ。画面の見本の値に揃える。
const MENU_BAR_H: f32 = 26.;
/// 左の一覧の幅。画面は、自分の幅をウィンドウの幅からこれを引いて出す。
pub const NAV_W: f32 = 84.;
const STATUS_BAR_H: f32 = 24.;

/// まだ作っていない画面の、左の一覧での薄さ。
const UNAVAILABLE_OPACITY: f32 = 0.35;

/// 左の一覧の記号のフォント。任せると、絵文字のある記号だけが色付きの絵になる。
const ICON_FONT: &str = "Segoe UI Symbol";

/// メニューバーの入力。
pub(crate) struct MenuInput {
    /// 見出しをクリックした。開いていれば閉じる。
    pub(crate) toggle: Handler<MenuName>,
    /// 見出しにマウスを置いた。
    pub(crate) hover_open: Handler<MenuName>,
}

/// メニューバー。アクセスキーの文字に下線を引く。
/// `open` は開いているメニューとその中身。`menus` の真偽は、そのメニューに項目があるか（無ければ薄くする）。
pub(crate) fn menu_bar(
    palette: &'static Palette,
    labels: Labels,
    menus: &[(MenuName, bool)],
    open: Option<(MenuName, &Entity<PopupMenu>)>,
    input: &MenuInput,
) -> AnyElement {
    let mut bar = h_flex()
        .id(ids::SHELL_MENU_BAR)
        .w_full()
        .h(px(MENU_BAR_H))
        .flex_none()
        .px(px(4.))
        .bg(palette.menu_bar)
        .border_b_1()
        .border_color(palette.border)
        .text_size(px(13.));
    for &(menu, enabled) in menus {
        let popup = open
            .filter(|(opened, _)| *opened == menu)
            .map(|(_, popup)| popup.clone());
        let (name, key) = labels.menu(menu);
        let title = labels.menu_title(name, key);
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
            .when(!enabled, |heading| heading.opacity(0.4))
            .when(popup.is_some(), |heading| heading.bg(palette.menu_open))
            .when(enabled, |heading| {
                heading.hover(|style| style.bg(palette.hover))
            })
            .child(
                StyledText::new(title.clone()).with_highlights([(key_at..key_at + 1, underline)]),
            );
        let (toggle, hover_open) = (input.toggle.clone(), input.hover_open.clone());
        let item = div()
            .id(ids::menu(menu))
            .relative()
            .role(Role::Button)
            .aria_label(title)
            .when(enabled, |item| {
                item.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    toggle(&menu, window, cx);
                })
                .on_hover(move |hovered: &bool, window, cx| {
                    if *hovered {
                        hover_open(&menu, window, cx);
                    }
                })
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
            .test_support();
        bar = bar.child(item);
    }
    bar.into_any_element()
}

/// 左の一覧。「設定」だけを一番下に分けて置く。
///
/// まだ作っていない画面（`available` が偽）は薄く出すが、押せる。押せなくすると、使えない理由を見せる所が無い。
pub(crate) fn nav(
    palette: &'static Palette,
    labels: Labels,
    front: ScreenName,
    available: impl Fn(ScreenName) -> bool,
    show: &Handler<ScreenName>,
) -> AnyElement {
    let item = |screen: ScreenName| {
        nav_item(
            palette,
            labels,
            screen,
            screen == front,
            available(screen),
            show,
        )
    };
    let (bottom, top): (Vec<_>, Vec<_>) = ScreenName::ALL
        .into_iter()
        .partition(|screen| *screen == ScreenName::Settings);
    v_flex()
        .id(ids::SHELL_NAV)
        .w(px(NAV_W))
        .h_full()
        .flex_none()
        .px(px(5.))
        .py(px(6.))
        .gap(px(1.))
        .bg(palette.menu_bar)
        .border_r_1()
        .border_color(palette.border)
        .children(top.into_iter().map(item))
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .h(px(1.))
                .mx(px(6.))
                .my(px(4.))
                .bg(palette.border),
        )
        .children(bottom.into_iter().map(item))
        .into_any_element()
}

/// 左の一覧の行。記号の下に名前を置き、前にある画面は地の色と左の棒で示す。
fn nav_item(
    palette: &'static Palette,
    labels: Labels,
    screen: ScreenName,
    front: bool,
    available: bool,
    show: &Handler<ScreenName>,
) -> impl IntoElement {
    let name = labels.screen_name(screen);
    let show = show.clone();
    let dimmed =
        |part: gpui_kit::Div| part.when(!available, |part| part.opacity(UNAVAILABLE_OPACITY));
    labelled(ids::nav(screen), Role::Button, name)
        .aria_selected(front)
        .w_full()
        .flex_none()
        .pt(px(7.))
        .pb(px(6.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .when(front, |item| {
            item.bg(palette.panel_active).child(
                div()
                    .absolute()
                    .left(px(-5.))
                    .top(relative(0.3))
                    .bottom(relative(0.3))
                    .w(px(3.))
                    .rounded(px(2.))
                    .bg(palette.accent),
            )
        })
        .on_click(move |_, window, cx| show(&screen, window, cx))
        .child(
            dimmed(div())
                .font_family(ICON_FONT)
                .text_size(px(18.))
                .text_color(palette.tool_icon)
                .child(icon(screen)),
        )
        .child(dimmed(div()).text_size(px(11.)).child(name))
        .test_support()
}

/// 左の一覧の記号。
fn icon(screen: ScreenName) -> &'static str {
    match screen {
        ScreenName::Home => "⌂",
        ScreenName::Play => "♟",
        ScreenName::Deck => "▤",
        ScreenName::Records => "☰",
        ScreenName::Stats => "▦",
        ScreenName::Import => "◉",
        ScreenName::Arena => "⇄",
        ScreenName::Data => "▣",
        ScreenName::Download => "⇩",
        ScreenName::Settings => "⚙",
    }
}

/// ステータスバーに出すもの。
pub(crate) struct StatusBar {
    /// 左：前の画面の状態。
    pub(crate) screen: Option<AnyElement>,
    /// 左の終わり：数秒で消える枠の知らせ。
    pub(crate) notice: Option<String>,
    /// 右：どの画面でも同じ、カードデータの環境。
    pub(crate) environment: String,
}

pub(crate) fn status_bar(palette: &'static Palette, status: StatusBar) -> AnyElement {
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
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .children(status.screen),
        )
        .when_some(status.notice, |bar, notice| {
            bar.child(
                labelled(ids::SHELL_NOTICE, Role::Status, notice.clone())
                    .flex_none()
                    .text_color(palette.notice)
                    .child(notice)
                    .test_support(),
            )
        })
        .child(
            labelled(
                ids::SHELL_ENVIRONMENT,
                Role::Label,
                status.environment.clone(),
            )
            .flex_none()
            .text_color(palette.text)
            .child(status.environment)
            .test_support(),
        )
        .into_any_element()
}
