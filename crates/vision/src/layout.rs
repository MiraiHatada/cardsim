//! 1080pの基準座標で表した領域を、画面の画素座標へ写す。
//!
//! 画面全体に共通の倍率 `s = min(width / 1920, height / 1080)` を使う。
//! 拡大後に残る余白に対し、各領域を左・上端、中央、右・下端のいずれかへ配置する。
//!
//! 基準座標xから画面座標x'への変換は次のとおり。y軸も同じ式を使う。
//!
//! ```text
//! x' = origin_x[anchor_x] + x * s
//! origin_x = [0, (width - 1920 * s) / 2, width - 1920 * s]
//! ```
//!
//! 16:9の画面では余白が0となり、どのアンカーでも同じ座標になる。

use cardsim_cv::imgproc::{Interpolation, resize, warp_affine};
use cardsim_cv::{Channels, Image8Buf};
use image::RgbaImage;

use crate::marks::crop_rgba_rgb;

/// 画面の倍率と寄せ先（左・中央・右 × 上・中央・下）ごとの原点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    origin_x: [f32; 3],
    origin_y: [f32; 3],
}

impl Place {
    /// 窓の大きさから倍率と寄せ先ごとの原点を決める。
    pub fn new(width: u32, height: u32) -> Self {
        let s = scale(width, height);
        let spare_x = width as f32 - REF_W * s;
        let spare_y = height as f32 - REF_H * s;
        Self {
            width,
            height,
            scale: s,
            origin_x: [0.0, spare_x / 2.0, spare_x],
            origin_y: [0.0, spare_y / 2.0, spare_y],
        }
    }

    /// 横の寄せ先の原点。
    pub fn origin_x(&self, anchor: Anchor) -> f32 {
        self.origin_x[anchor.index()]
    }

    /// 縦の寄せ先の原点。
    pub fn origin_y(&self, anchor: Anchor) -> f32 {
        self.origin_y[anchor.index()]
    }

    /// 領域を画素の矩形にし、画面外の部分を切り詰める。
    /// 幅か高さが0なら `None`。
    pub fn rect(&self, region: &Region) -> Option<PixelRect> {
        if self.width == 0 || self.height == 0 || self.scale <= 0.0 {
            return None;
        }
        let ox = self.origin_x(region.anchor_x);
        let oy = self.origin_y(region.anchor_y);
        let s = self.scale;
        let fx = |f: f32| (ox + f * REF_W * s).round();
        let fy = |f: f32| (oy + f * REF_H * s).round();
        let x0 = fx(region.x0).max(0.0).min(self.width as f32) as u32;
        let x1 = fx(region.x1).max(0.0).min(self.width as f32) as u32;
        let y0 = fy(region.y0).max(0.0).min(self.height as f32) as u32;
        let y1 = fy(region.y1).max(0.0).min(self.height as f32) as u32;
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(PixelRect { x0, y0, x1, y1 })
    }
}

/// 画素の矩形。右端 `x1` と下端 `y1` は含まない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl PixelRect {
    pub fn width(self) -> u32 {
        self.x1 - self.x0
    }

    pub fn height(self) -> u32 {
        self.y1 - self.y0
    }

    pub fn tuple(self) -> (u32, u32, u32, u32) {
        (self.x0, self.y0, self.width(), self.height())
    }
}

/// 1920×1080の基準画面に対する比率で保持する軸平行の矩形。
/// 右端 `x1` と下端 `y1` は含まない。
/// 画面の余白に対する配置を `anchor_x` と `anchor_y` で指定する。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub anchor_x: Anchor,
    pub anchor_y: Anchor,
}

const REF_W: f32 = 1920.0;
const REF_H: f32 = 1080.0;

/// 拡大後に残る余白に対する領域の配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// 左端・上端。
    Start,
    /// 余った空間の中央。
    Centre,
    /// 右端・下端。
    End,
}

impl Anchor {
    fn index(self) -> usize {
        match self {
            Anchor::Start => 0,
            Anchor::Centre => 1,
            Anchor::End => 2,
        }
    }
}

/// 画面全体に適用するUIの拡大率。
pub fn scale(width: u32, height: u32) -> f32 {
    (width as f32 / REF_W).min(height as f32 / REF_H)
}

impl Region {
    /// 1920×1080で測った画素座標から、左・上寄せの領域を作る。
    pub const fn from_1080p(x0: u32, y0: u32, x1: u32, y1: u32) -> Self {
        Self::anchored(x0, y0, x1, y1, Anchor::Start, Anchor::Start)
    }

