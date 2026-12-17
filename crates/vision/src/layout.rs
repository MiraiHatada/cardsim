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

use image::RgbaImage;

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

/// 相手のカウンタ：手札のアイコンN、デッキのアイコンN、クラスによっては墓場のアイコンN。
pub const ENEMY_COUNTS: Region = Region::anchored(1610, 40, 1890, 100, Anchor::End, Anchor::Start);
/// 相手の「墓場の髑髏 ×N」の「×N」の部分（一部のクラスだけ。例：ナイトメア）。
pub const ENEMY_GRAVE_BAR: Region =
    Region::anchored(1778, 100, 1885, 155, Anchor::End, Anchor::Start);
/// 「PP+1」（エクストラPP）ボタン全体。
pub const EXTRA_PP: Region = Region::anchored(1590, 160, 1885, 250, Anchor::End, Anchor::Centre);
/// ボタンの2行目「Nターン後に再使用可」の先頭の数字。
pub const EXTRA_PP_COOLDOWN: Region =
    Region::anchored(1635, 208, 1668, 246, Anchor::End, Anchor::Centre);
/// その2行目の残り（行が表示されているかを見るのに使う）。
pub const EXTRA_PP_COOLDOWN_LINE: Region =
    Region::anchored(1635, 208, 1875, 246, Anchor::End, Anchor::Centre);
/// 相手の「PP a /b」。
pub const ENEMY_PP: Region = Region::anchored(1610, 262, 1905, 358, Anchor::End, Anchor::Centre);
/// 丸いターン終了ボタン（青い「ターン終了」か赤い「ENEMY TURN」）。
pub const TURN: Region = Region::anchored(1630, 370, 1860, 590, Anchor::End, Anchor::Centre);
/// 自分の「PP a /b」。下のオーブの行は含まない。
pub const MY_PP: Region = Region::anchored(1610, 605, 1905, 680, Anchor::End, Anchor::Centre);
/// 「コンボ数 (icon) ×N」の「×N」の部分。
pub const COMBO: Region = Region::anchored(246, 922, 332, 992, Anchor::Start, Anchor::End);
/// 自分のカウンタ：手札のアイコンN、デッキのアイコンN、墓場のアイコンN。
pub const MY_COUNTS: Region = Region::anchored(30, 990, 340, 1052, Anchor::Start, Anchor::End);
/// 相手のリーダーのライフの探索範囲。
pub const ENEMY_LIFE_SEARCH: Region =
    Region::anchored(1070, 30, 1195, 150, Anchor::Centre, Anchor::Start);
/// 相手のリーダーのライフ（赤い盾の中の数字。既定は1080pの箱）。
pub const ENEMY_LIFE: Region = Region::anchored(1090, 45, 1175, 140, Anchor::Centre, Anchor::Start);
/// 相手の進化ポイント（金のバッジ）。数字の下の点は含まない。
pub const ENEMY_EP: Region = Region::anchored(790, 120, 880, 200, Anchor::Centre, Anchor::Start);
/// 相手の超進化ポイント（紫のバッジ）。
pub const ENEMY_SEP: Region = Region::anchored(1040, 120, 1130, 200, Anchor::Centre, Anchor::Start);
/// 自分のリーダーのライフの探索範囲（手を上げた位置と下げた位置の両方を含む）。
pub const MY_LIFE_SEARCH: Region =
    Region::anchored(1080, 700, 1240, 930, Anchor::Centre, Anchor::End);
/// 自分のリーダーのライフ（既定は1080pの箱）。
pub const MY_LIFE: Region = Region::anchored(1125, 745, 1215, 845, Anchor::Centre, Anchor::End);
/// 自分の進化ポイント。
pub const MY_EP: Region = Region::anchored(795, 730, 885, 810, Anchor::Centre, Anchor::End);
/// 自分の超進化ポイント。
pub const MY_SEP: Region = Region::anchored(1030, 730, 1125, 810, Anchor::Centre, Anchor::End);
/// 上のPP+1ボタンの探索範囲（相手が後攻のとき）。
pub const EXTRA_PP_TOP_SEARCH: Region =
    Region::anchored(1580, 150, 1895, 260, Anchor::End, Anchor::Centre);
/// 下のPP+1ボタンの探索範囲（自分が後攻のとき）。
pub const EXTRA_PP_BOT_SEARCH: Region =
    Region::anchored(1580, 700, 1895, 860, Anchor::End, Anchor::End);

/// 領域名と領域の対応。デバッグ表示用。
pub const REGIONS: &[(&str, Region)] = &[
    ("enemy_counts", ENEMY_COUNTS),
    ("enemy_grave_bar", ENEMY_GRAVE_BAR),
    ("extra_pp", EXTRA_PP),
    ("extra_pp_cooldown", EXTRA_PP_COOLDOWN),
    ("extra_pp_cooldown_line", EXTRA_PP_COOLDOWN_LINE),
    ("enemy_pp", ENEMY_PP),
    ("turn", TURN),
    ("my_pp", MY_PP),
    ("combo", COMBO),
    ("my_counts", MY_COUNTS),
    ("enemy_life", ENEMY_LIFE),
    ("enemy_ep", ENEMY_EP),
    ("enemy_sep", ENEMY_SEP),
    ("my_life", MY_LIFE),
    ("my_ep", MY_EP),
    ("my_sep", MY_SEP),
];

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
        let enemy = place.rect(&ENEMY_LIFE).expect("the enemy life is inside");
        assert_eq!(enemy.y0, (45.0f32 / 1080.0 * 900.0).round() as u32);
        let my = place.rect(&MY_LIFE).expect("my life is inside");
        assert_eq!(
            my.y1,
            1200 - ((1080 - 845) as f32 * 5.0 / 6.0).round() as u32
        );
        // 16:9の画面では、割合だけで測ったときと同じ箱になる
        let place = Place::new(1920, 1080);
        assert_eq!(
            place.rect(&ENEMY_LIFE).map(PixelRect::tuple),
            Some((1090, 45, 85, 95))
        );
        assert_eq!(
            place.rect(&MY_LIFE).map(PixelRect::tuple),
            Some((1125, 745, 90, 100))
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
}
