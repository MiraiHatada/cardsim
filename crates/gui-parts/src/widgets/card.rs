//! カードの札。場・手札・デッキ編集で同じものを使う。
//!
//! 画面は札の中身（[`CardFace`]）・寸法（[`CardSize`]）・枠の意味（[`CardFrame`]）を渡す。
//! 枠の色と幅に応じた寸法は部品が決める。

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Background, BoxShadow, Div, FontWeight, IntoElement, ObjectFit, ParentElement,
    Path, PathBuilder, Pixels, Rgba, Role, SharedString, Stateful, canvas, div, img,
    linear_color_stop, linear_gradient, pattern_slash, point, px,
};

use cardsim_app::{CardKind, Class, Evolution};

use super::{Ui, labelled};
use crate::art::{ArtSize, ArtStore, Drawn};
use crate::palette::Palette;

/// 場のカードの幅・高さ。超進化は幅だけ広い。
pub const BOARD_W: f32 = 112.;
pub const WIDE_W: f32 = 176.;
pub const CARD_H: f32 = 145.;
/// 手札のカードの幅・高さ。裏も同じ大きさで描く。
pub const HAND_W: f32 = 100.;
pub const HAND_H: f32 = 130.;
/// 超進化の絵の高さ。幅が広がっても場のほかのカードと高さを揃える。
const WIDE_ART_H: f32 = 96.;
/// 絵の高さ／幅。切り抜く領域（397×353）の比。
const FACE_ART_ASPECT: f32 = 353. / 397.;
/// 枠の太さと角の丸み。
const BORDER: f32 = 2.;
const CARD_RADIUS: f32 = 7.;
const ART_RADIUS: f32 = 10.;
/// 進化の飾りの分。場の段は常にこれを上に空ける。
pub const ORNAMENT_H: f32 = 9.;
/// カード名の段と数の段を合わせた高さ。札の幅では変わらない。
const STRIP_H: f32 = 45.;
const HAND_STRIP_H: f32 = 41.;
/// 数の段の高さ。
const STATS_H: f32 = 26.;
const HAND_STATS_H: f32 = 23.;
/// 絵の上辺に重ねる影の高さ。
const SHADOW_H: f32 = 12.;
/// 絵が無い札の地と記号の不透明度、記号の高さ／絵の高さ。
const EMBLEM_GROUND: f32 = 0.13;
const EMBLEM_MARK: f32 = 0.30;
const EMBLEM_H: f32 = 0.58;
/// 絵が無い使用不可の札に適用する明るさの倍率。
const UNUSABLE_LIGHT: f32 = 0.42;

/// 手札を重ねずに並べる枚数と、その間隔。
pub const HAND_PLAIN: usize = 7;
pub const HAND_GAP: f32 = 8.;
/// 手札を並べられる幅。これを超える枚数は大きさを変えずに重ねる。
pub const HAND_LIMIT: f32 = 808.;

/// カード画像の高さ／幅（687 / 530）。
pub const ART_ASPECT: f32 = 687.0 / 530.0;

/// 札の寸法。通常は幅と切り抜きの縦横比から絵の高さを決める。超進化は高さを固定する。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardSize {
    width: f32,
    art_height: f32,
    art: ArtSize,
    layout: StatLayout,
}

impl CardSize {
    /// 場とデッキ編集の札。
    pub fn tile(width: f32) -> Self {
        Self {
            width,
            art_height: face_art_height(width),
            art: ArtSize::Card,
            layout: StatLayout::Tile,
        }
    }

    /// 超進化の横長の札。
    pub fn super_evolved() -> Self {
        Self {
            width: WIDE_W,
            art_height: WIDE_ART_H,
            art: ArtSize::Wide,
            layout: StatLayout::Tile,
        }
    }

    /// 手札の寸法。字と段は場より小さい。`overlapped` は次のカードが右端に重なるか。
    pub fn hand(width: f32, overlapped: bool) -> Self {
        Self {
            width,
            art_height: face_art_height(width),
            art: ArtSize::Card,
            layout: StatLayout::Hand { overlapped },
        }
    }

