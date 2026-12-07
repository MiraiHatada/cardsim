//! HUDの認識領域を、1920×1080の基準座標と軸ごとのアンカーで定義する。
//!
//! 画面全体に共通の倍率 `s = min(width / 1920, height / 1080)` を使う。
//! 拡大後に残る余白に対し、各領域を左・上端、中央、右・下端のいずれかへ配置する。
//! PP表示とターン終了ボタンは右寄せ・縦中央、相手のライフは上寄せ、自分のライフと手札は下寄せとする。
//!
//! 基準座標xから画面座標x'への変換は次のとおり。y軸も同じ式を使う。
//!
//! ```text
//! x' = anchor_x + x * s
//! anchor_x = 0 | (width - 1920 * s) / 2 | (width - 1920 * s)
//! ```
//!
//! 16:9の画面では余白が0となり、どのアンカーでも同じ座標になる。

use image::RgbaImage;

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

/// 画面全体に適用するUIの拡大率。
pub fn scale(width: u32, height: u32) -> f32 {
    (width as f32 / REF_W).min(height as f32 / REF_H)
}

/// 基準座標の原点に加えるオフセット。指定したアンカーから求める。
fn offset(size: f32, reference: f32, s: f32, anchor: Anchor) -> f32 {
    let spare = size - reference * s;
    match anchor {
        Anchor::Start => 0.0,
        Anchor::Centre => spare / 2.0,
        Anchor::End => spare,
    }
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

    /// 画面サイズ `width × height` に対応する画素座標 `(x, y, w, h)` を返す。画面外の部分は切り詰める。
    pub fn pixel_rect(&self, width: u32, height: u32) -> (u32, u32, u32, u32) {
        let s = scale(width, height);
        let ox = offset(width as f32, REF_W, s, self.anchor_x);
        let oy = offset(height as f32, REF_H, s, self.anchor_y);
        let fx = |f: f32| (ox + f * REF_W * s).round().max(0.0) as u32;
        let fy = |f: f32| (oy + f * REF_H * s).round().max(0.0) as u32;
        let x0 = fx(self.x0).min(width);
        let x1 = fx(self.x1).min(width);
        let y0 = fy(self.y0).min(height);
        let y1 = fy(self.y1).min(height);
        (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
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

/// `frame` から `region` を切り出す。
pub fn crop(frame: &RgbaImage, region: &Region) -> RgbaImage {
    let (x, y, w, h) = region.pixel_rect(frame.width(), frame.height());
    image::imageops::crop_imm(frame, x, y, w, h).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_16_by_9_frame_ignores_the_anchors() {
        for (w, h) in [(1920, 1080), (2560, 1440), (3840, 2160)] {
            for (name, r) in REGIONS {
                for anchor in [Anchor::Start, Anchor::Centre, Anchor::End] {
                    let plain = Region {
                        anchor_x: Anchor::Start,
                        anchor_y: Anchor::Start,
                        ..*r
                    };
                    let moved = Region {
                        anchor_x: anchor,
                        anchor_y: anchor,
                        ..*r
                    };
                    assert_eq!(
                        plain.pixel_rect(w, h),
                        moved.pixel_rect(w, h),
                        "{name} at {w}x{h}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_4_by_3_frame_keeps_the_right_column_at_the_right_and_centres_it() {
        // 1600x1200：s = min(1600/1920, 1200/1080) = 0.8333。
        // 1920s = 1600、1080s = 900。
        // 右の列は右端からの距離を保ち、中央の帯に置かれる。
        let (x, y, _, _) = TURN.pixel_rect(1600, 1200);
        assert_eq!(
            x,
            (1600.0f32 - (1920.0 - 1630.0) * 5.0 / 6.0).round() as u32
        );
        let centre = (1200.0f32 - 900.0) / 2.0;
        assert_eq!(y, (centre + 370.0f32 / 1080.0 * 900.0).round() as u32);
    }

    #[test]
    fn the_life_shields_hang_from_the_top_and_the_bottom() {
        let (_, enemy_y, _, _) = ENEMY_LIFE.pixel_rect(1600, 1200);
        assert_eq!(enemy_y, (45.0f32 / 1080.0 * 900.0).round() as u32);
        let (_, my_y, _, my_h) = MY_LIFE.pixel_rect(1600, 1200);
        assert_eq!(
            my_y + my_h,
            1200 - ((1080 - 845) as f32 * 5.0 / 6.0).round() as u32
        );
        // 16:9の画面では、割合だけで測ったときと同じ箱になる
        assert_eq!(ENEMY_LIFE.pixel_rect(1920, 1080), (1090, 45, 85, 95));
        assert_eq!(MY_LIFE.pixel_rect(1920, 1080), (1125, 745, 90, 100));
    }
}
