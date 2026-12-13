//! 詳細の選ぶ欄。今の値を出したボタンを押すと、下に選択肢が開く。
//!
//! 画面のビューも `Context` も持たない。選択肢の行き先は呼ぶ側が `Handler` で渡す。

use std::rc::Rc;

use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::{Handler, labelled};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::prelude::*;
use gpui_kit::{Anchor, AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _};

/// 選ぶ欄の選択肢。
#[derive(Clone)]
pub(super) struct SelectItem {
    pub label: String,
    /// 今の値に印を付ける。
    pub checked: bool,
    /// 選べない選択肢か。
    pub disabled: bool,
    /// この選択肢の前に区切りを置く。
    pub separator: bool,
    /// 選ぶものではなく案内の文か。
    pub label_only: bool,
    /// 選んだときの行き先。`label_only` なら `None`。
    pub action: Option<Handler<()>>,
}

impl SelectItem {
    /// 選べる選択肢。
    pub(super) fn pick(label: impl Into<String>, checked: bool, action: Handler<()>) -> Self {
        Self {
            label: label.into(),
            checked,
            disabled: false,
            separator: false,
            label_only: false,
            action: Some(action),
        }
    }

    /// 案内の文。選べない。
    pub(super) fn note(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            checked: false,
            disabled: true,
            separator: false,
            label_only: true,
            action: None,
        }
    }

    /// 前に区切りを置く。
    pub(super) fn after_separator(mut self) -> Self {
        self.separator = true;
        self
    }
}

/// `Handler<T>` に値 `value` を閉じ込めて、`Handler<()>` にする。
pub(super) fn on<T: Clone + 'static>(handler: &Handler<T>, value: T) -> Handler<()> {
    let handler = handler.clone();
    Rc::new(move |(), window, cx| handler(&value, window, cx))
}

/// 今の値を出すボタン。押すと下に選択肢が開く。`muted` なら薄い字で出す。
/// `enabled` が偽なら薄くして押せなくし、選択肢を開かない。
///
/// 地・枠・高さ・角の丸めは、`outline` にした既定の `Button`（入力欄と同じテーマの色）で名前の入力欄に揃える。
pub(super) fn select(
    palette: &'static Palette,
    id: &str,
    text: &str,
    muted: bool,
    enabled: bool,
    items: Vec<SelectItem>,
) -> AnyElement {
    let trigger_id = format!("{id}-trigger");
    let label = text.to_string();
    let mut button = Button::new(trigger_id)
        .label(label.clone())
        .outline()
        .dropdown_caret(enabled)
        .w_full()
        .min_w_0();
    if muted || !enabled {
        button = button.text_color(palette.muted);
    }
    let button = if enabled {
        button
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, _, _| {
                for item in &items {
                    if item.separator {
                        menu = menu.item(PopupMenuItem::separator());
                    }
                    menu = if item.label_only {
                        menu.item(PopupMenuItem::label(item.label.clone()))
                    } else {
                        let mut entry =
                            PopupMenuItem::new(item.label.clone()).checked(item.checked);
                        if item.disabled {
                            entry = entry.disabled(true);
                        }
                        if let Some(action) = &item.action {
                            let action = action.clone();
                            entry = entry.on_click(move |_, window, cx| action(&(), window, cx));
                        }
                        menu.item(entry)
                    };
                }
                menu
            })
            .into_any_element()
    } else {
        button.disabled(true).into_any_element()
    };
    labelled(id.to_string(), Role::Button, text.to_string())
        .flex_1()
        .min_w_0()
        .child(button)
        .test_support()
        .into_any_element()
}