    /// 1920×1080で測った画素座標と軸ごとのアンカーから領域を作る。
    pub const fn anchored(
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
        anchor_x: Anchor,
        anchor_y: Anchor,
    ) -> Self {
        Self {
            x0: x0 as f32 / REF_W,
            y0: y0 as f32 / REF_H,
            x1: x1 as f32 / REF_W,
            y1: y1 as f32 / REF_H,
            anchor_x,
            anchor_y,
        }
    }

    /// 1080pの基準座標での左・上・右・下。
    pub fn box_1080(&self) -> (f32, f32, f32, f32) {
        (
            self.x0 * REF_W,
            self.y0 * REF_H,
            self.x1 * REF_W,
            self.y1 * REF_H,
        )
    }

    /// 1080pの基準座標で左右上下へ `dx`・`dy` 画素広げた領域。寄せ先はそのまま。
    #[must_use]
    pub fn expanded_1080(&self, dx: f32, dy: f32) -> Self {
        Self {
            x0: (self.x0 - dx / REF_W).max(0.0),
            y0: (self.y0 - dy / REF_H).max(0.0),
            x1: (self.x1 + dx / REF_W).min(1.0),
            y1: (self.y1 + dy / REF_H).min(1.0),
            anchor_x: self.anchor_x,
            anchor_y: self.anchor_y,
        }
    }

    /// `place` の倍率と原点を使って画素の矩形を求める。
    pub fn rect(&self, place: &Place) -> Option<PixelRect> {
        place.rect(self)
    }

    /// 画面サイズ `width × height` に対応する画素の矩形。切り取れなければ `None`。
    pub fn pixel_rect(&self, width: u32, height: u32) -> Option<PixelRect> {
        Place::new(width, height).rect(self)
    }
}

/// 丸いターン終了ボタン（青い「ターン終了」か赤い「ENEMY TURN」）。
pub const TURN: Region = Region::anchored(1630, 370, 1860, 590, Anchor::End, Anchor::Centre);

/// 自分の枚数の欄：手札、デッキ、墓場。
pub const MY_COUNTS: Region = Region::anchored(30, 985, 345, 1055, Anchor::Start, Anchor::End);
/// 相手の枚数の欄：手札、デッキ、墓場。
pub const ENEMY_COUNTS: Region = Region::anchored(1600, 35, 1895, 105, Anchor::End, Anchor::Start);
/// 自分の専用パネル（コンボ数か、墓場の枚数）の数字。
pub const MY_PANEL: Region = Region::anchored(240, 925, 340, 990, Anchor::Start, Anchor::End);
/// 相手の専用パネルの数字。
pub const ENEMY_PANEL: Region = Region::anchored(1780, 95, 1880, 160, Anchor::End, Anchor::Start);
/// 自分のPPの現在値と最大値。
pub const MY_PP: Region = Region::anchored(1610, 605, 1905, 690, Anchor::End, Anchor::Centre);
/// 相手のPPの現在値と最大値。
pub const ENEMY_PP: Region = Region::anchored(1610, 262, 1905, 358, Anchor::End, Anchor::Centre);
/// 相手のリーダーの体力の盾。
pub const ENEMY_SHIELD: Region =
    Region::anchored(1080, 40, 1180, 145, Anchor::Centre, Anchor::Start);
/// 自分のリーダーの体力の盾。
pub const MY_SHIELD: Region = Region::anchored(1122, 745, 1222, 850, Anchor::Centre, Anchor::End);
/// 手札の並びに応じて下がった自分の体力の盾。
pub const MY_SHIELD_LOW: Region =
    Region::anchored(1111, 812, 1211, 917, Anchor::Centre, Anchor::End);
