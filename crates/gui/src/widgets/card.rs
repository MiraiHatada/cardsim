use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Background, FontWeight, IntoElement, ObjectFit, ParentElement, Path, PathBuilder,
    Pixels, Rgba, SharedString, canvas, div, img, linear_color_stop, linear_gradient,
    pattern_slash, point, px,
};

use cardsim_app::Evolution;

use crate::art::{ArtSize, ArtStore, Drawn};
use crate::palette::Palette;

/// 場のカードの幅・高さ。超進化は幅だけ広い。
pub const BOARD_W: f32 = 112.;
pub const WIDE_W: f32 = 176.;
pub const CARD_H: f32 = 145.;
/// 手札のカードの幅・高さ。裏も同じ大きさで描く。
pub const HAND_W: f32 = 100.;
pub const HAND_H: f32 = 130.;
/// 絵の高さ。
pub const ART_H: f32 = 96.;
pub const HAND_ART_H: f32 = 85.;
/// 枠の太さと角の丸み。
pub const BORDER: f32 = 2.;
pub const CARD_RADIUS: f32 = 7.;
pub const ART_RADIUS: f32 = 10.;
/// 進化の飾りの分。場の段は常にこれを上に空ける。
pub const ORNAMENT_H: f32 = 9.;
/// カード名の段と数の段。
pub const STATS_H: f32 = 26.;
pub const HAND_STATS_H: f32 = 23.;
/// 絵の上辺に重ねる影の高さ。
pub const SHADOW_H: f32 = 12.;

/// 手札を重ねずに並べる枚数と、その間隔。
pub const HAND_PLAIN: usize = 7;
pub const HAND_GAP: f32 = 8.;
/// 手札を並べられる幅。これを超える枚数は大きさを変えずに重ねる。
pub const HAND_LIMIT: f32 = 808.;

/// カード画像の高さ／幅（687 / 530）。
pub const ART_ASPECT: f32 = 687.0 / 530.0;

/// 手札の `count` 枚を並べたときの、1枚ごとの送り（左端から次の左端まで）。
/// 7枚までは間隔を空けて並べ、超えたら重ねて置ける幅に収める。
pub fn hand_step(count: usize) -> f32 {
    if count <= HAND_PLAIN {
        HAND_W + HAND_GAP
    } else {
        (HAND_LIMIT - HAND_W) / (count - 1) as f32
    }
}

/// 手札を重ねて並べるか。1枚ごとの送りがカードの幅より狭いときだけ重なる。
pub fn hand_overlaps(count: usize) -> bool {
    count > 1 && hand_step(count) < HAND_W
}

/// 場の空き枠。カードと同じく飾りの分9を上に空け、カードが無い間も場の段の高さを変えない。
pub fn empty_slot(palette: &'static Palette, width: f32, height: f32) -> gpui_kit::Div {
    div()
        .w(px(width))
        .h(px(height + ORNAMENT_H))
        .flex_none()
        .pt(px(ORNAMENT_H))
        .child(
            div()
                .w(px(width))
                .h(px(height))
                .rounded(px(CARD_RADIUS))
                .border_2()
                .border_dashed()
                .border_color(palette.border),
        )
}

/// 絵を描く矩形。
#[derive(Clone, Copy, Debug)]
pub struct ArtBox {
    pub width: f32,
    pub height: f32,
    /// 上の角の丸み。下の角は四角（カード名の段と接する）。
    pub radius: f32,
}

/// カード画像を表示する。
/// 何を描くかは [`ArtStore::drawn`] が決める。
/// 読み込みは [`ArtStore`] が行い、ここでは始めない。
pub fn art(
    palette: &'static Palette,
    store: &ArtStore,
    key: Option<&str>,
    size: ArtSize,
    name: &str,
    area: ArtBox,
) -> AnyElement {
    let frame = |child: AnyElement| {
        div()
            .w(px(area.width))
            .h(px(area.height))
            .child(child)
            .into_any_element()
    };
    match store.drawn(key, size) {
        Drawn::Picture(image) => frame(
            img(image)
                .size_full()
                .rounded_t(px(area.radius))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        ),
        // 読めなかった絵は名前の代用にして読み直さない。
        Drawn::Name => frame(name_placeholder(palette, name, area.radius)),
        Drawn::Blank => frame(
            div()
                .size_full()
                .rounded_t(px(area.radius))
                .bg(palette.placeholder)
                .into_any_element(),
        ),
    }
}

