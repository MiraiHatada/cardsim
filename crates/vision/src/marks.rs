//! 場面と覆いの目印の見本。
//!
//! 見本は `assets/recognition/marks.bin` に置き、実行ファイルに埋め込んで渡す。
//! 目印の名前・寸法・8ビットの輪郭の強さだけを保存する。輪郭の向きや元画像の色は保存しない。

use cardsim_cv::core::{magnitude, min_max_loc_f32};
use cardsim_cv::imgproc::{self, Derivative, Interpolation, match_template, rgb_to_gray, sobel};
use cardsim_cv::{Channels, Image8, Image8Buf, ImageF32};

use crate::layout::{PixelRect, Place, Region};

/// 見本ファイルのマジックナンバー。
const MAGIC: &[u8; 4] = b"CMRK";
/// 見本の形式の版。
const VERSION: u32 = 1;

/// 目印の種類。並びは見本のファイルの並びと同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkId {
    MyPp,
    EnemyPp,
    TurnButton,
    TurnBannerMe,
    TurnBannerEnemy,
    EvolveBand,
    SuperEvolveBand,
    BattleLog,
    Fuse,
    Mode,
    Dialog,
    DescCornerLeft,
    DescCornerRight,
    Mulligan,
    Result,
}

/// 目印の並び。見本のファイルはこの順に書く。
pub const MARK_IDS: [MarkId; 15] = [
    MarkId::MyPp,
    MarkId::EnemyPp,
    MarkId::TurnButton,
    MarkId::TurnBannerMe,
    MarkId::TurnBannerEnemy,
    MarkId::EvolveBand,
    MarkId::SuperEvolveBand,
    MarkId::BattleLog,
    MarkId::Fuse,
    MarkId::Mode,
    MarkId::Dialog,
    MarkId::DescCornerLeft,
    MarkId::DescCornerRight,
    MarkId::Mulligan,
    MarkId::Result,
];

impl MarkId {
    /// 見本のファイルに書く名前。
    pub fn name(self) -> &'static str {
        match self {
            MarkId::MyPp => "my_pp",
            MarkId::EnemyPp => "enemy_pp",
            MarkId::TurnButton => "turn",
            MarkId::TurnBannerMe => "turn_banner_me",
            MarkId::TurnBannerEnemy => "turn_banner_enemy",
            MarkId::EvolveBand => "evolve_band",
            MarkId::SuperEvolveBand => "super_evolve_band",
            MarkId::BattleLog => "battle_log",
            MarkId::Fuse => "fuse",
            MarkId::Mode => "mode",
            MarkId::Dialog => "dialog",
            MarkId::DescCornerLeft => "desc_corner_left",
            MarkId::DescCornerRight => "desc_corner_right",
            MarkId::Mulligan => "mulligan",
            MarkId::Result => "result",
        }
    }
}

/// 目印の見本。8ビットの輪郭の強さを行優先で並べる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkSample {
    pub width: u32,
    pub height: u32,
    pub edge: Vec<u8>,
}

impl MarkSample {
    /// 見本の画像。
    pub fn image(&self) -> Option<Image8<'_>> {
        Image8::gray(&self.edge, self.width as usize, self.height as usize)
    }
}

/// 目印の見本の集まり。並びは [`MARK_IDS`] と同じ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marks {
    samples: Vec<MarkSample>,
}

impl Marks {
    /// バイト列から見本を読み込む。形式が合わなければ理由を返す。
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = Reader { bytes, pos: 0 };
        if reader.take(4)? != MAGIC {
            return Err("bad magic".to_string());
        }
        let version = reader.u32()?;
        if version != VERSION {
            return Err(format!("bad version {version}, expected {VERSION}"));
        }
        let count = reader.u32()? as usize;
        if count != MARK_IDS.len() {
            return Err(format!(
                "bad mark count {count}, expected {}",
                MARK_IDS.len()
            ));
        }
        let mut samples = Vec::with_capacity(count);
        for (position, id) in MARK_IDS.iter().enumerate() {
            let name_len = reader.u8()? as usize;
            let name = std::str::from_utf8(reader.take(name_len)?)
                .map_err(|_| format!("the name of mark {position} is not UTF-8"))?;
            if id.name() != name {
                return Err(format!(
                    "mark {position} is '{name}', expected '{}'",
                    id.name()
                ));
            }
            let width = u32::from(reader.u16()?);
            let height = u32::from(reader.u16()?);
            if width == 0 || height == 0 {
                return Err(format!("mark '{name}' has a zero dimension"));
            }
            let len = (width as usize)
                .checked_mul(height as usize)
                .ok_or_else(|| format!("mark '{name}' is too large"))?;
            let edge = reader.take(len)?.to_vec();
            // 無地の見本は、どの画面とも一致したことになる。
            if edge.iter().all(|value| *value == edge[0]) {
                return Err(format!("mark '{name}' is uniform"));
            }
            samples.push(MarkSample {
                width,
                height,
                edge,
            });
        }
        if reader.pos != bytes.len() {
            return Err(format!(
                "{} extra byte(s) after the marks",
                bytes.len() - reader.pos
            ));
        }
        Ok(Self { samples })
    }

    /// ファイルの中身に書く。`from_bytes` で同じ値に戻る。
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(self.samples.len() as u32).to_le_bytes());
        for (id, sample) in MARK_IDS.iter().zip(&self.samples) {
            let name = id.name().as_bytes();
            out.push(name.len() as u8);
            out.extend_from_slice(name);
            out.extend_from_slice(&(sample.width as u16).to_le_bytes());
            out.extend_from_slice(&(sample.height as u16).to_le_bytes());
            out.extend_from_slice(&sample.edge);
        }
        out
    }

    /// 目印の見本。
    pub fn sample(&self, id: MarkId) -> &MarkSample {
        let index = MARK_IDS
            .iter()
            .position(|candidate| *candidate == id)
            .expect("every mark id is in MARK_IDS");
        &self.samples[index]
    }

    /// 見本の数。
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "the mark file is too long".to_string())?;
        if end > self.bytes.len() {
            return Err("the mark file is cut".to_string());
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes: [u8; 2] = self.take(2)?.try_into().expect("two bytes");
        Ok(u16::from_le_bytes(bytes))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes: [u8; 4] = self.take(4)?.try_into().expect("four bytes");
        Ok(u32::from_le_bytes(bytes))
    }
}