/// 相手の進化の丸（点を含む）。
pub const ENEMY_EP: Region = Region::anchored(790, 115, 880, 215, Anchor::Centre, Anchor::Start);
/// 相手の超進化の丸。
pub const ENEMY_SEP: Region = Region::anchored(1040, 115, 1130, 215, Anchor::Centre, Anchor::Start);
/// 自分の進化の丸。
pub const MY_EP: Region = Region::anchored(795, 715, 885, 825, Anchor::Centre, Anchor::End);
/// 自分の超進化の丸。
pub const MY_SEP: Region = Region::anchored(1030, 715, 1125, 825, Anchor::Centre, Anchor::End);
/// 下がった位置の自分の進化の丸。
pub const MY_EP_LOW: Region = Region::anchored(784, 782, 874, 892, Anchor::Centre, Anchor::End);
/// 下がった位置の自分の超進化の丸。
pub const MY_SEP_LOW: Region = Region::anchored(1019, 782, 1114, 892, Anchor::Centre, Anchor::End);
/// 上の（相手の）PP+1ボタンの「Nターン後に再使用可」の数字。
pub const TOP_COOLDOWN: Region =
    Region::anchored(1625, 205, 1680, 250, Anchor::End, Anchor::Centre);
/// 下の（自分の）PP+1ボタンの再使用までのターン数。
pub const BOTTOM_COOLDOWN: Region =
    Region::anchored(1625, 770, 1680, 818, Anchor::End, Anchor::Centre);
/// 上のPP+1ボタンの全体。
pub const TOP_BUTTON: Region = Region::anchored(1625, 168, 1860, 250, Anchor::End, Anchor::Centre);
/// 下のPP+1ボタンの全体。
pub const BOTTOM_BUTTON: Region =
    Region::anchored(1625, 733, 1860, 815, Anchor::End, Anchor::Centre);

/// 領域名と領域の対応。デバッグ表示用。
pub const REGIONS: &[(&str, Region)] = &[
    ("turn", TURN),
    ("my_counts", MY_COUNTS),
    ("enemy_counts", ENEMY_COUNTS),
    ("my_panel", MY_PANEL),
    ("enemy_panel", ENEMY_PANEL),
    ("my_pp", MY_PP),
    ("enemy_pp", ENEMY_PP),
    ("enemy_shield", ENEMY_SHIELD),
    ("my_shield", MY_SHIELD),
    ("my_shield_low", MY_SHIELD_LOW),
    ("enemy_ep", ENEMY_EP),
    ("enemy_sep", ENEMY_SEP),
    ("my_ep", MY_EP),
    ("my_sep", MY_SEP),
    ("my_ep_low", MY_EP_LOW),
    ("my_sep_low", MY_SEP_LOW),
    ("top_cooldown", TOP_COOLDOWN),
    ("bottom_cooldown", BOTTOM_COOLDOWN),
    ("top_button", TOP_BUTTON),
    ("bottom_button", BOTTOM_BUTTON),
];

/// 欄を切り出して1080p相当のRGB画像にそろえる。切り出せなければ `None`。
///
/// 縮小には画素の面積平均、拡大には双線形補間を使う。拡大時は画面外を黒にする。
pub fn normalized(frame: &RgbaImage, region: &Region) -> Option<Image8Buf> {
    let (width, height) = (frame.width(), frame.height());
    let place = Place::new(width, height);
    let (bx0, by0, bx1, by1) = region.box_1080();
    let (bx0, by0, bx1, by1) = (bx0.round(), by0.round(), bx1.round(), by1.round());
    let out_width = (bx1 - bx0) as usize;
    let out_height = (by1 - by0) as usize;
    if place.scale >= 1.0 {
        let rect = place.rect(region)?;
        let rgb = crop_rgba_rgb(frame.as_raw(), width, height, rect)?;
        if rect.width() as usize == out_width && rect.height() as usize == out_height {
            return Some(rgb);
        }
        return resize(rgb.view(), out_width, out_height, Interpolation::Area);
    }
    if place.scale <= 0.0 {
        return None;
    }
    let s = f64::from(place.scale);
    let ox = f64::from(place.origin_x(region.anchor_x));
    let oy = f64::from(place.origin_y(region.anchor_y));
    let low = |origin: f64, value: f32| (origin + f64::from(value) * s).floor() - 1.0;
    let high = |origin: f64, value: f32| (origin + f64::from(value) * s).ceil() + 1.0;
    let rect = PixelRect {
        x0: low(ox, bx0).max(0.0) as u32,
        y0: low(oy, by0).max(0.0) as u32,
        x1: high(ox, bx1).min(f64::from(width)).max(0.0) as u32,
        y1: high(oy, by1).min(f64::from(height)).max(0.0) as u32,
    };
    if rect.x1 <= rect.x0 || rect.y1 <= rect.y0 {
        return None;
    }
    let rgb = crop_rgba_rgb(frame.as_raw(), width, height, rect)?;
    // `warp_affine` は元の点を出力の点へ写す向きの行列を取る。
    let matrix = [
        1.0 / s,
        0.0,
        (f64::from(rect.x0) - ox) / s - f64::from(bx0),
        0.0,
        1.0 / s,
        (f64::from(rect.y0) - oy) / s - f64::from(by0),
    ];
    warp_affine(rgb.view(), &matrix, out_width, out_height)
}

