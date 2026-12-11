//! 記録の画面の帯。一覧を読めない・記録を開けない・取り込みに失敗した、の3つで同じ部品を使う。
//!
//! 地は薄い赤、左に赤い線、先頭に「！」の丸い印。1行は何に失敗したか（太字）と理由を並べる。

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FontWeight, IntoElement, ParentElement, Role, TestSupportExt as _, div, px, svg,
};

use cardsim_gui_parts::mark::close_mark;
use cardsim_gui_parts::palette::Palette;
use cardsim_gui_parts::widgets::labelled;

use crate::input::RecordsInput;
use crate::{BandLine, RecordsUi, ids};

/// 印の丸の絵。
const BADGE_CIRCLE: &str =
    r#"<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="currentColor"/></svg>"#;

/// 印の「！」の絵。丸の上に重ねる。
const BADGE_MARK: &str = r#"<svg viewBox="0 0 16 16"><path d="M8 4v5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/><circle cx="8" cy="11.6" r="1" fill="currentColor"/></svg>"#;

/// 印の大きさと、行の上端からのずらし。
const BADGE: f32 = 16.;
const BADGE_TOP: f32 = 3.;

/// 何に失敗したかと理由の間。
const REASON_GAP: f32 = 10.;

/// 帯。`id` は帯ごとに別の要素ID（一覧を読めない帯と、操作の誤りの帯が同時に出ることがある）。
/// `closable` が偽なら閉じるボタンを出さない。`retry` なら「もう一度読む」を出す。
pub(super) fn band(
    ui: RecordsUi,
    id: &'static str,
    lines: &[BandLine],
    closable: bool,
    retry: bool,
    input: &RecordsInput,
) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let texts = crate::view::line_texts(lines, labels);
    let close = input.close_band.clone();
    let reload = input.retry.clone();
    labelled(id, Role::Status, labels.band_text(&texts))
        .w_full()
        .flex_none()
        .relative()
        .pl(px(13.))
        .pr(px(8.))
        .py(px(7.))
        .flex()
        .items_start()
        .gap(px(9.))
        .border_b_1()
        .border_color(palette.error_line)
        .bg(palette.error_background)
        .text_size(px(12.))
        .child(
            // 左の赤い線。下の線と色を分けるため、枠ではなく重ねて描く。
            div()
                .absolute()
                .top_0()
                .left_0()
                .bottom_0()
                .w(px(3.))
                .bg(palette.down),
        )
        .child(badge(palette))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .children(lines.iter().map(|line| line_row(palette, line))),
        )
        .when(retry, |band| {
            band.child(
                labelled(ids::RECORDS_RETRY, Role::Button, ui.labels.records_reload())
                    .h(px(22.))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.panel)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .on_click(move |_: &gpui_kit::ClickEvent, window, cx| {
                        reload(&(), window, cx);
                    })
                    .child(ui.labels.records_reload())
                    .test_support(),
            )
        })
        .when(closable, |band| {
            band.child(close_mark(
                palette,
                ids::RECORDS_BAND_CLOSE,
                ui.labels.band_close(),
                22.,
                None,
                close,
            ))
        })
        .test_support()
        .into_any_element()
}

/// 先頭の「！」の丸い印。
fn badge(palette: &'static Palette) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .w(px(BADGE))
        .h(px(BADGE))
        .mt(px(BADGE_TOP))
        .child(
            svg()
                .data(BADGE_CIRCLE.as_bytes())
                .w(px(BADGE))
                .h(px(BADGE))
                .text_color(palette.down),
        )
        .child(
            div().absolute().top_0().left_0().child(
                svg()
                    .data(BADGE_MARK.as_bytes())
                    .w(px(BADGE))
                    .h(px(BADGE))
                    .text_color(palette.panel),
            ),
        )
        .into_any_element()
}

/// 帯の1行。何に失敗したかを太字で、理由をその右に出す。
fn line_row(palette: &'static Palette, line: &BandLine) -> AnyElement {
    if line.why.is_empty() {
        return div()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(palette.text)
            .font_weight(FontWeight::BOLD)
            .child(line.what.clone())
            .into_any_element();
    }
    div()
        .flex()
        .items_start()
        .gap(px(REASON_GAP))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(palette.text)
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::BOLD)
                .child(line.what.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .child(line.why.clone()),
        )
        .into_any_element()
}
