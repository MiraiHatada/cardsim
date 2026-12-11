//! 閉じる印の×。タブと記録の画面の帯が同じ見た目で使う。
//!
//! マウスを枠に乗せると地が `mark_hover`、絵が `muted` から `text` になる。
//! 保存していないタブは、タブ全体にマウスが乗るまで×の代わりに丸を出す。

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, IntoElement, ParentElement, Role, SharedString, TestSupportExt as _, div, px, svg,
};

use crate::palette::Palette;
use crate::widgets::{Handler, labelled};

/// 印の絵の大きさ。丸と×で同じにする。
pub const MARK_ICON: f32 = 12.;

/// 枠の角の丸み。
const MARK_RADIUS: f32 = 3.;

/// ×の絵。24×24の升目の (12,12) が中心。
const CLOSE_SVG: &str = r#"<svg viewBox="0 0 24 24"><path d="M4.5 4.5 19.5 19.5M19.5 4.5 4.5 19.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"#;

/// 丸の絵。×と同じ升目・同じ大きさで描く。
const UNSAVED_SVG: &str =
    r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="6" fill="currentColor"/></svg>"#;

/// 保存していないタブの丸。`reveal_on` のグループにマウスが乗るまで丸を出し、×を隠す。
pub struct UnsavedMark {
    /// 丸の要素ID。
    pub id: String,
    /// 丸を×に替える要素のグループ名（タブ全体）。
    pub reveal_on: String,
}

/// 閉じる印のボタン。`size` は押せる枠の大きさ。
///
/// `unsaved` があれば、その `reveal_on` のグループにマウスが乗るまで×の代わりに丸を出す。
pub fn close_mark(
    palette: &'static Palette,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    size: f32,
    unsaved: Option<UnsavedMark>,
    press: Handler<()>,
) -> AnyElement {
    let id = id.into();
    let group = format!("{id}-mark");
    labelled(id, Role::Button, label)
        .group(group.clone())
        .flex_none()
        .w(px(size))
        .h(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(MARK_RADIUS))
        .cursor_pointer()
        .hover(|style| style.bg(palette.mark_hover))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            press(&(), window, cx);
        })
        .child(mark_icon(palette, group, unsaved))
        .test_support()
        .into_any_element()
}

/// ×と、保存していないタブの丸を同じ枠に重ねる。
fn mark_icon(
    palette: &'static Palette,
    mark_group: String,
    unsaved: Option<UnsavedMark>,
) -> AnyElement {
    let mut cross = div()
        .absolute()
        .top_0()
        .left_0()
        .w(px(MARK_ICON))
        .h(px(MARK_ICON))
        .child(
            svg()
                .data(CLOSE_SVG.as_bytes())
                .size_full()
                .text_color(palette.muted)
                .group_hover(mark_group, |style| style.text_color(palette.text)),
        );
    if let Some(unsaved) = &unsaved {
        cross = cross
            .opacity(0.)
            .group_hover(unsaved.reveal_on.clone(), |style| style.opacity(1.));
    }
    let mut icon = div()
        .relative()
        .flex_none()
        .w(px(MARK_ICON))
        .h(px(MARK_ICON))
        .child(cross);
    if let Some(unsaved) = unsaved {
        icon = icon.child(
            div()
                .id(unsaved.id)
                .role(Role::Image)
                .absolute()
                .top_0()
                .left_0()
                .w(px(MARK_ICON))
                .h(px(MARK_ICON))
                .group_hover(unsaved.reveal_on, |style| style.opacity(0.))
                .child(
                    svg()
                        .data(UNSAVED_SVG.as_bytes())
                        .size_full()
                        .text_color(palette.muted),
                )
                .test_support(),
        );
    }
    icon.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_share_the_view_box_and_center() {
        for svg in [CLOSE_SVG, UNSAVED_SVG] {
            assert!(svg.contains(r#"viewBox="0 0 24 24""#));
        }
        assert!(CLOSE_SVG.contains("M4.5 4.5 19.5 19.5"));
        assert!(UNSAVED_SVG.contains(r#"cx="12" cy="12" r="6""#));
    }
}
