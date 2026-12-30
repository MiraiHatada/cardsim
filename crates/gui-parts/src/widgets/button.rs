//! 役割で見た目が決まるボタン。
//!
//! 呼び出し側は色ではなく [`ButtonRole`] を指定する。
//! 選択やフォーカスで大きさが変わらないよう、枠と字の太さは変えず、状態の印を内側に重ねる。

use gpui_kit::base::A11yDisabledExt as _;
use gpui_kit::component::h_flex;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, IntoElement, ParentElement, RenderOnce,
    Rgba, Role, SharedString, TestSupportExt as _, Window, div, px,
};

use crate::palette::Palette;

use super::labelled;

/// ボタンの役割。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRole {
    /// 次に進む操作。1画面に1つ。
    Primary,
    /// 選択肢。`selected` は選択済みか。
    Choice { selected: bool },
    /// 通常の操作。
    Normal,
    /// 取り消せない操作。
    Danger,
    /// ツールバーの操作。`selected` は切り替えがオンか。オフかつ通常時は枠を描かない。
    Tool { selected: bool },
}

/// 角の丸み。
const RADIUS: f32 = 4.;

/// ボタンの高さと字の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    /// 帯の中。
    Band,
    Regular,
    /// 主ボタン向けの大きさ。
    Large,
    Tool,
}

impl Size {
    /// 高さ、左右の余白、字の大きさ。
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            Size::Band => (22., 9., 12.),
            Size::Regular => (26., 12., 12.),
            Size::Large => (32., 18., 13.),
            Size::Tool => (super::TOOL_H, 10., 13.),
        }
    }
}

/// ボタンを押したときに呼ぶ処理。
type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// 状態ごとの配色。
#[derive(Clone, Copy)]
struct Look {
    ground: Rgba,
    border: Rgba,
    text: Rgba,
}

/// 役割に応じた通常時、ホバー時、押下時の配色。この順に返す。
fn looks(p: &Palette, role: ButtonRole, joined: bool) -> [Look; 3] {
    let look = |ground, border, text| Look {
        ground,
        border,
        text,
    };
    let filled = |ground| look(ground, ground, p.on_fill);
    let none = p.border_none;
    match role {
        ButtonRole::Primary => [
            filled(p.primary),
            filled(p.primary_hover),
            filled(p.primary_pressed),
        ],
        ButtonRole::Choice { selected: true } => [
            // 選択済みの項目を押しても選択は変わらないので、ホバー時も押下時も色を変えない。
            look(p.choice, p.button_border, p.text),
            look(p.choice, p.button_border, p.text),
            look(p.choice, p.button_border, p.text),
        ],
        ButtonRole::Choice { selected: false } => {
            // 通常時は背景を塗らず、選択肢ではないボタンと区別する。つなげた並びでは外枠を共有する。
            let border = if joined { none } else { p.button_border };
            [
                look(none, border, p.text),
                look(p.panel2, border, p.text),
                look(p.button_hover, border, p.text),
            ]
        }
        ButtonRole::Normal => [
            look(p.panel2, p.button_border, p.text),
            look(p.button_hover, p.button_border, p.text),
            look(p.button_pressed, p.button_border, p.text),
        ],
        ButtonRole::Danger => [
            look(p.panel2, p.button_border, p.down),
            filled(p.danger_hover),
            filled(p.danger_pressed),
        ],
        ButtonRole::Tool { selected } => [
            if selected {
                look(p.panel2, p.border, p.text)
            } else {
                look(none, none, p.text)
            },
            look(p.hover, p.border, p.text),
            look(p.tool_pressed, p.border, p.text),
        ],
    }
}

/// 役割で見た目が決まるボタン。
#[derive(IntoElement)]
pub struct RoleButton {
    palette: &'static Palette,
    id: ElementId,
    role: ButtonRole,
    size: Size,
    icon: Option<&'static str>,
    label: Option<SharedString>,
    tooltip: Option<SharedString>,
    enabled: bool,
    /// 記号だけのボタン。左右の余白を取らない。
    compact: bool,
    /// 次に押すものとして目立たせるか。
    ready: bool,
    /// つなげた並びの中にあるか。
    joined: bool,
    /// 呼び出し側が指定したフォーカスハンドル。
    focus: Option<FocusHandle>,
    on_click: Option<OnClick>,
}

impl RoleButton {
    fn blank(palette: &'static Palette, id: impl Into<ElementId>, role: ButtonRole) -> Self {
        Self {
            palette,
            id: id.into(),
            role,
            size: match role {
                ButtonRole::Tool { .. } => Size::Tool,
                _ => Size::Regular,
            },
            icon: None,
            label: None,
            tooltip: None,
            enabled: true,
            compact: false,
            ready: false,
            joined: false,
            focus: None,
            on_click: None,
        }
    }