/// 目印のまわりを探す余白（1080pの画素）。画面の幅の1.5%。
pub const SEARCH_PAD_1080: f32 = 28.8;

/// RGBAの1枚から矩形を切り出し、RGBの絵にする。
pub(crate) fn crop_rgba_rgb(
    rgba: &[u8],
    width: u32,
    height: u32,
    rect: PixelRect,
) -> Option<Image8Buf> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    if rgba.len() != pixels.checked_mul(4)? || rect.x1 > width || rect.y1 > height {
        return None;
    }
    let crop_width = rect.width() as usize;
    let crop_height = rect.height() as usize;
    if crop_width == 0 || crop_height == 0 {
        return None;
    }
    let pixels = crop_width.checked_mul(crop_height)?;
    let mut rgb = vec![0u8; pixels.checked_mul(3)?];
    let row_len = crop_width.checked_mul(4)?;
    for (y, out_row) in rgb.chunks_exact_mut(crop_width * 3).enumerate() {
        let row = (rect.y0 as usize + y) * width as usize;
        let start = (row + rect.x0 as usize).checked_mul(4)?;
        let end = start.checked_add(row_len)?;
        let source = rgba.get(start..end)?;
        for (dst, pixel) in out_row
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(source.as_chunks::<4>().0)
        {
            dst[0] = pixel[0];
            dst[1] = pixel[1];
            dst[2] = pixel[2];
        }
    }
    Image8Buf::from_vec(rgb, crop_width, crop_height, Channels::Three)
}

/// 切り出したRGB画像をグレースケールに変換し、縮小してから輪郭の強さを求める。
pub fn edge_from_rgb_crop(
    rgb: Image8<'_>,
    out_width: usize,
    out_height: usize,
) -> Option<Image8Buf> {
    if rgb.channels() != Channels::Three {
        return None;
    }
    let gray = rgb_to_gray(rgb)?;
    let small = imgproc::resize(gray.view(), out_width, out_height, Interpolation::Area)?;
    let dx = sobel(small.view(), Derivative::X)?;
    let dy = sobel(small.view(), Derivative::Y)?;
    let dx = ImageF32::new(dx.data(), out_width, out_height)?;
    let dy = ImageF32::new(dy.data(), out_width, out_height)?;
    let mag = magnitude(dx, dy)?;
    let edge: Vec<u8> = mag
        .data()
        .iter()
        .map(|&value| value.clamp(0.0, 255.0) as u8)
        .collect();
    Image8Buf::from_vec(edge, out_width, out_height, Channels::One)
}

/// 見本の幅と1080pの基準矩形から、縮小後の探索画像の寸法を求める。
pub fn query_size(region: &Region, sample: &MarkSample) -> Option<(usize, usize)> {
    let (bx0, by0, bx1, by1) = region.box_1080();
    let base_width = bx1 - bx0;
    if base_width <= 0.0 || by1 - by0 <= 0.0 {
        return None;
    }
    let (ex0, ey0, ex1, ey1) = region
        .expanded_1080(SEARCH_PAD_1080, SEARCH_PAD_1080)
        .box_1080();
    let scale = sample.width as f32 / base_width;
    let out_width = ((ex1 - ex0) * scale).round().max(1.0) as usize;
    let out_height = ((ey1 - ey0) * scale).round().max(1.0) as usize;
    Some((out_width, out_height))
}

