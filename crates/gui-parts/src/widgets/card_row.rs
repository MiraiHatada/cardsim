//! カードの行。コスト・名前・枚数を1行に並べ、細い絵の帯を敷く。

use gpui_kit::prelude::*;
use gpui_kit::{Div, Role, SharedString, Stateful, div, img, px};

use super::copies::{on_card_click, row_copies};
use super::{CardPress, CopyEdit, Ui, cost_badge, labelled};
use crate::art::{ArtSize, Drawn};
use crate::palette::Palette;

/// 行の高さ。
pub const CARD_ROW_H: f32 = 30.;
/// 絵の帯の幅と行の右端からの余白。
const BAND_W: f32 = 150.;
const BAND_RIGHT: f32 = 78.;
/// 名前の縁取りの不透明度。
const OUTLINE: f32 = 0.6;
/// 0枚の行で絵・コスト・名前に適用する不透明度。
const GONE: f32 = 0.35;

/// 行に描く中身。
#[derive(Clone, Debug)]
pub struct CardRow<'a> {
    pub name: &'a str,
    /// 現在のコストと印刷されたコスト。
    pub cost: Option<(i32, i32)>,
    pub image_key: Option<&'a str>,
    /// 0なら絵・コスト・名前を薄くする。行を消すかは呼び出し側が決める。
    pub count: u8,
    pub mark: Option<RowMark<'a>>,
    pub picked: bool,
}

/// 名前の右に出す印。
#[derive(Clone, Copy, Debug)]
pub enum RowMark<'a> {
    /// 値や能力が変わったカード。
    Changed(&'a str),
    /// 選んだ環境で使えないカード。＋ も薄くする。
    Unusable(&'a str),
}

/// カードの行。枚数と増減ボタンのIDは、`id` に `-count`・`-minus`・`-plus` を付けて作る。
///
/// `edit` があると − と ＋ を表示する。行を1回押すと `Pick`、1枚以上ある行のダブルクリックで `Remove` を通知する。
/// − と ＋ は `Pick` を通知しない。選択が変わって0枚の行が消えると、連打中に次の行が繰り上がるため。
/// `edit` が無ければ表示専用。ドラッグ・ドロップの処理と `.test_support()` は呼び出し側が付ける。
pub fn card_row(
    ui: Ui,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    row: &CardRow,
    edit: Option<CopyEdit>,
) -> Stateful<Div> {
    let palette = ui.palette;
    let id = id.into();
    let gone = row.count == 0;
    let edit = edit.map(|edit| CopyEdit {
        can_add: edit.can_add && !matches!(row.mark, Some(RowMark::Unusable(_))),
        ..edit
    });
    let band = match ui.art.drawn(row.image_key, ArtSize::Band) {
        Drawn::Picture(image) => Some(image),
        Drawn::Emblem | Drawn::Blank => None,
    };
    let has_band = band.is_some();
    let copies = row_copies(palette, &id, row.count, edit.as_ref());
    labelled(id, Role::ListItem, label)
        .aria_selected(row.picked)
        .flex_none()
        .w_full()
        .h(px(CARD_ROW_H))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .overflow_hidden()
        .border_b_1()
        .border_color(palette.border)
        .text_size(px(12.))
        .text_color(palette.text)
        .when(row.picked, |line| line.bg(palette.picked_row))
        .when_some(edit, |line, edit| {
            let double = (!gone).then_some(CardPress::Remove);
            line.when(!row.picked, |line| {
                line.hover(|style| style.bg(palette.hover))
            })
            .on_click(on_card_click(edit.press, double))
        })
        .when_some(band, |line, image| {
            line.child(
                div()
                    .absolute()
                    .right(px(BAND_RIGHT))
                    .top_0()
                    .w(px(BAND_W))
                    .h(px(CARD_ROW_H))
                    .when(gone, |band| band.opacity(GONE))
                    .child(img(image).size_full()),
            )
        })
        .when(row.picked, |line| {
            line.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(3.))
                    .h_full()
                    .bg(palette.picked),
            )
        })
        .when_some(row.cost, |line, (cost, printed)| {
            line.child(
                cost_badge(palette, cost, printed, 20., 12.)
                    .relative()
                    .when(gone, |badge| badge.opacity(GONE)),
            )
        })
        .child(name(palette, row.name, has_band).when(gone, |name| name.opacity(GONE)))
        .when_some(row.mark, |line, mark| {
            let (text, color) = match mark {
                RowMark::Changed(text) => (text, palette.keyword_on_art),
                RowMark::Unusable(text) => (text, palette.down_on_art),
            };
            line.child(
                div()
                    .relative()
                    .flex_none()
                    .px(px(5.))
                    .rounded(px(3.))
                    .bg(palette.label_on_art)
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .text_color(color)
                    .child(text.to_string()),
            )
        })
        .child(copies)
}

/// カード名。絵の上でも読めるよう、地の色の文字を1pxずらして重ねて縁取る。
/// gpui は文字に影を付けられない。
fn name(palette: &'static Palette, name: &str, outlined: bool) -> Div {
    let text = || {
        div()
            .w_full()
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(name.to_string())
    };
    let around = [
        (-1., -1.),
        (0., -1.),
        (1., -1.),
        (-1., 0.),
        (1., 0.),
        (-1., 1.),
        (0., 1.),
        (1., 1.),
    ];
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .when(outlined, |name| {
            name.children(around.map(|(x, y)| {
                text()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .text_color(palette.background.opacity(OUTLINE))
            }))
        })
        .child(text().relative())
}