    /// 文字のボタン。
    pub fn new(
        palette: &'static Palette,
        id: impl Into<ElementId>,
        role: ButtonRole,
        label: impl Into<SharedString>,
    ) -> Self {
        Self {
            label: Some(label.into()),
            ..Self::blank(palette, id, role)
        }
    }

    /// 記号だけのボタン。
    pub fn symbol(
        palette: &'static Palette,
        id: impl Into<ElementId>,
        role: ButtonRole,
        icon: &'static str,
    ) -> Self {
        Self {
            icon: Some(icon),
            compact: true,
            ..Self::blank(palette, id, role)
        }
    }

    /// 文字の前に記号を置く。
    #[must_use]
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// 帯の中に置く小さいボタン。
    #[must_use]
    pub fn band(mut self) -> Self {
        self.size = Size::Band;
        self
    }

    /// 主ボタン向けの大きさにする。
    #[must_use]
    pub fn large(mut self) -> Self {
        self.size = Size::Large;
        self
    }

    /// 押せないときは薄くする。
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// 次に押すボタンを緑の枠で示す。
    #[must_use]
    pub fn ready(mut self, ready: bool) -> Self {
        self.ready = ready;
        self
    }

    #[must_use]
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// フォーカスハンドルを指定すると、マウス操作の後もEnterで押せるボタンを枠線で示す。
    #[must_use]
    pub fn focus(mut self, focus: Option<FocusHandle>) -> Self {
        self.focus = focus;
        self
    }

    #[must_use]
    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

/// 選択肢を共通の外枠で囲む。
pub fn joined(palette: &'static Palette, buttons: Vec<RoleButton>) -> AnyElement {
    h_flex()
        .flex_none()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(palette.button_border)
        .children(buttons.into_iter().map(|mut button| {
            button.joined = true;
            button
        }))
        .into_any_element()
}

impl RenderOnce for RoleButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let mut looks = looks(palette, self.role, self.joined);
        if self.ready {
            for look in &mut looks {
                look.border = palette.ready;
            }
        }
        let [rest, hover, pressed] = looks;
        let (height, padding, text) = self.size.metrics();
        // 並びの枠の分だけ低くし、離れたボタンと高さを揃える。
        let (height, radius) = if self.joined {
            (height - 2., RADIUS - 1.)
        } else {
            (height, RADIUS)
        };
        let name = match (self.icon, &self.label) {
            (Some(icon), Some(label)) => format!("{icon} {label}").into(),
            (Some(icon), None) => icon.into(),
            (None, label) => label.clone().unwrap_or_default(),
        };
        let own = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        // ハンドルの指定がなければ、最後の入力がキーボードのときだけフォーカスの線を描く。
        let shown = self.focus.is_some() || window.last_input_was_keyboard();
        let focus = self.focus.unwrap_or(own);
        let focus_line = self.enabled && focus.is_focused(window) && shown;
        let selected = match self.role {
            ButtonRole::Choice { selected } => Some(selected),
            _ => None,
        };
        let ready_id = format!("{}-ready", self.id);
        labelled(self.id, Role::Button, name)
            .when_some(
                selected,
                gpui_kit::StatefulInteractiveElement::aria_selected,
            )
            .flex_none()
            .h(px(height))
            .when(self.compact, |button| button.min_w(px(height.max(30.))))
            .when(!self.compact, |button| button.px(px(padding)))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .rounded(px(radius))
            .border_1()
            .border_color(rest.border)
            .bg(rest.ground)
            .text_color(rest.text)
            .text_size(px(text))
            .whitespace_nowrap()
            .when(self.enabled, |button| {
                let paint = |style: gpui_kit::StyleRefinement, look: Look| {
                    style
                        .bg(look.ground)
                        .border_color(look.border)
                        .text_color(look.text)
                };
                button
                    .hover(move |style| paint(style, hover))
                    .active(move |style| paint(style, pressed))
                    .when_some(self.on_click, |button, on_click| button.on_click(on_click))
            })
            .when(!self.enabled, |button| button.opacity(0.4))
            .when_some(self.tooltip, |button, tooltip| {
                button.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
            .children(self.icon)
            .children(self.label)
            .when(selected == Some(true), |button| {
                button.child(
                    h_flex()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .justify_center()
                        .child(
                            div()
                                .w(px(16.))
                                .h(px(3.))
                                .rounded(px(1.5))
                                .bg(palette.accent),
                        ),
                )
            })
            // 1pxの枠の内側に1pxの線を描き、寸法を変えずに2pxの枠に見せる。
            .when(self.ready, |button| {
                button.child(
                    div()
                        .id(ready_id)
                        .absolute()
                        .inset_0()
                        .rounded(px(radius - 1.))
                        .border_1()
                        .border_color(palette.ready)
                        .test_support(),
                )
            })
            .when(focus_line, |button| {
                button.child(
                    div()
                        .absolute()
                        .top(px(1.))
                        .left(px(1.))
                        .right(px(1.))
                        .bottom(px(1.))
                        .rounded(px(2.))
                        .border_1()
                        .border_color(Rgba {
                            a: 0.75,
                            ..rest.text
                        }),
                )
            })
            // マウスで押しても既存のフォーカスを奪わない。
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .test_support()
            // Tab移動の対象かどうかはフォーカスハンドルに設定する。
            .track_focus(&focus.tab_index(0).tab_stop(self.enabled))
            .a11y_disabled(!self.enabled)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use cardsim_app::Theme;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{AnyWindowHandle, Bounds, Context, Pixels, Render, TestAppContext};

    use super::*;

    /// 状態を外から変えられるボタンの並び。
    struct Host {
        selected: Rc<Cell<usize>>,
        ready: Rc<Cell<bool>>,
        pressed: Rc<Cell<usize>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let palette = Palette::of(Theme::default());
            let choices = ["first", "second", "both"]
                .into_iter()
                .enumerate()
                .map(|(index, id)| {
                    let selected = self.selected.clone();
                    let role = ButtonRole::Choice {
                        selected: self.selected.get() == index,
                    };
                    RoleButton::new(palette, id, role, id)
                        .on_click(move |_, _, _| selected.set(index))
                })
                .collect();
            let pressed = self.pressed.clone();
            div()
                .size_full()
                .child(joined(palette, choices))
                .child(
                    h_flex().child(
                        RoleButton::new(palette, "end", ButtonRole::Primary, "end")
                            .ready(self.ready.get())
                            .on_click(move |_, _, _| pressed.set(pressed.get() + 1)),
                    ),
                )
                .child(
                    h_flex().child(
                        RoleButton::new(palette, "off", ButtonRole::Danger, "off")
                            .enabled(false)
                            .on_click(|_, _, _| panic!("a disabled button was pressed")),
                    ),
                )
        }
    }

    struct Opened {
        handle: AnyWindowHandle,
        selected: Rc<Cell<usize>>,
        ready: Rc<Cell<bool>>,
        pressed: Rc<Cell<usize>>,
    }

    fn open(cx: &mut TestAppContext) -> Opened {
        cx.update(gpui_kit::init);
        let (selected, ready, pressed) = (
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(false)),
            Rc::new(Cell::new(0)),
        );
        let host = Host {
            selected: selected.clone(),
            ready: ready.clone(),
            pressed: pressed.clone(),
        };
        let handle = cx.add_window(move |_, _| host).into();
        Opened {
            handle,
            selected,
            ready,
            pressed,
        }
    }

