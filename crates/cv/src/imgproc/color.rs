// OpenCV 4.14.0の `modules/imgproc/src/color_rgb.simd.hpp`・`color_hsv.simd.hpp`・
// `color.simd_helpers.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// 元のファイルの表示：
// This file is part of OpenCV project.
// It is subject to the license terms in the LICENSE file found in the top-level directory
// of this distribution and at http://opencv.org/license.html
//! RGBから灰色とHSVへの変換（OpenCVの `cvtColor`）。
//!
//! 入力は3チャンネル（RGBの並び）の8ビットの画素。長さが `width * height * 3` でないか0なら `None`。

/// 灰色への変換のシフト（`gray_shift`）と、BT.601の係数を15ビットで表したもの。
const GRAY_SHIFT: i32 = 15;
const R2Y: i32 = 9798;
const G2Y: i32 = 19235;
const B2Y: i32 = 3735;

/// HSVへの変換のシフト（`hsv_shift`）と、Hの値域の幅（`COLOR_RGB2HSV` の180）。
const HSV_SHIFT: i32 = 12;
const H_RANGE: i32 = 180;

/// RGB（8ビット、行優先）を、OpenCVの `cvtColor`（`COLOR_RGB2GRAY` の `RGB2Gray<uchar>`）と同じ
/// 15ビットの係数で `u8` の灰色にする。目の読み手向け。
///
/// 係数はBT.601の0.299・0.587・0.114を15ビットで表したもの（R=9798・G=19235・B=3735）。
pub fn rgb_to_gray8(rgb: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let pixels = width.checked_mul(height)?;
    if pixels == 0 || rgb.len() != pixels.checked_mul(3)? {
        return None;
    }
    let mut out = Vec::with_capacity(pixels);
    for pixel in rgb.as_chunks::<3>().0 {
        let value = i32::from(pixel[0]) * R2Y
            + i32::from(pixel[1]) * G2Y
            + i32::from(pixel[2]) * B2Y
            + (1 << (GRAY_SHIFT - 1));
        out.push((value >> GRAY_SHIFT) as u8);
    }
    Some(out)
}

/// RGB（8ビット、行優先）を、OpenCVの `cvtColor`（`COLOR_RGB2HSV`）と同じ手順でHSVにする。
///
/// Hは0以上180未満（`_FULL` ではない）、SとVは0〜255。画素はH・S・Vの順に並べる。
pub fn rgb_to_hsv8(rgb: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let pixels = width.checked_mul(height)?;
    if pixels == 0 || rgb.len() != pixels.checked_mul(3)? {
        return None;
    }
    let sdiv = sdiv_table();
    let hdiv = hdiv_table();
    let rounding = 1 << (HSV_SHIFT - 1);
    let mut out = Vec::with_capacity(pixels * 3);
    for pixel in rgb.as_chunks::<3>().0 {
        let (r, g, b) = (
            i32::from(pixel[0]),
            i32::from(pixel[1]),
            i32::from(pixel[2]),
        );
        let v = r.max(g).max(b);
        let diff = v - r.min(g).min(b);
        let s = (diff * sdiv[v as usize] + rounding) >> HSV_SHIFT;
        let mut h = if v == r {
            g - b
        } else if v == g {
            b - r + 2 * diff
        } else {
            r - g + 4 * diff
        };
        h = (h * hdiv[diff as usize] + rounding) >> HSV_SHIFT;
        if h < 0 {
            h += H_RANGE;
        }
        out.extend_from_slice(&[h as u8, s as u8, v as u8]);
    }
    Some(out)
}

/// `sdiv_table[i]` = `round((255 << 12) / i)`。OpenCVは最初の呼び出しで表を作る。
fn sdiv_table() -> [i32; 256] {
    let mut table = [0; 256];
    for i in 1..256u32 {
        table[i as usize] = (f64::from(255 << HSV_SHIFT) / f64::from(i)).round_ties_even() as i32;
    }
    table
}

/// `hdiv_table[i]` = `round((180 << 12) / (6 * i))`。
fn hdiv_table() -> [i32; 256] {
    let mut table = [0; 256];
    for i in 1..256u32 {
        table[i as usize] =
            (f64::from(H_RANGE << HSV_SHIFT) / (6.0 * f64::from(i))).round_ties_even() as i32;
    }
    table
}

/// RGB（8ビット、行優先）を14ビットの係数で灰色にし、`f32` で返す。
/// SIFTの入力（[`GrayImage::new_f32`](super::GrayImage::new_f32)）に使う。
///
/// 係数はBT.601の0.299・0.587・0.114を14ビットで表したもの（R=4899・G=9617・B=1868）。
/// `cvtColor` の `COLOR_RGB2GRAY` に当たるが、OpenCVの8ビットの経路は15ビットの係数（[`rgb_to_gray8`]）なので、値が1違う画素がある。
pub fn gray_from_rgb8(rgb: &[u8], width: usize, height: usize) -> Option<Vec<f32>> {
    let pixels = width.checked_mul(height)?;
    if pixels == 0 || rgb.len() != pixels.checked_mul(3)? {
        return None;
    }
    let mut out = Vec::with_capacity(pixels);
    for pixel in rgb.as_chunks::<3>().0 {
        let value = i32::from(pixel[0]) * 4899
            + i32::from(pixel[1]) * 9617
            + i32::from(pixel[2]) * 1868
            + (1 << 13);
        out.push(f32::from((value >> 14) as u8));
    }
    Some(out)
}
