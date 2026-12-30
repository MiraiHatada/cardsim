//! カード情報の欄。どの画面でも同じものを使う。
//!
//! 画面は [`CardInfoPanel`] で欄の大きさと文面に残す高さ、画面ごとの行を渡す。
//! 上から見出し、絵、名前の行、画面ごとの行、文面、別の形の枠の順に並べる。
//! 見出しは動かず、その下だけがスクロールする。

use cardsim_app::{AltFormInfo, CardInfo, EvolvedLine};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Div, ElementId, FontWeight, IntoElement, ParentElement, Role, Stateful,
    TestSupportExt as _, div, px,
};

use super::{ART_ASPECT, ArtBox, Ui, art, labelled, muted, pane_heading};
use crate::art::ArtSize;
use crate::palette::Palette;

/// 欄の左右と下の余白。
const PAD: f32 = 10.;
/// 見出しの段の高さ。
const HEADING_H: f32 = 30.;
/// 進化後の文面で段と段の間に取る余白。
const SECTION_GAP: f32 = 18.;

/// 詳細を出すカード。
#[derive(Clone, Debug)]
pub struct InfoCard {
    pub image_key: Option<String>,
    pub info: CardInfo,
}

/// カード情報の欄に画面が渡す値。
pub struct CardInfoPanel<'a> {
    /// 表示するカード。`None` ならカードのクリックを促す。
    pub card: Option<&'a InfoCard>,
    /// 欄の幅と高さ。
    pub width: f32,
    pub height: f32,
    /// 文面に残す高さ。絵は欄の残りを使う。
    pub reserved: f32,
    /// 名前の行と文面の間に出す、画面ごとの行。`None` なら場所を取らない。
    pub rows: Option<AnyElement>,
}

/// 絵の幅と高さ。欄の大きさと文面に残す高さだけで決まり、カードの文面には依らない。
/// 絵に使える幅か高さが0以下なら `None`。
pub fn info_art_size(width: f32, height: f32, reserved: f32) -> Option<(f32, f32)> {
    let room = height - HEADING_H - reserved;
    let art_w = (room / ART_ASPECT).min(width - PAD * 2.);
    (art_w > 0.).then_some((art_w, art_w * ART_ASPECT))
}

/// カード情報の欄。子要素のIDには欄の `id` を接頭辞として付ける。
/// 枠線は呼び出し側で付ける。欄自体をテストで参照する場合は `.test_support()` も付ける。
pub fn card_info_panel(ui: Ui, id: &str, panel: CardInfoPanel) -> Stateful<Div> {
    let palette = ui.palette;
    let heading = ui.labels.card_info_heading();
    let size = info_art_size(panel.width, panel.height, panel.reserved);
    let body = labelled(child_id(id, "body"), Role::Group, heading)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(8.))
        .px(px(PAD))
        .pb(px(PAD));
    let body = match panel.card {
        None => body.child(
            labelled(
                child_id(id, "empty"),
                Role::Label,
                ui.labels.card_info_empty(),
            )
            .flex_none()
            .child(muted(palette, ui.labels.card_info_empty()))
            .test_support(),
        ),
        Some(card) => card_body(ui, id, body, card, size, panel.rows),
    };
    labelled(crate::id(id.to_string()), Role::Group, heading)
        .w(px(panel.width))
        .h(px(panel.height))
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            labelled(child_id(id, "heading"), Role::Heading, heading)
                .flex_none()
                .h(px(HEADING_H))
                .px(px(PAD))
                .flex()
                .items_center()
                .child(pane_heading(palette, heading))
                .test_support(),
        )
        .child(body.test_support())
}

fn child_id(id: &str, child: &str) -> ElementId {
    crate::id(format!("{id}-{child}"))
}