/// RGBA画像から目印の探索範囲を切り出し、輪郭の強さを求める。
pub fn edge_query_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    place: &Place,
    region: &Region,
    sample: &MarkSample,
) -> Option<Image8Buf> {
    let (out_width, out_height) = query_size(region, sample)?;
    let expanded = region.expanded_1080(SEARCH_PAD_1080, SEARCH_PAD_1080);
    let rect = place.rect(&expanded)?;
    if rect.width() < 1 || rect.height() < 1 {
        return None;
    }
    let rgb = crop_rgba_rgb(rgba, width, height, rect)?;
    edge_from_rgb_crop(rgb.view(), out_width, out_height)
}

/// 探索画像と見本の照合スコアの最大値を返す。
pub fn match_query(query: Image8<'_>, sample: &MarkSample) -> Option<f32> {
    let template = sample.image()?;
    if query.width() < template.width() || query.height() < template.height() {
        return None;
    }
    let scores = match_template(query, template)?;
    let loc = min_max_loc_f32(ImageF32::new(
        scores.data(),
        scores.width(),
        scores.height(),
    )?)?;
    let value = loc.max;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_marks() -> Marks {
        Marks {
            samples: MARK_IDS
                .iter()
                .enumerate()
                .map(|(index, _)| MarkSample {
                    width: 2,
                    height: 1,
                    edge: vec![index as u8 + 1, 0],
                })
                .collect(),
        }
    }

    /// 見本は書いて読むと同じ値に戻る。
    #[test]
    fn marks_round_trip_through_the_file_format() {
        let marks = sample_marks();
        let bytes = marks.to_bytes();
        assert_eq!(Marks::from_bytes(&bytes), Ok(marks));
    }

    /// 印・版・長さが違う見本と、無地の見本は誤り。
    #[test]
    fn a_broken_marks_file_is_an_error() {
        let bytes = sample_marks().to_bytes();
        assert!(
            Marks::from_bytes(b"nope")
                .unwrap_err()
                .contains("bad magic")
        );
        let mut wrong_version = bytes.clone();
        wrong_version[4] = 2;
        assert!(
            Marks::from_bytes(&wrong_version)
                .unwrap_err()
                .contains("bad version")
        );
        assert!(
            Marks::from_bytes(&bytes[..bytes.len() - 1])
                .unwrap_err()
                .contains("cut")
        );
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(Marks::from_bytes(&extra).unwrap_err().contains("extra"));
        let mut uniform = sample_marks();
        uniform.samples[0].edge = vec![7, 7];
        assert!(
            Marks::from_bytes(&uniform.to_bytes())
                .unwrap_err()
                .contains("uniform")
        );
    }

    const WIDTH: u32 = 1920;
    const HEIGHT: u32 = 1080;

    /// 縞を描いた1920×1080の画素を作る。`dx`・`dy` だけ縞をずらす。
    fn striped(dx: i32, dy: i32) -> Vec<u8> {
        let mut rgba = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
        for y in 0..HEIGHT as i32 {
            for x in 0..WIDTH as i32 {
                let (sx, sy) = (x - dx, y - dy);
                let light = sx >= 0 && sy >= 0 && (sx / 10 + sy / 10) % 2 == 0;
                let value = if light { 240 } else { 20 };
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        rgba
    }

    /// 幅192・高さ120の領域。
    fn region() -> Region {
        Region::anchored(
            300,
            300,
            492,
            420,
            crate::layout::Anchor::Start,
            crate::layout::Anchor::Start,
        )
    }

    /// 縞の絵の領域から、余白の無い見本を作る。
    fn striped_sample() -> MarkSample {
        let place = Place::new(WIDTH, HEIGHT);
        let rect = place.rect(&region()).expect("the rect");
        let rgb = crop_rgba_rgb(&striped(0, 0), WIDTH, HEIGHT, rect).expect("the crop");
        let edge = edge_from_rgb_crop(rgb.view(), 160, 100).expect("the sample edge");
        MarkSample {
            width: 160,
            height: 100,
            edge: edge.data().to_vec(),
        }
    }

    /// 指定した領域の周囲も含めて切り出し、見本との照合スコアを返す。
    fn score(rgba: &[u8], sample: &MarkSample) -> Option<f32> {
        let place = Place::new(WIDTH, HEIGHT);
        let query = edge_query_rgba(rgba, WIDTH, HEIGHT, &place, &region(), sample)?;
        match_query(query.view(), sample)
    }

    /// 見本と同じ模様のスコアは高く、無地の画像のスコアは低い。
    #[test]
    fn a_matching_picture_scores_higher_than_a_uniform_one() {
        let sample = striped_sample();
        let same = score(&striped(0, 0), &sample).expect("the score");
        assert!(same > 0.9, "{same}");
        let flat = vec![30u8; (WIDTH * HEIGHT * 4) as usize];
        let other = score(&flat, &sample).unwrap_or(-1.0);
        assert!(other < 0.5, "{other}");
    }

    /// 目印が探索範囲の余白内でずれても照合できる。
    #[test]
    fn a_mark_shifted_within_the_search_pad_still_matches() {
        // 1.5%は28.8画素なので、横と縦に6画素のずれは探す範囲に入る。
        let shifted = score(&striped(6, 6), &striped_sample()).expect("the score");
        assert!(shifted > 0.9, "{shifted}");
    }
}