    impl Opened {
        fn bounds(&self, cx: &mut TestAppContext) -> Vec<Bounds<Pixels>> {
            cx.update_window(self.handle, |_, window, cx| {
                window.refresh();
                window.render_frame(cx);
                ["first", "second", "both", "end", "off"]
                    .map(|id| window.find(id).bounds())
                    .to_vec()
            })
            .expect("the window is open")
        }
    }

    #[gpui_kit::test]
    fn choosing_another_button_moves_nothing(cx: &mut TestAppContext) {
        let opened = open(cx);
        let before = opened.bounds(cx);
        for index in [1, 2, 0] {
            opened.selected.set(index);
            assert_eq!(opened.bounds(cx), before, "choice {index}");
        }
    }

    #[gpui_kit::test]
    fn the_ready_frame_does_not_change_the_size(cx: &mut TestAppContext) {
        let opened = open(cx);
        let before = opened.bounds(cx);
        opened.ready.set(true);
        assert_eq!(opened.bounds(cx), before);
    }

    #[gpui_kit::test]
    fn focus_reached_by_the_keyboard_presses_with_enter_and_changes_no_size(
        cx: &mut TestAppContext,
    ) {
        let opened = open(cx);
        let before = opened.bounds(cx);
        cx.update_window(opened.handle, |_, window, cx| {
            // 選択肢を3つ通過して `end` へ移る。
            for _ in 0..4 {
                window.focus_next(cx);
            }
            window.render_frame(cx);
            window.press("enter", cx);
        })
        .expect("the window is open");
        assert_eq!(opened.pressed.get(), 1);
        assert_eq!(opened.bounds(cx), before);
    }

    #[gpui_kit::test]
    fn a_disabled_button_does_not_act(cx: &mut TestAppContext) {
        let opened = open(cx);
        cx.update_window(opened.handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("off", cx);
            assert_eq!(window.find("off").disabled(), Some(true));
        })
        .expect("the window is open");
    }
}