    pub fn width(self) -> f32 {
        self.width
    }

    /// 札の枠の内側で、上辺から絵の下端までの距離。
    pub(super) fn art_bottom(self) -> f32 {
        self.art_height
    }

    /// 枠を含む高さ。
    pub fn height(self) -> f32 {
        let strip = match self.layout {
            StatLayout::Tile => STRIP_H,
            StatLayout::Hand { .. } => HAND_STRIP_H,
        };
        self.art_height + strip + BORDER * 2.
    }
}

/// 枠の内側の幅から、切り抜きの比で決める絵の高さ。
fn face_art_height(width: f32) -> f32 {
    ((width - BORDER * 2.) * FACE_ART_ASPECT).round()
}

/// 札に描く中身。
#[derive(Clone, Debug)]
pub struct CardFace<'a> {
    pub name: &'a str,
    /// 絵が無い札の色に使う。クラスが不明なら `None`。
    pub class: Option<Class>,
    /// 絵が無い札の記号に使う。種類が不明なら `None`。
    pub kind: Option<CardKind>,
    pub image_key: Option<&'a str>,
    pub evolution: Evolution,
    /// 現在のコストと印刷されたコスト。
    pub cost: Option<(i32, i32)>,
    pub keywords: Vec<String>,
    pub numbers: CardNumbers<'a>,
    /// 選んだ環境で使えないカード。絵だけを暗くし、数とキーワードは濃いままにする。
    pub unusable: bool,
}

/// 名前の下の段。
#[derive(Clone, Copy, Debug)]
pub enum CardNumbers<'a> {
    Stats(StatValues),
    /// 種類の表示名。カウントダウンがあるときは「カウントダウン」と残りの数。
    Kind {
        label: &'a str,
        countdown: Option<u8>,
    },
    Blank,
}

/// 枠が表す意味。1枚の札に1つだけ付く。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardFrame {
    #[default]
    Plain,
    /// プレイできる手札か、リーダーを攻撃できるカード。
    Ready,
    /// 別の形でプレイできる手札。
    AltForm,
    /// フォロワーだけを攻撃できるカード、または【アクト】できるカード。
    Limited,
    /// 行き先か、選べる対象。
    Target,
    /// マリガンで戻す。
    Swap,
    /// 選択中の札。
    Picked,
}

impl CardFrame {
    /// 枠の色 [fact:screen.card-frames]。画面は意味だけを渡し、色を選ばない。
    pub fn color(self, palette: &Palette) -> Rgba {
        match self {
            Self::Plain => palette.border,
            Self::Ready => palette.source,
            Self::AltForm => palette.alt_form,
            Self::Limited => palette.limited,
            Self::Target => palette.target,
            Self::Swap => palette.swap,
            Self::Picked => palette.picked,
        }
    }
}

/// 表の札。クリック・ドラッグ・ドロップの処理と `.test_support()` は呼び出し側が付ける。
pub fn card(
    ui: Ui,
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: CardSize,
    face: &CardFace,
    frame: CardFrame,
) -> Stateful<Div> {
    let palette = ui.palette;
    let numbers = match face.numbers {
        CardNumbers::Stats(values) => stats_row(palette, values, size.layout),
        CardNumbers::Kind { label, countdown } => kind_row(palette, label, countdown, size.layout),
        CardNumbers::Blank => div().into_any_element(),
    };
    shell(palette, id, label, size, frame)
        .bg(palette.panel2)
        .child(picture_area(palette, ui.art, size, face))
        .child(
            card_strip(palette, face.evolution)
                .child(name_line(face.name, size.layout))
                .child(numbers),
        )
}

/// 裏の札。表と同じ大きさで、縞を描く。
pub fn face_down_card(
    palette: &'static Palette,
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: CardSize,
    frame: CardFrame,
) -> Stateful<Div> {
    shell(palette, id, label, size, frame)
        .bg(palette.card_back_dark)
        .child(card_back(palette))
}

