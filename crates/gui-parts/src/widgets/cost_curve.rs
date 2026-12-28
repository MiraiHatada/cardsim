//! コスト曲線。コストの段ごとの枚数を棒で出す。

use cardsim_app::COST_BUCKETS;
use gpui_kit::prelude::*;
use gpui_kit::{ElementId, ParentElement, Rgba, Role, div, px};

use crate::palette::Palette;

use super::labelled;

/// 欄の高さ。
pub const COST_CURVE_H: f32 = 92.;
/// いちばん多い段の棒の高さ。
const BAR_MAX: f32 = 50.;

/// `counts` の棒を並べる。いちばん多い段が欄に収まる高さにする。
/// 段の下にはコスト（最後の段は `10+`）、棒の上には枚数を出す。0枚の段は枚数を出さない。
/// 読み上げ名と値には、段ごとの枚数をコスト順に空白区切りで並べる。
/// 呼ぶ側が `.test_support()` を付ける。
pub fn cost_curve(
    palette: &'static Palette,
    id: impl Into<ElementId>,
    counts: &[usize; COST_BUCKETS],
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let text = counts.map(|count| count.to_string()).join(" ");
    let most = counts.iter().copied().max().unwrap_or(0).max(1);
    let steps = counts.iter().enumerate().map(|(step, &count)| {
        let cost = if step + 1 == COST_BUCKETS {
            format!("{COST_BUCKETS}+")
        } else {
            (step + 1).to_string()
        };
        let number = if count == 0 {
            String::new()
        } else {
            count.to_string()
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .text_size(px(10.))
            .line_height(px(14.))
            .text_color(palette.muted)
            .child(number)
            .child(
                div()
                    .w_full()
                    .h(px((BAR_MAX * count as f32 / most as f32).round()))
                    .rounded_t(px(2.))
                    .bg(Rgba {
                        a: 0.6,
                        ..palette.accent
                    }),
            )
            .child(cost)
    });
    labelled(id, Role::Label, text)
        .flex_none()
        .h(px(COST_CURVE_H))
        .px(px(12.))
        .pt(px(8.))
        .pb(px(6.))
        .flex()
        .gap(px(5.))
        .border_t_1()
        .border_color(palette.border)
        .children(steps)
}