/// 同じフレームから何度も画像を切り出すための [`normalized`] の高速版。
/// 画面の倍率が1倍を超え2倍以下なら、面積加重平均を縦横に分けて固定小数点で計算する。
/// 非整数倍率の `resize` より速いが、丸めで画素値が1だけ異なることがある。
pub(crate) fn shrunk(frame: &RgbaImage, region: &Region) -> Option<Image8Buf> {
    let place = Place::new(frame.width(), frame.height());
    if place.scale <= 1.0 || place.scale > 2.0 {
        return normalized(frame, region);
    }
    let (bx0, by0, bx1, by1) = region.box_1080();
    let out_width = (bx1.round() - bx0.round()) as usize;
    let out_height = (by1.round() - by0.round()) as usize;
    let rect = place.rect(region)?;
    let (width, height) = (rect.width() as usize, rect.height() as usize);
    // 画面の端で欠けた欄や、丸めで3点に収まらない欄は、`resize` に任せる。
    let fits = |source: usize, out: usize| source >= out && source <= out * 2;
    if !fits(width, out_width) || !fits(height, out_height) {
        return normalized(frame, region);
    }
    let columns = area_taps(width, out_width);
    let rows = area_taps(height, out_height);
    let stride = frame.width() as usize * 4;
    let span = width * 4;
    // 重み0の画素も含めて常に横3画素を読むので、右端に2画素分の余白を取る。
    let mut sums = vec![0u32; span + 8];
    let mut out = Vec::with_capacity(out_width * out_height * 3);
    for &(first_row, weights) in &rows {
        sums.fill(0);
        for (offset, weight) in weights.into_iter().enumerate() {
            if weight == 0 {
                continue;
            }
            let at = (rect.y0 as usize + first_row + offset) * stride + rect.x0 as usize * 4;
            for (sum, &value) in sums.iter_mut().zip(&frame.as_raw()[at..at + span]) {
                *sum += weight * u32::from(value);
            }
        }
        for &(first_column, [a, b, c]) in &columns {
            let taps = &sums[first_column * 4..first_column * 4 + 12];
            out.extend(std::array::from_fn::<u8, 3, _>(|channel| {
                let sum = a * taps[channel] + b * taps[channel + 4] + c * taps[channel + 8];
                ((sum + (1 << (2 * TAP_BITS - 1))) >> (2 * TAP_BITS)) as u8
            }));
        }
    }
    Image8Buf::from_vec(out, out_width, out_height, Channels::Three)
}

/// 面積の重みの小数部のビット数。画素値に縦横の重みを掛けても `u32` に収まる。
const TAP_BITS: u32 = 12;

/// 出力画素ごとに、参照する入力画素の先頭位置と3画素分の重みを返す。重みの和は `1 << TAP_BITS`。
/// `source` は `out` 以上、2倍以下。
fn area_taps(source: usize, out: usize) -> Vec<(usize, [u32; 3])> {
    let scale = source as f64 / out as f64;
    (0..out)
        .map(|index| {
            let (from, to) = (index as f64 * scale, (index + 1) as f64 * scale);
            let first = from as usize;
            // 重みの和を保つため、累積値を丸めてから隣との差を取る。
            let edge = |at: usize| {
                let covered = (at as f64).clamp(from, to) - from;
                (covered / scale * f64::from(1u32 << TAP_BITS)).round() as u32
            };
            let mut weights = [0, 1, 2].map(|k| edge(first + k + 1) - edge(first + k));
            // 浮動小数点の誤差で端が欠けても、和を合わせる。
            let total: u32 = weights.iter().sum();
            let last = weights.iter().rposition(|&weight| weight > 0).unwrap_or(0);
            weights[last] += (1 << TAP_BITS) - total;
            (first, weights)
        })
        .collect()
}