/// 札の外形と枠。
fn shell(
    palette: &'static Palette,
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    size: CardSize,
    frame: CardFrame,
) -> Stateful<Div> {
    let color = frame.color(palette);
    labelled(id, Role::Image, label)
        .aria_selected(matches!(frame, CardFrame::Picked | CardFrame::Swap))
        .flex_none()
        .w(px(size.width()))
        .h(px(size.height()))
        .rounded(px(CARD_RADIUS))
        .border(px(BORDER))
        .border_color(color)
        // 選んだ札は外側へ1px太く見せる。枠そのものを太くすると中身が動く。
        .when(frame == CardFrame::Picked, |tile| {
            tile.shadow(vec![BoxShadow {
                color: color.into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            }])
        })
        .overflow_hidden()
        .flex()
        .flex_col()
}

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
pub fn empty_slot(palette: &'static Palette, width: f32, height: f32) -> Div {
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

/// カード画像の要素を返す。画像を使わないか読み込めなかったときは `None`。
/// 読み込みは [`ArtStore`] が行い、ここでは始めない。
pub fn art(
    palette: &'static Palette,
    store: &ArtStore,
    key: Option<&str>,
    size: ArtSize,
    area: ArtBox,
) -> Option<AnyElement> {
    let frame = div().w(px(area.width)).h(px(area.height));
    let content = match store.drawn(key, size) {
        Drawn::Picture(image) => img(image)
            .size_full()
            .rounded_t(px(area.radius))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        Drawn::Blank => div()
            .size_full()
            .rounded_t(px(area.radius))
            .bg(palette.placeholder)
            .into_any_element(),
        Drawn::Emblem => return None,
    };
    Some(frame.child(content).into_any_element())
}

/// 札の絵の欄。左上にコスト、下端にキーワードを重ねる。
fn picture_area(
    palette: &'static Palette,
    store: &ArtStore,
    size: CardSize,
    face: &CardFace,
) -> Div {
    let area = ArtBox {
        width: size.width - BORDER * 2.,
        height: size.art_height,
        radius: ART_RADIUS,
    };
    let picture = div()
        .w_full()
        .h(px(area.height))
        .flex_none()
        .relative()
        .bg(palette.panel2);
    let picture = match art(palette, store, face.image_key, size.art, area) {
        Some(art) => picture
            .child(art)
            // 上辺に薄い影を重ね、上の角に残る枠の飾りを隠す。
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
            )
            .when(face.unusable, |picture| {
                picture.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(palette.dim),
                )
            }),
        None => picture
            .border_b_1()
            .border_color(palette.border)
            .child(emblem(palette, face, area.height)),
    };
    picture
        .when_some(face.cost, |picture, (cost, printed)| {
            picture.child(
                cost_badge(palette, cost, printed, 22., 14.)
                    .absolute()
                    .top(px(3.))
                    .left(px(3.)),
            )
        })
        .when(!face.keywords.is_empty(), |picture| {
            picture.child(keyword_chips(palette, face.keywords.clone()))
        })
}

/// 絵の代わりにクラス色の地とカードの種類を示す記号を表示する。
fn emblem(palette: &'static Palette, face: &CardFace, height: f32) -> AnyElement {
    let color = palette.classes.of(face.class.unwrap_or(Class::Neutral));
    let color = if face.unusable {
        Rgba {
            r: color.r * UNUSABLE_LIGHT,
            g: color.g * UNUSABLE_LIGHT,
            b: color.b * UNUSABLE_LIGHT,
            a: color.a,
        }
    } else {
        color
    };
    let side = height * EMBLEM_H;
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded_t(px(CARD_RADIUS - BORDER))
        .bg(color.opacity(EMBLEM_GROUND))
        .flex()
        .items_center()
        .justify_center()
        .when_some(face.kind.and_then(emblem_shape), |ground, shape| {
            ground.child(
                canvas(
                    move |bounds, _, _| {
                        let scale = side / EMBLEM_VIEW;
                        let points: Vec<_> =
                            shape.iter().map(|&(x, y)| (x * scale, y * scale)).collect();
                        polygon(&points, bounds.origin)
                    },
                    move |_, path, window, _| {
                        if let Some(path) = path {
                            window.paint_path(path, color.opacity(EMBLEM_MARK));
                        }
                    },
                )
                .w(px(side))
                .h(px(side)),
            )
        })
        .into_any_element()
}

