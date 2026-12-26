//! クレストと【信仰】の丸。5つの枠を分け合う [rule:crest.shared-slots]。

use cardsim_app::{FaceView, SeatView};
use cardsim_gui_parts::art::{ArtSize, Drawn};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, FontWeight, IntoElement, ObjectFit, ParentElement, Role, TestSupportExt as _, div,
    img,
};

use crate::ids;
use crate::view::at;
use cardsim_gui_parts::unit::unit;
use cardsim_gui_parts::widgets::{Ui, labelled, with_tooltip};

const SLOTS: usize = 5;
const DISC: f32 = 34.;
const GAP: f32 = 5.;

/// 各枠に表示するクレストか【信仰】。
struct Crest<'a> {
    name: &'a str,
    face: &'a FaceView,
    faith: bool,
    count: Option<u32>,
}

/// 枠の並び。信仰が先で、クレストは得た順に続く。
fn crests(view: &SeatView) -> Vec<Crest<'_>> {
    let faiths = view.faiths.iter().map(|faith| Crest {
        name: &faith.name,
        face: &faith.face,
        faith: true,
        count: Some(faith.value),
    });
    let crests = view.crests.iter().map(|crest| Crest {
        name: &crest.name,
        face: &crest.face,
        faith: false,
        count: crest.countdown.map(u32::from),
    });
    faiths.chain(crests).take(SLOTS).collect()
}

/// 描画前に読み込む画像のキーと切り抜く範囲。
pub(crate) fn faces(view: &SeatView) -> impl Iterator<Item = (String, ArtSize)> {
    crests(view)
        .into_iter()
        .filter_map(|crest| {
            let key = crest.face.image_key.clone()?;
            Some((key, ArtSize::from(crest.face)))
        })
        .collect::<Vec<_>>()
        .into_iter()
}

/// 絵が無い丸に出す字。最後の「・」の次の2文字で、「・」が無ければ先頭の2文字。
fn initials(name: &str) -> String {
    name.rsplit('・')
        .next()
        .unwrap_or_default()
        .chars()
        .take(2)
        .collect()
}

/// 5つの枠。`mirrored` なら右端から埋める。
pub(crate) fn crest_row(
    ui: Ui,
    view: &SeatView,
    left: f32,
    top: f32,
    mirrored: bool,
) -> Vec<AnyElement> {
    let crests = crests(view);
    (0..SLOTS)
        .map(|slot| {
            let column = if mirrored { SLOTS - 1 - slot } else { slot };
            let x = left + column as f32 * (DISC + GAP);
            match crests.get(slot) {
                Some(crest) => disc(ui, view, slot, crest, x, top),
                None => at(x, top)
                    .size(unit(DISC))
                    .rounded_full()
                    .border(unit(1.))
                    .border_color(ui.palette.border)
                    .bg(ui.palette.background)
                    .into_any_element(),
            }
        })
        .collect()
}

fn disc(ui: Ui, view: &SeatView, slot: usize, crest: &Crest<'_>, x: f32, y: f32) -> AnyElement {
    let palette = ui.palette;
    let ring = if crest.faith {
        palette.text
    } else {
        palette.evolved
    };
    let label = crest.count.map_or_else(
        || crest.name.to_string(),
        |count| format!("{} {count}", crest.name),
    );
    let face = match ui
        .art
        .drawn(crest.face.image_key.as_deref(), ArtSize::from(crest.face))
    {
        Drawn::Picture(image) => img(image)
            .size_full()
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        Drawn::Blank => div().into_any_element(),
        Drawn::Emblem => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            // 右下の数の札に字が隠れないよう、札があれば上へ寄せる。
            .when(crest.count.is_some(), |face| face.pb(unit(6.)))
            .text_size(unit(12.))
            .line_height(unit(16.))
            .font_weight(FontWeight::BOLD)
            .whitespace_nowrap()
            .child(initials(crest.name))
            .into_any_element(),
    };
    let disc = labelled(ids::crest(view.seat, slot), Role::Image, label.clone())
        .absolute()
        .left(unit(x))
        .top(unit(y))
        .size(unit(DISC))
        .rounded_full()
        .bg(palette.background)
        .child(face)
        // 縁は絵の上に重ねる。
        .child(
            at(0., 0.)
                .size_full()
                .rounded_full()
                .border(unit(1.))
                .border_color(ring),
        )
        .children(crest.count.map(|count| {
            let text = count.to_string();
            let width = if text.len() > 1 { 22. } else { 17. };
            at(37. - width, 19.)
                .w(unit(width))
                .h(unit(17.))
                .rounded(unit(8.5))
                .border(unit(1.))
                .border_color(ring)
                .bg(palette.background)
                .flex()
                .items_center()
                .justify_center()
                .text_size(unit(11.))
                .line_height(unit(15.))
                .font_weight(FontWeight::BOLD)
                .child(text)
        }));
    with_tooltip(disc, Some(label))
        .test_support()
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_initials_follow_the_last_middle_dot() {
        assert_eq!(initials("あい・うえ・おかき"), "おか");
        assert_eq!(initials("かきく"), "かき");
        assert_eq!(initials("あい・う"), "う");
        assert_eq!(initials(""), "");
    }
}