/// 絵の代わりにカード名を記した矩形。
fn name_placeholder(palette: &'static Palette, name: &str, radius: f32) -> AnyElement {
    let name: SharedString = name.to_string().into();
    div()
        .size_full()
        .rounded_t(px(radius))
        .flex()
        .items_center()
        .justify_center()
        .p(px(4.))
        .bg(palette.placeholder)
        .text_size(px(11.))
        .text_color(palette.muted)
        .child(name)
        .into_any_element()
}

/// カードの絵の欄。
/// 上辺の影と、行動済みの暗さを重ねる。
/// コストとキーワードは呼び出し側がこの要素の子として足す（暗さの上に描く）。
pub fn picture_area(
    palette: &'static Palette,
    store: &ArtStore,
    key: Option<&str>,
    size: ArtSize,
    name: &str,
    area: ArtBox,
    dimmed: bool,
) -> gpui_kit::Div {
    let mut picture = div()
        .w_full()
        .h(px(area.height))
        .flex_none()
        .relative()
        .bg(palette.panel2)
        .child(art(palette, store, key, size, name, area))
        // 上の角に残る枠の飾りを隠す、上辺の薄い影。
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(SHADOW_H))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(0, 0, 0, 0.62), 0.),
                    linear_color_stop(rgba(0, 0, 0, 0.), 1.),
                )),
        );
    if dimmed {
        picture = picture.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(palette.dim),
        );
    }
    picture
}

/// 左上に重ねるコストの丸。減っていれば丸を明るく、増えていれば字を橙にする。
pub fn cost_badge(palette: &'static Palette, cost: i32, printed: i32) -> AnyElement {
    let (background, text, ring) = if cost < printed {
        (palette.cost_up, palette.cost_up_text, palette.cost_up_ring)
    } else if cost > printed {
        (palette.cost, palette.cost_down_text, palette.cost_down_ring)
    } else {
        (palette.cost, palette.cost_text, palette.cost_ring)
    };
    div()
        .absolute()
        .top(px(3.))
        .left(px(3.))
        .min_w(px(22.))
        .h(px(22.))
        .px(px(4.))
        .rounded_full()
        .border_1()
        .border_color(ring)
        .bg(background)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(14.))
        .font_weight(FontWeight::BOLD)
        .text_color(text)
        .child(cost.to_string())
        .into_any_element()
}

/// 絵の下端に左から並べ、折り返して上へ積むキーワードの札。
pub fn keyword_chips(palette: &'static Palette, keywords: Vec<String>) -> AnyElement {
    div()
        .absolute()
        .left(px(3.))
        .right(px(3.))
        .bottom(px(3.))
        .flex()
        .flex_wrap_reverse()
        .gap(px(2.))
        .children(keywords.into_iter().map(|keyword| {
            div()
                .px(px(3.))
                .rounded(px(3.))
                .bg(palette.keyword_back)
                .text_size(px(10.))
                .line_height(px(14.))
                .text_color(palette.keyword_on_art)
                .whitespace_nowrap()
                .child(keyword)
        }))
        .into_any_element()
}

/// カード名の段。
pub fn name_line(name: &str, in_hand: bool) -> AnyElement {
    div()
        .flex_none()
        .px(px(5.))
        .pt(px(2.))
        .text_size(px(if in_hand { 10. } else { 11. }))
        .line_height(px(if in_hand { 14. } else { 15. }))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(name.to_string())
        .into_any_element()
}