/// 記号の座標範囲の一辺。
const EMBLEM_VIEW: f32 = 24.;

/// 種類の記号を表す多角形。フォロワーは剣、スペルは星、アミュレットは六角形。盾は【守護】と紛らわしいので使わない。
fn emblem_shape(kind: CardKind) -> Option<Vec<(f32, f32)>> {
    match kind {
        // 縦に描いた剣を中心のまわりに45度傾ける。
        CardKind::Follower => Some(SWORD.iter().map(|&point| tilted(point)).collect()),
        CardKind::Spell => Some(STAR.to_vec()),
        CardKind::Amulet => Some(HEXAGON.to_vec()),
        CardKind::Crest => None,
    }
}

/// 記号の中心を軸に点を時計回りに45度回転させる。
fn tilted((x, y): (f32, f32)) -> (f32, f32) {
    let center = EMBLEM_VIEW / 2.;
    let (dx, dy) = (x - center, y - center);
    let turn = core::f32::consts::FRAC_1_SQRT_2;
    (center + (dx - dy) * turn, center + (dx + dy) * turn)
}

const SWORD: [(f32, f32); 15] = [
    (12., -2.),
    (14.3, 1.2),
    (14.3, 15.2),
    (18., 15.2),
    (18., 17.6),
    (13.4, 17.6),
    (13.4, 22.2),
    (14.2, 24.2),
    (9.8, 24.2),
    (10.6, 22.2),
    (10.6, 17.6),
    (6., 17.6),
    (6., 15.2),
    (9.7, 15.2),
    (9.7, 1.2),
];

const STAR: [(f32, f32); 8] = [
    (12., 1.),
    (14.6, 9.4),
    (23., 12.),
    (14.6, 14.6),
    (12., 23.),
    (9.4, 14.6),
    (1., 12.),
    (9.4, 9.4),
];

const HEXAGON: [(f32, f32); 6] = [
    (12., 1.),
    (21.5, 6.5),
    (21.5, 17.5),
    (12., 23.),
    (2.5, 17.5),
    (2.5, 6.5),
];

/// コストの丸。減っていれば丸を明るく、増えていれば字を橙にする。`side` は高さ、`text_size` は字の大きさ。
pub(super) fn cost_badge(
    palette: &'static Palette,
    cost: i32,
    printed: i32,
    side: f32,
    text_size: f32,
) -> Div {
    let (background, text, ring) = if cost < printed {
        (palette.cost_up, palette.cost_up_text, palette.cost_up_ring)
    } else if cost > printed {
        (palette.cost, palette.cost_down_text, palette.cost_down_ring)
    } else {
        (palette.cost, palette.cost_text, palette.cost_ring)
    };
    div()
        .flex_none()
        .min_w(px(side))
        .h(px(side))
        .px(px(4.))
        .rounded_full()
        .border_1()
        .border_color(ring)
        .bg(background)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(text_size))
        .font_weight(FontWeight::BOLD)
        .text_color(text)
        .child(cost.to_string())
}

/// 絵の下端に左から並べ、折り返して上へ積むキーワードの札。
fn keyword_chips(palette: &'static Palette, keywords: Vec<String>) -> AnyElement {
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
                .bg(palette.label_on_art)
                .text_size(px(10.))
                .line_height(px(14.))
                .text_color(palette.keyword_on_art)
                .whitespace_nowrap()
                .child(keyword)
        }))
        .into_any_element()
}

