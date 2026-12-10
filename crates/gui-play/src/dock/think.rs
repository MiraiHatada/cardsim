//! 下の中央の欄：思考の候補と読み筋。入力は無い。

use cardsim_app::TimelineView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, IntoElement, ParentElement, Role, TestSupportExt as _, div, px, relative,
};

use crate::ids;
use cardsim_gui_parts::widgets::{Ui, labelled, muted, pane_heading};

/// 下の中央：表示している手の思考の候補と読み筋。
pub(crate) fn think_pane(ui: Ui, timeline: &TimelineView) -> AnyElement {
    let palette = ui.palette;
    let labels = ui.labels;
    let thought = timeline.thought.as_ref();
    let heading = labels.thought_heading(
        thought.map(|thought| thought.agent.as_str()),
        thought.and_then(|thought| thought.summary.as_deref()),
    );
    let mut candidates = v_flex()
        .id(ids::PLAY_THOUGHT)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(3.));
    match thought {
        None => candidates = candidates.child(muted(palette, labels.no_thought())),
        Some(thought) => {
            let max_visits = thought
                .candidates
                .iter()
                .filter_map(|candidate| candidate.visits)
                .max()
                .unwrap_or(0)
                .max(1);
            for (index, candidate) in thought.candidates.iter().enumerate() {
                let mut numbers = Vec::new();
                if let Some(value) = candidate.value {
                    numbers.push(format!("{value:+.2}"));
                }
                if let Some(visits) = candidate.visits {
                    numbers.push(visits.to_string());
                }
                let share = candidate
                    .visits
                    .map(|visits| visits as f32 / max_visits as f32);
                candidates = candidates.child(
                    labelled(
                        ids::play_candidate(index),
                        Role::ListItem,
                        labels.candidate(candidate),
                    )
                    .aria_selected(candidate.chosen)
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(px(6.))
                    .py(px(4.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(if candidate.chosen {
                        palette.pp
                    } else {
                        palette.border_none
                    })
                    .when(candidate.chosen, |row| row.bg(palette.candidate))
                    .child(
                        h_flex()
                            .justify_between()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(candidate.description.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(palette.muted)
                                    .child(labels.candidate_numbers(&numbers)),
                            ),
                    )
                    .when_some(share, |row, share| {
                        row.child(
                            div()
                                .mt(px(3.))
                                .h(px(4.))
                                .w_full()
                                .rounded(px(2.))
                                .bg(palette.bar_track)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(share))
                                        .rounded(px(2.))
                                        .bg(palette.pp),
                                ),
                        )
                    })
                    .test_support(),
                );
            }
        }
    }
    h_flex()
        .id(ids::PLAY_THINK)
        .flex_1()
        .min_w_0()
        .h_full()
        .p(px(8.))
        .gap(px(12.))
        .items_start()
        .border_r_1()
        .border_color(palette.border)
        .child(
            v_flex()
                .w(px(300.))
                .flex_none()
                .h_full()
                .gap(px(6.))
                .child(pane_heading(palette, heading))
                .child(candidates.role(Role::List).test_support()),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .child(pane_heading(palette, labels.reading_heading()))
                .child(muted(palette, labels.reading_empty())),
        )
        .into_any_element()
}