/// カード名と数の段の地。進化と超進化は上から下へ色づく。
pub fn card_strip(palette: &'static Palette, evolution: Evolution) -> gpui_kit::Div {
    let background: Background = match evolution {
        Evolution::None => palette.panel2.into(),
        Evolution::Evolved => linear_gradient(
            180.,
            linear_color_stop(palette.panel2, 0.),
            linear_color_stop(palette.evolved_strip, 1.),
        ),
        Evolution::SuperEvolved => linear_gradient(
            180.,
            linear_color_stop(palette.panel2, 0.),
            linear_color_stop(palette.super_strip, 1.),
        ),
    };
    div()
        .w_full()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .bg(background)
}

/// フォロワーの数の段に出す値。
#[derive(Clone, Copy, Debug)]
pub struct StatValues {
    pub atk: i32,
    pub life: i32,
    /// 進化前の印刷された攻撃力。
    pub printed_atk: i32,
    /// 進化前の印刷された体力。
    pub printed_life: i32,
    /// 今の最大の体力（傷の判定に使う。手札には最大が無いので `None`）。
    pub max_life: Option<i32>,
}

/// 数の段の見た目。
#[derive(Clone, Copy, Debug)]
pub struct StatLayout {
    pub in_hand: bool,
    /// 重なった手札で、数の段の右の余白を7から14にする。
    pub tight: bool,
}

/// フォロワーの攻撃力と体力の段。色は変わったときだけ（強化は緑、傷は赤）。
pub fn stats_row(palette: &'static Palette, values: StatValues, layout: StatLayout) -> AnyElement {
    let StatValues {
        atk,
        life,
        printed_atk,
        printed_life,
        max_life,
    } = values;
    let (height, padding_left, padding_right, size) = layout_of(layout);
    let atk_color = if atk > printed_atk {
        palette.up
    } else if atk < printed_atk {
        palette.down
    } else {
        palette.text
    };
    // 傷（今の体力が最大より低い）を優先し、そのあとで印刷の値と比べる。
    let life_color = if max_life.is_some_and(|max| life < max) {
        palette.down
    } else if life > printed_life {
        palette.up
    } else if life < printed_life {
        palette.down
    } else {
        palette.text
    };
    div()
        .flex_none()
        .mt_auto()
        .h(px(height))
        .pl(px(padding_left))
        .pr(px(padding_right))
        .pb(px(1.))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(size))
        .line_height(px(size + 4.))
        .font_weight(FontWeight::BOLD)
        .child(div().text_color(atk_color).child(atk.to_string()))
        .child(div().text_color(life_color).child(life.to_string()))
        .into_any_element()
}

/// 数の段の高さ・左の余白・右の余白・字の大きさ。
fn layout_of(layout: StatLayout) -> (f32, f32, f32, f32) {
    if layout.in_hand {
        (HAND_STATS_H, 7., if layout.tight { 14. } else { 7. }, 18.)
    } else {
        (STATS_H, 8., 8., 20.)
    }
}

/// 数の代わりに出す種類の名前。カウントダウンがあれば「カウントダウン」と数。
pub fn kind_row(
    palette: &'static Palette,
    kind: &str,
    countdown: Option<u8>,
    layout: StatLayout,
) -> AnyElement {
    let (height, padding_left, padding_right, size) = layout_of(layout);
    let label = div()
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(palette.muted)
        .child(kind.to_string());
    let mut row = div()
        .flex_none()
        .mt_auto()
        .h(px(height))
        .pl(px(padding_left))
        .pr(px(padding_right))
        .pb(px(1.))
        .flex()
        .items_center()
        .justify_between()
        .child(label);
    if let Some(count) = countdown {
        row = row.child(
            div()
                .text_size(px(size))
                .line_height(px(size + 4.))
                .font_weight(FontWeight::BOLD)
                .text_color(palette.text)
                .child(count.to_string()),
        );
    }
    row.into_any_element()
}