/// カード名の段。
fn name_line(name: &str, layout: StatLayout) -> AnyElement {
    let (size, line) = match layout {
        StatLayout::Tile => (11., 15.),
        StatLayout::Hand { .. } => (10., 14.),
    };
    div()
        .flex_none()
        .px(px(5.))
        .pt(px(2.))
        .text_size(px(size))
        .line_height(px(line))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(name.to_string())
        .into_any_element()
}

/// カード名と数の段の地。進化と超進化は上から下へ色づく。
fn card_strip(palette: &'static Palette, evolution: Evolution) -> Div {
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

/// 字と段の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatLayout {
    Tile,
    /// `overlapped` なら、次のカードに隠れる分だけ体力を内側へ寄せる。
    Hand {
        overlapped: bool,
    },
}

/// フォロワーの攻撃力と体力の段。色は変わったときだけ（強化は緑、傷は赤）。
fn stats_row(palette: &'static Palette, values: StatValues, layout: StatLayout) -> AnyElement {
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
    match layout {
        StatLayout::Tile => (STATS_H, 8., 8., 20.),
        StatLayout::Hand { overlapped } => {
            (HAND_STATS_H, 7., if overlapped { 14. } else { 7. }, 18.)
        }
    }
}

/// 数の代わりに出す種類の名前。カウントダウンがあれば「カウントダウン」と数。
fn kind_row(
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

/// 線画の多角形を閉じたパスの並びにする。
fn ornament_paths(
    shapes: &[(&[(f32, f32)], f32)],
    origin: gpui_kit::Point<Pixels>,
) -> Vec<(Path, f32)> {
    shapes
        .iter()
        .filter_map(|(points, opacity)| polygon(points, origin).map(|path| (path, *opacity)))
        .collect()
}

/// 多角形を閉じたパスにする。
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
fn card_back(palette: &'static Palette) -> AnyElement {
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

    /// 枠の内側の幅が2倍なら絵の高さも2倍になり、名前と数の段の高さは変わらない。
    #[test]
    fn the_width_decides_only_the_height_of_the_picture() {
        let inner = |factor: f32| 108. * factor + BORDER * 2.;
        for size in [CardSize::tile, |width| CardSize::hand(width, false)] {
            let (one, two) = (size(inner(1.)), size(inner(2.)));
            assert_eq!(two.art_height, one.art_height * 2.);
            assert_eq!(two.height() - two.art_height, one.height() - one.art_height);
        }
    }

    /// 場の段の高さを揃えるため、超進化は幅だけが広い。
    #[test]
    fn a_super_evolved_card_is_as_tall_as_a_board_card() {
        let (board, wide) = (CardSize::tile(BOARD_W), CardSize::super_evolved());
        assert!(wide.width() > board.width());
        assert_eq!(wide.height(), board.height());
    }

    /// 場と手札の段は、札の高さの定数で場所を取る。
    #[test]
    fn the_rows_reserve_the_height_of_their_cards() {
        assert_eq!(CardSize::tile(BOARD_W).height(), CARD_H);
        assert_eq!(CardSize::hand(HAND_W, true).height(), HAND_H);
    }

    #[test]
    fn an_overlapped_hand_widens_only_the_right_padding_of_the_stats_row() {
        let (height, left, right, text) = layout_of(StatLayout::Hand { overlapped: false });
        let overlapped = layout_of(StatLayout::Hand { overlapped: true });
        assert_eq!(
            (overlapped.0, overlapped.1, overlapped.3),
            (height, left, text)
        );
        assert!(overlapped.2 > right);
    }

    /// 記号は座標の枠からはみ出さない。
    #[test]
    fn every_emblem_stays_in_its_box() {
        for kind in [CardKind::Follower, CardKind::Spell, CardKind::Amulet] {
            for (x, y) in emblem_shape(kind).expect("a kind of card in a deck") {
                assert!((0. ..=24.).contains(&x), "{kind:?} x={x}");
                assert!((0. ..=24.).contains(&y), "{kind:?} y={y}");
            }
        }
    }
}
