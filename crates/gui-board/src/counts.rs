//! 手札・デッキ・墓場の枚数の箱と、クラスの要の数の段。

use cardsim_app::{Class, SeatView, StatRow};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FontWeight, IntoElement, ParentElement, Rgba, Role, TestSupportExt as _, div,
};

use crate::ids;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{Ui, labelled};

/// 盤面の上端がこの高さを超えて隠れたら、上の席の枚数を2列にまとめる。
/// いちばん高いエルフの枚数欄（下端134、高さ101）の上端に合わせ、どのクラスでも数が切れないようにする。
const COMPACT_CUT: f32 = 33.;

/// 要の数の段の地に混ぜるクラスの色の割合。
const KEY_TINT: f32 = 0.15;

pub(crate) fn is_compact(cut: f32) -> bool {
    cut > COMPACT_CUT
}

/// 枚数やコンボの表示項目。
struct Count {
    row: StatRow,
    value: u32,
    /// 数の色。`None` なら字の色。
    color: Option<Rgba>,
}

/// 箱に並べる数と、箱の下の段へ出すクラスの要の数。同じ数は2か所に出さない。
struct Counts {
    boxed: Vec<Count>,
    key: Option<(Count, Rgba)>,
}

impl Counts {
    fn of(ui: Ui, view: &SeatView, class: Option<Class>) -> Self {
        let palette = ui.palette;
        let count = |row, value| Count {
            row,
            value,
            color: None,
        };
        let deck = Count {
            // 勝利のカードがあれば、枚数によらず緑 [rule:zones.deck-out]。
            color: if view.deck_victory {
                Some(palette.up)
            } else {
                (view.deck_len == 0).then_some(palette.down)
            },
            ..count(StatRow::Deck, view.deck_len as u32)
        };
        let mut boxed = vec![count(StatRow::Hand, view.hand_len as u32), deck];
        let cemetery = count(StatRow::Cemetery, view.cemetery_count);
        let key = match class {
            Some(Class::Abyss) => Some((cemetery, palette.classes.abyss)),
            Some(Class::Forest) => {
                boxed.push(cemetery);
                Some((
                    count(StatRow::Combo, u32::from(view.combo)),
                    palette.classes.forest,
                ))
            }
            _ => {
                boxed.push(cemetery);
                None
            }
        };
        Self { boxed, key }
    }

    fn label(&self, ui: Ui) -> String {
        self.boxed
            .iter()
            .chain(self.key.as_ref().map(|(count, _)| count))
            .map(|count| format!("{} {}", ui.labels.stat(count.row), count.value))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// 枚数の箱と要の数の段。上の席（`above`）では両方をまとめて下に寄せる。
pub(crate) fn count_box(
    ui: Ui,
    view: &SeatView,
    class: Option<Class>,
    left: f32,
    top: f32,
    above: bool,
) -> AnyElement {
    let palette = ui.palette;
    let counts = Counts::of(ui, view, class);
    let line = |count: &Count, size: f32| {
        [
            div().child(ui.labels.stat(count.row)).into_any_element(),
            div()
                .text_size(unit(size))
                .font_weight(FontWeight::BOLD)
                .text_color(count.color.unwrap_or(palette.text))
                .child(count.value.to_string())
                .into_any_element(),
        ]
    };
    labelled(ids::counts(view.seat), Role::Group, counts.label(ui))
        .absolute()
        .left(unit(left))
        .top(unit(top))
        .w(unit(100.))
        .h(unit(120.))
        .flex()
        .flex_col()
        .when(above, gpui_kit::Styled::justify_end)
        .gap(unit(4.))
        .text_size(unit(11.))
        .text_color(palette.muted)
        .child(
            v_flex()
                .flex_none()
                .py(unit(4.))
                .border(unit(1.))
                .border_color(palette.border)
                .rounded(unit(5.))
                .bg(palette.background)
                .children(counts.boxed.iter().map(|count| {
                    h_flex()
                        .h(unit(19.))
                        .px(unit(9.))
                        .line_height(unit(19.))
                        .justify_between()
                        .children(line(count, 14.))
                })),
        )
        .children(counts.key.as_ref().map(|(count, color)| {
            h_flex()
                .flex_none()
                .h(unit(30.))
                .pl(unit(7.))
                .pr(unit(10.))
                .border_l(unit(3.))
                .border_color(*color)
                .rounded(unit(3.))
                .bg(palette.background.blend(color.opacity(KEY_TINT)))
                .text_color(palette.text)
                .justify_between()
                .children(line(count, 18.))
        }))
        .test_support()
        .into_any_element()
}

/// 窓が低いときは上の席の枚数を1行に2項目ずつ並べる。要の数はクラスの色で示す。
pub(crate) fn compact_counts(ui: Ui, view: &SeatView, class: Option<Class>) -> AnyElement {
    let palette = ui.palette;
    let counts = Counts::of(ui, view, class);
    let cells: Vec<_> = counts
        .boxed
        .iter()
        .map(|count| (count, None))
        .chain(
            counts
                .key
                .as_ref()
                .map(|(count, color)| (count, Some(*color))),
        )
        .collect();
    labelled(
        ids::compact_counts(view.seat),
        Role::Group,
        counts.label(ui),
    )
    .absolute()
    .left(unit(942.))
    .top(unit(96.))
    .w(unit(104.))
    .h(unit(40.))
    .px(unit(5.))
    .flex()
    .flex_col()
    .justify_center()
    .border(unit(1.))
    .border_color(palette.border)
    .rounded(unit(5.))
    .bg(palette.background)
    .text_size(unit(11.))
    .text_color(palette.muted)
    .children(cells.chunks(2).map(|pair| {
        h_flex()
            .h(unit(18.))
            .line_height(unit(18.))
            .gap(unit(8.))
            .children(pair.iter().enumerate().map(|(column, (count, key))| {
                h_flex()
                    .when(column == 0, |cell| cell.w(unit(41.)).flex_none())
                    .gap(unit(4.))
                    .whitespace_nowrap()
                    .when_some(*key, gpui_kit::Styled::text_color)
                    .child(ui.labels.stat(count.row))
                    .child(
                        div()
                            .text_size(unit(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(key.or(count.color).unwrap_or(palette.text))
                            .child(count.value.to_string()),
                    )
            }))
    }))
    .test_support()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// エルフの枚数欄は、19の行が3つ、上下の余白と枠で10、すき間4、コンボの段30で高さ101。下端の134から引くと上端は33。
    #[test]
    fn the_counts_become_compact_before_the_tallest_box_is_cut() {
        assert!(!is_compact(0.));
        assert!(!is_compact(33.));
        assert!(is_compact(34.));
    }
}