/// カードがあるときの欄の中身。
fn card_body(
    ui: Ui,
    id: &str,
    body: Stateful<Div>,
    card: &InfoCard,
    size: Option<(f32, f32)>,
    rows: Option<AnyElement>,
) -> Stateful<Div> {
    let palette = ui.palette;
    let info = &card.info;
    // 絵が無ければ余白を取らず、名前から出す。
    let picture = size.and_then(|(width, height)| {
        art(
            palette,
            ui.art,
            card.image_key.as_deref(),
            ArtSize::Detail,
            ArtBox {
                width,
                height,
                radius: 4.,
            },
        )
    });
    body.when_some(picture, |body, picture| {
        body.child(
            div().flex_none().flex().justify_center().child(
                labelled(child_id(id, "art"), Role::Image, info.name.clone())
                    .child(picture)
                    .test_support(),
            ),
        )
    })
    .child(name_line(ui, id, info))
    .when_some(rows, |body, rows| body.child(div().flex_none().child(rows)))
    .when(!info.text.is_empty(), |body| {
        body.child(
            framed(
                labelled(child_id(id, "text"), Role::Label, info.text.clone()),
                palette,
            )
            .child(info.text.clone())
            .test_support(),
        )
    })
    .when_some(info.evolved.as_deref(), |body, sections| {
        body.child(evolved_box(ui, id, sections))
    })
    .children(
        info.alt_forms
            .iter()
            .enumerate()
            .map(|(index, form)| form_box(ui, id, index, form)),
    )
}

/// 左に名前、右端に数値を表示する。入りきらないときは名前だけを折り返す。
fn name_line(ui: Ui, id: &str, info: &CardInfo) -> Div {
    let numbers = ui.labels.card_numbers(info);
    div()
        .flex_none()
        .flex()
        .items_baseline()
        .gap(px(10.))
        .child(
            labelled(child_id(id, "name"), Role::Label, info.name.clone())
                .flex_1()
                .min_w_0()
                .text_size(px(15.))
                .child(info.name.clone())
                .test_support(),
        )
        .child(
            labelled(child_id(id, "numbers"), Role::Label, numbers.clone())
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(12.))
                .text_color(ui.palette.muted)
                .child(numbers)
                .test_support(),
        )
}

/// 文面の枠。
fn framed(element: Stateful<Div>, palette: &'static Palette) -> Stateful<Div> {
    element
        .flex_none()
        .p(px(8.))
        .rounded(px(5.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.panel)
        .text_size(px(12.))
}

/// 本体と違う進化後の文面。本体にもある行は薄い色にする。
fn evolved_box(ui: Ui, id: &str, sections: &[Vec<EvolvedLine>]) -> impl IntoElement {
    let palette = ui.palette;
    let heading = ui.labels.evolved_text();
    let mut index = 0;
    let mut content = framed(
        labelled(child_id(id, "evolved"), Role::Group, heading),
        palette,
    )
    .child(div().font_weight(FontWeight::SEMIBOLD).child(heading));
    for (section, lines) in sections.iter().enumerate() {
        for (row, line) in lines.iter().enumerate() {
            let element = labelled(
                child_id(id, &format!("evolved-line-{index}")),
                Role::Label,
                line.text.clone(),
            )
            .when(section > 0 && row == 0, |element| {
                element.mt(px(SECTION_GAP))
            })
            .when(line.in_body, |element| {
                element
                    .text_color(palette.muted)
                    .aria_description(ui.labels.line_also_in_body())
            })
            .child(line.text.clone());
            content = content.child(element.test_support());
            index += 1;
        }
    }
    content.test_support()
}

/// 別の形の枠。
fn form_box(ui: Ui, id: &str, index: usize, form: &AltFormInfo) -> impl IntoElement {
    let palette = ui.palette;
    let heading = ui.labels.alt_form_heading(form.form, form.cost);
    let read_out = format!("{heading}\n{}", form.text);
    framed(
        labelled(
            child_id(id, &format!("form-{index}")),
            Role::Group,
            heading.clone(),
        ),
        palette,
    )
    .aria_value(read_out)
    .child(muted(palette, heading))
    .when(!form.text.is_empty(), |element| {
        element.child(form.text.clone())
    })
    .test_support()
}