/// 見本の線画の形（多角形の頂点と不透明度）。
type OrnamentShape = (&'static [(f32, f32)], f32);

/// 進化と超進化の飾り。
/// 見本の `parts.js` の `ORN` の線画を、カードの上に重ねて張り出す。
/// 形は見本のSVGの座標をそのまま持ち、不透明度を下げる形は0.55にする。
pub fn ornament(palette: &'static Palette, evolution: Evolution) -> Option<AnyElement> {
    let (width, height, color, shapes): (f32, f32, Rgba, &'static [OrnamentShape]) = match evolution
    {
        Evolution::None => return None,
        Evolution::Evolved => (56., 12., palette.evolved, &EVOLVED_ORN),
        Evolution::SuperEvolved => (104., 14., palette.super_evolved, &SUPER_ORN),
    };
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(height))
            .flex()
            .justify_center()
            .child(
                canvas(
                    move |bounds, _, _| ornament_paths(shapes, bounds.origin),
                    move |_, paths, window, _| {
                        for (path, opacity) in paths {
                            window.paint_path(path, color.opacity(opacity));
                        }
                    },
                )
                .w(px(width))
                .h(px(height)),
            )
            .into_any_element(),
    )
}

/// 見本の線画（進化）。幅56・高さ12の座標。中央の菱形と左右の翼。
const EVOLVED_ORN: [OrnamentShape; 3] = [
    (&[(28., 2.), (33., 7.), (28., 12.), (23., 7.)], 1.0),
    (
        &[
            (19., 5.),
            (21., 7.),
            (17., 11.),
            (8., 9.),
            (2., 3.),
            (11., 6.),
        ],
        1.0,
    ),
    (
        &[
            (37., 5.),
            (35., 7.),
            (39., 11.),
            (48., 9.),
            (54., 3.),
            (45., 6.),
        ],
        1.0,
    ),
];

/// 見本の線画（超進化）。幅104・高さ14の座標。左右の薄い形は0.55。
const SUPER_ORN: [OrnamentShape; 5] = [
    (&[(52., 0.), (58., 7.), (52., 14.), (46., 7.)], 1.0),
    (
        &[
            (41., 4.),
            (44., 7.),
            (39., 13.),
            (25., 10.),
            (14., 2.),
            (27., 5.),
        ],
        1.0,
    ),
    (
        &[
            (63., 4.),
            (60., 7.),
            (65., 13.),
            (79., 10.),
            (90., 2.),
            (77., 5.),
        ],
        1.0,
    ),
    (&[(3., 1.), (16., 9.), (7., 9.)], 0.55),
    (&[(101., 1.), (88., 9.), (97., 9.)], 0.55),
];

/// 線画の多角形を、閉じた道の並びにする。
fn ornament_paths(
    shapes: &[(&[(f32, f32)], f32)],
    origin: gpui_kit::Point<Pixels>,
) -> Vec<(Path, f32)> {
    shapes
        .iter()
        .filter_map(|(points, opacity)| polygon(points, origin).map(|path| (path, *opacity)))
        .collect()
}

/// 多角形を閉じた道にする。
fn polygon(points: &[(f32, f32)], origin: gpui_kit::Point<Pixels>) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut builder = PathBuilder::fill();
    builder.move_to(point(origin.x + px(first.0), origin.y + px(first.1)));
    for &(x, y) in rest {
        builder.line_to(point(origin.x + px(x), origin.y + px(y)));
    }
    builder.close();
    builder.build().ok()
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a,
    }
}

/// 相手の手札の裏。表の手札と同じ大きさで、縞を描く。
pub fn card_back(palette: &'static Palette) -> AnyElement {
    div()
        .size_full()
        .rounded(px(CARD_RADIUS - BORDER))
        .bg(palette.card_back_dark)
        .child(
            div()
                .size_full()
                .rounded(px(CARD_RADIUS - BORDER))
                .bg(pattern_slash(palette.card_back, 7., 7.)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tight_hand_widens_only_the_right_padding_of_the_stats_row() {
        let hand = StatLayout {
            in_hand: true,
            tight: false,
        };
        let tight = StatLayout {
            tight: true,
            ..hand
        };
        let board = StatLayout {
            in_hand: false,
            tight: false,
        };
        assert_eq!(layout_of(hand), (HAND_STATS_H, 7., 7., 18.));
        assert_eq!(layout_of(tight), (HAND_STATS_H, 7., 14., 18.));
        assert_eq!(layout_of(board), (STATS_H, 8., 8., 20.));
    }
}