/// `frame` から `region` を切り出す。切り取れなければ0×0の絵を返す。
pub fn crop(frame: &RgbaImage, region: &Region) -> RgbaImage {
    let place = Place::new(frame.width(), frame.height());
    match place.rect(region) {
        Some(rect) => {
            image::imageops::crop_imm(frame, rect.x0, rect.y0, rect.width(), rect.height())
                .to_image()
        }
        None => RgbaImage::new(0, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_16_by_9_frame_ignores_the_anchors() {
        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
            let place = Place::new(w, h);
            for (name, r) in REGIONS {
                let plain = Region {
                    anchor_x: Anchor::Start,
                    anchor_y: Anchor::Start,
                    ..*r
                };
                let moved = Region {
                    anchor_x: Anchor::Centre,
                    anchor_y: Anchor::End,
                    ..*r
                };
                assert_eq!(place.rect(&plain), place.rect(&moved), "{name} at {w}x{h}");
            }
        }
    }

    #[test]
    fn a_4_by_3_frame_keeps_the_right_column_at_the_right_and_centres_it() {
        // 1600x1200：s = min(1600/1920, 1200/1080) = 0.8333。
        // 1920s = 1600、1080s = 900。
        // 右の列は右端からの距離を保ち、中央の帯に置かれる。
        let place = Place::new(1600, 1200);
        let rect = place.rect(&TURN).expect("the turn button is inside");
        assert_eq!(
            rect.x0,
            (1600.0f32 - (1920.0 - 1630.0) * 5.0 / 6.0).round() as u32
        );
        let centre = (1200.0f32 - 900.0) / 2.0;
        assert_eq!(rect.y0, (centre + 370.0f32 / 1080.0 * 900.0).round() as u32);
    }

    #[test]
    fn the_life_shields_hang_from_the_top_and_the_bottom() {
        let place = Place::new(1600, 1200);
        let enemy = place
            .rect(&ENEMY_SHIELD)
            .expect("the enemy shield is inside");
        assert_eq!(enemy.y0, (40.0f32 / 1080.0 * 900.0).round() as u32);
        let my = place.rect(&MY_SHIELD).expect("my shield is inside");
        assert_eq!(
            my.y1,
            1200 - ((1080 - 850) as f32 * 5.0 / 6.0).round() as u32
        );
        // 16:9の画面では、割合だけで測ったときと同じ箱になる
        let place = Place::new(1920, 1080);
        assert_eq!(
            place.rect(&ENEMY_SHIELD).map(PixelRect::tuple),
            Some((1080, 40, 100, 105))
        );
        assert_eq!(
            place.rect(&MY_SHIELD).map(PixelRect::tuple),
            Some((1122, 745, 100, 105))
        );
    }

    #[test]
    fn a_tiny_frame_has_no_rect_instead_of_panicking() {
        let place = Place::new(2, 2);
        for (name, r) in REGIONS {
            let _ = place.rect(r);
            assert!(
                place
                    .rect(r)
                    .is_none_or(|rect| rect.width() > 0 && rect.height() > 0),
                "{name}"
            );
        }
        assert!(place.rect(&TURN).is_none());
    }

    #[test]
    fn a_region_outside_the_frame_is_none() {
        let place = Place::new(10, 10);
        let outside = Region::anchored(2000, 2000, 2100, 2100, Anchor::Start, Anchor::Start);
        assert_eq!(place.rect(&outside), None);
        assert_eq!(
            Region::from_1080p(10, 10, 10, 20).pixel_rect(1920, 1080),
            None
        );
    }

    /// 固定小数点で求めた面積加重平均と `resize` の結果の差は画素値で最大1。
    #[test]
    fn a_shrunk_patch_is_the_area_resize_within_one_step() {
        let mut state = 1u32;
        for (width, height) in [(2560, 1440), (3840, 2160), (2256, 1269)] {
            let frame = RgbaImage::from_fn(width, height, |_, _| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let [_, r, g, b] = state.to_be_bytes();
                image::Rgba([r, g, b, 255])
            });
            for region in [
                Region::anchored(79, 817, 191, 929, Anchor::Start, Anchor::End),
                Region::anchored(1483, 19, 1595, 131, Anchor::End, Anchor::Start),
            ] {
                let fast = shrunk(&frame, &region).expect("inside the frame");
                let exact = normalized(&frame, &region).expect("inside the frame");
                assert_eq!((fast.width(), fast.height()), (112, 112));
                let far = fast.data().iter().zip(exact.data());
                let far = far.map(|(a, b)| a.abs_diff(*b)).max();
                assert!(far <= Some(1), "{width}x{height}: {far:?}");
            }
        }
    }
}
