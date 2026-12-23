//! メニューを兼ねるタイトルバー、左の一覧、ステータスバー。入力は [`Handler`] で呼び出し側へ返す。

use cardsim_app::{Labels, MenuName, ScreenName};
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Handler, labelled};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, Entity, HighlightStyle, IntoElement, MouseButton, ParentElement, Role,
    StyledText, TestSupportExt as _, UnderlineStyle, WindowControlArea, anchored, deferred, div,
    px, relative, svg,
};

use crate::{MENU_KEY_CONTEXT, ids};

/// タイトルバーの高さ。画面の見本に揃える。
const TITLE_BAR_H: f32 = 32.;
/// メニューの見出しでクリックを受ける範囲の高さ。
const HEADING_H: f32 = 26.;
/// メニューの見出しと項目ラベルの文字サイズ。
pub(crate) const MENU_TEXT: f32 = 12.;
/// ウィンドウ操作ボタンの幅。Windowsの標準に揃える。
const WINDOW_BUTTON_W: f32 = 46.;
/// ウィンドウが非アクティブなときのアイコンとメニュー見出しの不透明度。
const INACTIVE_OPACITY: f32 = 0.5;
/// 左の一覧の幅。画面は、自分の幅をウィンドウの幅からこれを引いて出す。
pub const NAV_W: f32 = 84.;
const STATUS_BAR_H: f32 = 24.;

/// まだ作っていない画面の、左の一覧での薄さ。
const UNAVAILABLE_OPACITY: f32 = 0.35;

/// 左の一覧の記号のフォント。任せると、絵文字のある記号だけが色付きの絵になる。
const ICON_FONT: &str = "Segoe UI Symbol";

/// ウィンドウ操作のアイコン。10×10の領域に1pxの線で描く。
const MINIMIZE_SVG: &str =
    r#"<svg viewBox="0 0 10 10"><path d="M0 5.5H10" fill="none" stroke="currentColor"/></svg>"#;
const MAXIMIZE_SVG: &str = r#"<svg viewBox="0 0 10 10"><path d="M.5 .5H9.5V9.5H.5z" fill="none" stroke="currentColor"/></svg>"#;
const RESTORE_SVG: &str = r#"<svg viewBox="0 0 10 10"><path d="M.5 2.5H7.5V9.5H.5zM2.5 2.5V.5H9.5V7.5H7.5" fill="none" stroke="currentColor"/></svg>"#;
const CLOSE_SVG: &str = r#"<svg viewBox="0 0 10 10"><path d="M0 0 10 10M10 0 0 10" fill="none" stroke="currentColor"/></svg>"#;

/// アイコン、メニューの見出し、ドラッグ領域、ウィンドウ操作ボタンを1段に並べる。
///
/// OSは `window_control_area` の当たり判定に従ってドラッグ、ダブルクリック、ボタンの押下を処理する。
/// 閉じるボタンも `on_window_should_close` を通る。
pub(crate) fn title_bar(
    palette: &'static Palette,
    labels: Labels,
    menus: AnyElement,
    active: bool,
    maximized: bool,
) -> AnyElement {
    let (size_label, size_icon) = if maximized {
        (labels.window_restore(), RESTORE_SVG)
    } else {
        (labels.window_maximize(), MAXIMIZE_SVG)
    };
    h_flex()
        .id(ids::SHELL_TITLE_BAR)
        .w_full()
        .h(px(TITLE_BAR_H))
        .flex_none()
        .items_center()
        .bg(palette.menu_bar)
        .border_b_1()
        .border_color(palette.border)
        .child(
            // ドラッグ領域がボタンに重なると、先に描いたドラッグ領域が当たり判定を取る。
            h_flex()
                .id(ids::SHELL_TITLE_GRIP)
                .window_control_area(WindowControlArea::Drag)
                // 右ボタンを押した通知もOSに渡さない。渡すとOSが後続の入力を処理し、ボタンを離した通知が届かない。
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Right, |_, window, cx| {
                    cx.stop_propagation();
                    #[cfg(windows)]
                    crate::system_menu::open(window);
                    #[cfg(not(windows))]
                    let _ = window;
                })
                .flex_1()
                .min_w_0()
                .h_full()
                .items_center()
                .when(!active, |bar| bar.opacity(INACTIVE_OPACITY))
                .child(app_icon(palette))
                .child(menus)
                .test_support(),
        )
        .child(window_button(
            palette,
            ids::SHELL_MINIMIZE,
            labels.window_minimize(),
            MINIMIZE_SVG,
            WindowControlArea::Min,
            active,
        ))
        .child(window_button(
            palette,
            ids::SHELL_MAXIMIZE,
            size_label,
            size_icon,
            WindowControlArea::Max,
            active,
        ))
        .child(window_button(
            palette,
            ids::SHELL_CLOSE,
            labels.window_close(),
            CLOSE_SVG,
            WindowControlArea::Close,
            active,
        ))
        .test_support()
        .into_any_element()
}

/// アプリのアイコン。重なった2枚のカード。
fn app_icon(palette: &'static Palette) -> impl IntoElement {
    let card = || {
        div()
            .absolute()
            .w(px(8.))
            .h(px(11.))
            .rounded(px(1.5))
            .border_1()
    };
    div()
        .relative()
        .flex_none()
        .ml(px(10.))
        .mr(px(4.))
        .size(px(16.))
        .child(
            card()
                .left(px(1.))
                .top(px(3.))
                .border_color(palette.muted)
                .bg(palette.panel2),
        )
        .child(
            card()
                .left(px(6.))
                .top(px(1.))
                .border_color(palette.accent)
                .bg(palette.background),
        )
}

/// ウィンドウ操作ボタン。押したときの操作は `area` に従ってOSが決める。
fn window_button(
    palette: &'static Palette,
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    area: WindowControlArea,
    active: bool,
) -> impl IntoElement {
    let (hover, pressed, icon_hover) = if area == WindowControlArea::Close {
        (
            palette.danger_hover,
            palette.danger_pressed,
            palette.on_fill,
        )
    } else {
        (palette.hover, palette.tool_pressed, palette.text)
    };
    labelled(id, Role::Button, label)
        .group(id)
        .window_control_area(area)
        .flex_none()
        .w(px(WINDOW_BUTTON_W))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(pressed))
        .child(
            svg()
                .data(icon.as_bytes())
                .size(px(10.))
                .text_color(if active { palette.text } else { palette.muted })
                .group_hover(id, move |style| style.text_color(icon_hover)),
        )
        .test_support()
}

/// メニューの見出しの入力。
pub(crate) struct MenuInput {
    /// 見出しをクリックした。開いていれば閉じる。
    pub(crate) toggle: Handler<MenuName>,
    /// 見出しにマウスを置いた。
    pub(crate) hover_open: Handler<MenuName>,
}

/// メニューの見出しの並び。アクセスキーの文字に下線を引く。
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
        .flex_none()
        .text_size(px(MENU_TEXT));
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
            .h(px(HEADING_H))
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
            // 見出しをドラッグ領域から除き、クリックできるようにする。
            .occlude()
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
                        .child(
                            div()
                                .key_context(MENU_KEY_CONTEXT)
                                .occlude()
                                .mt(px(2.))
                                .child(popup),
                        ),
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
