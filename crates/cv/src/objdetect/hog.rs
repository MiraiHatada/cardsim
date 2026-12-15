// OpenCV 4.14.0の `modules/objdetect/src/hog.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// 元の著作権の表示：
//
// /*M///////////////////////////////////////////////////////////////////////////////////////
//
//  IMPORTANT: READ BEFORE DOWNLOADING, COPYING, INSTALLING OR USING.
//
//  By downloading, copying, installing or using the software you agree to this license.
//  If you do not agree to this license, do not download, install,
//  copy or use the software.
//
//
//                           License Agreement
//                For Open Source Computer Vision Library
//
// Copyright (C) 2000-2008, Intel Corporation, all rights reserved.
// Copyright (C) 2009, Willow Garage Inc., all rights reserved.
// Third party copyrights are property of their respective owners.
//
// Redistribution and use in source and binary forms, with or without modification,
// are permitted provided that the following conditions are met:
//
//   * Redistribution's of source code must retain the above copyright notice,
//     this list of conditions and the following disclaimer.
//
//   * Redistribution's in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * The name of the copyright holders may not be used to endorse or promote products
//     derived from this software without specific prior written permission.
//
// This software is provided by the copyright holders and contributors "as is" and
// any express or implied warranties, including, but not limited to, the implied
// warranties of merchantability and fitness for a particular purpose are disclaimed.
// In no event shall the Intel Corporation or contributors be liable for any direct,
// indirect, incidental, special, exemplary, or consequential damages
// (including, but not limited to, procurement of substitute goods or services;
// loss of use, data, or profits; or business interruption) however caused
// and on any theory of liability, whether in contract, strict liability,
// or tort (including negligence or otherwise) arising in any way out of
// the use of this software, even if advised of the possibility of such damage.
//
//M*/
//! HOG（勾配方向ヒストグラム）の記述子を計算する。
//!
//! OpenCV 4.14.0のスカラー経路に処理の順と定数を合わせる。
//! 窓・ブロック・セルの寸法、ブロックの移動間隔、方向ビンの数を設定できる。
//! 微分幅は1で、ガウス重みの標準偏差はブロックの幅と高さの和の8分の1。
//! 正規化には `L2Hys`（閾値0.2）を使い、ガンマ補正とパディングは行わない。
//! 勾配方向は符号なし（180度周期）。窓の移動間隔はセルの寸法。

use crate::simd::Simd;
use crate::{Channels, Image8};

/// HOGの設定。寸法はすべて画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// 窓の幅と高さ。
    pub window: (usize, usize),
    /// ブロックの幅と高さ。
    pub block: (usize, usize),
    /// ブロックの横と縦の移動間隔。
    pub block_stride: (usize, usize),
    /// セルの幅と高さ。
    pub cell: (usize, usize),
    /// 0度以上180度未満の範囲を等分する方向ビンの数。
    pub bins: usize,
}

/// 8ビットの1チャンネル画像から窓ごとの記述子を計算し、左から右、上から下の順に並べて返す。
///
/// 窓はセルの寸法ずつずらす（OpenCVで `winStride` を省略した場合と同じ）。
/// ブロックをセルで分割できない設定や、窓の端にブロックが揃わない設定は `None` を返す。
/// 窓より小さい画像も `None` を返す。
pub fn compute(image: Image8<'_>, config: Config) -> Option<Vec<f32>> {
    compute_path(image, config, Simd::available())
}

/// 経路を指定して記述子を計算する。
pub(crate) fn compute_path(image: Image8<'_>, config: Config, path: Simd) -> Option<Vec<f32>> {
    compute_inner(image, config, path)
}

fn compute_inner(image: Image8<'_>, config: Config, path: Simd) -> Option<Vec<f32>> {
    if image.channels() != Channels::One {
        return None;
    }
    let layout = Layout::new(image.width(), image.height(), config)?;
    let pixels = image.width().checked_mul(image.height())?;
    crate::checked_allocation::<f32>(pixels.checked_mul(2)?)?;
    crate::checked_allocation::<u8>(pixels.checked_mul(2)?)?;
    crate::checked_allocation::<f32>(image.width())?;
    let gradients = gradients(
        image.data(),
        image.width(),
        image.height(),
        config.bins,
        path,
    );
    let weights = pixel_weights(config.block);
    let pixels = pixel_data(config, image.width(), &weights);
    let block_histogram = layout.block_histogram;

    let mut descriptors = vec![0.0f32; layout.descriptors];
    let mut cache = BlockCache::new(&layout)?;
    for window_y in 0..layout.windows.1 {
        for window_x in 0..layout.windows.0 {
            let left = window_x * layout.window_stride.0;
            let top = window_y * layout.window_stride.1;
            let window_offset = (window_y * layout.windows.0 + window_x)
                * layout.blocks_in_window
                * block_histogram;
            for block_x in 0..layout.blocks.0 {
                for block_y in 0..layout.blocks.1 {
                    let x = left + block_x * layout.block_stride.0;
                    let y = top + block_y * layout.block_stride.1;
                    let slot = cache.slot(x, y);
                    if !cache.is_computed(slot) {
                        let block = cache.histogram_mut(slot);
                        block_histogram_into(
                            &gradients,
                            image.width(),
                            &pixels,
                            (x, y),
                            block,
                            path,
                        );
                        cache.mark_computed(slot);
                    }
                    let source = cache.histogram(slot);
                    let offset =
                        window_offset + (block_x * layout.blocks.1 + block_y) * block_histogram;
                    descriptors[offset..offset + block_histogram].copy_from_slice(source);
                }
            }
        }
    }
    Some(descriptors)
}

/// 窓・ブロック・セルの寸法と移動間隔が適合する配置。
struct Layout {
    width: usize,
    window: (usize, usize),
    window_stride: (usize, usize),
    block: (usize, usize),
    block_stride: (usize, usize),
    blocks: (usize, usize),
    windows: (usize, usize),
    block_histogram: usize,
    blocks_in_window: usize,
    descriptors: usize,
}

impl Layout {
    fn new(width: usize, height: usize, config: Config) -> Option<Self> {
        let (window_width, window_height) = config.window;
        let (block_width, block_height) = config.block;
        let (stride_width, stride_height) = config.block_stride;
        let (cell_width, cell_height) = config.cell;
        let bins = config.bins;
        if width == 0
            || height == 0
            || window_width == 0
            || window_height == 0
            || block_width == 0
            || block_height == 0
            || stride_width == 0
            || stride_height == 0
            || cell_width == 0
            || cell_height == 0
            || bins == 0
            || bins > 255
        {
            return None;
        }
        if block_width > window_width
            || block_height > window_height
            || width < window_width
            || height < window_height
            || !block_width.is_multiple_of(cell_width)
            || !block_height.is_multiple_of(cell_height)
            || !(window_width - block_width).is_multiple_of(stride_width)
            || !(window_height - block_height).is_multiple_of(stride_height)
        {
            return None;
        }
        let cells = (block_width / cell_width, block_height / cell_height);
        let blocks = (
            (window_width - block_width) / stride_width + 1,
            (window_height - block_height) / stride_height + 1,
        );
        let windows = (
            (width - window_width) / cell_width + 1,
            (height - window_height) / cell_height + 1,
        );
        let block_histogram = cells.0.checked_mul(cells.1)?.checked_mul(bins)?;
        let blocks_in_window = blocks.0.checked_mul(blocks.1)?;
        let descriptors = windows
            .0
            .checked_mul(windows.1)?
            .checked_mul(blocks_in_window)?
            .checked_mul(block_histogram)?;
        crate::checked_allocation::<f32>(descriptors)?;
        crate::checked_allocation::<f32>(block_width.checked_mul(block_height)?)?;
        Some(Self {
            width,
            window: config.window,
            window_stride: config.cell,
            block: config.block,
            block_stride: config.block_stride,
            blocks,
            windows,
            block_histogram,
            blocks_in_window,
            descriptors,
        })
    }
}

/// 画像全体の勾配を隣接する方向ビンへ配分した結果。
/// OpenCVの `grad` と `qangle` と同じく、画素ごとに `[first, second]` と `[first_bin, second_bin]` の順で並べる。
struct Gradients {
    /// 補間の始点に加える値（`magnitude * (1 - fraction)`）と終点に加える値（`magnitude * fraction`）。
    values: Vec<f32>,
    /// 始点のビンと終点のビン。
    bins: Vec<u8>,
}

impl Gradients {
    fn new(pixels: usize) -> Self {
        Self {
            values: vec![0.0; pixels * 2],
            bins: vec![0; pixels * 2],
        }
    }
}

/// 画像全体の勾配を求め、方向ビンに配分する（OpenCVの `computeGradient`）。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn gradients(data: &[u8], width: usize, height: usize, bins: usize, path: Simd) -> Gradients {
    let xmap = reflect_map(width);
    let ymap = reflect_map(height);
    let angle_scale = (bins as f64 / std::f64::consts::PI) as f32;
    let mut out = Gradients::new(width * height);
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        for y in 0..height {
            let row = &data[ymap[y + 1] * width..ymap[y + 1] * width + width];
            let previous = &data[ymap[y] * width..ymap[y] * width + width];
            let next = &data[ymap[y + 2] * width..ymap[y + 2] * width + width];
            let values = &mut out.values[y * width * 2..(y + 1) * width * 2];
            let angles = &mut out.bins[y * width * 2..(y + 1) * width * 2];
            // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
            unsafe {
                gradient_row_avx2(
                    row,
                    previous,
                    next,
                    &xmap,
                    values,
                    angles,
                    bins,
                    angle_scale,
                );
            }
        }
        return out;
    }
    let mut dx = vec![0.0f32; width];
    let mut dy = vec![0.0f32; width];
    for y in 0..height {
        let row = &data[ymap[y + 1] * width..ymap[y + 1] * width + width];
        let previous = &data[ymap[y] * width..ymap[y] * width + width];
        let next = &data[ymap[y + 2] * width..ymap[y + 2] * width + width];
        for x in 0..width {
            let left = xmap[x];
            let right = xmap[x + 2];
            let center = xmap[x + 1];
            dx[x] = f32::from(row[right]) - f32::from(row[left]);
            dy[x] = f32::from(next[center]) - f32::from(previous[center]);
        }
        let values = &mut out.values[y * width * 2..(y + 1) * width * 2];
        let angles = &mut out.bins[y * width * 2..(y + 1) * width * 2];
        gradient_row_scalar(&dx, &dy, values, angles, bins, angle_scale);
    }
    out
}

fn gradient_pixel_scalar(
    dx: f32,
    dy: f32,
    values: &mut [f32],
    angles: &mut [u8],
    x: usize,
    bins: i32,
    angle_scale: f32,
) {
    let magnitude = (dx * dx + dy * dy).sqrt();
    let radians = atan_degrees(dy, dx) * (std::f64::consts::PI / 180.0) as f32;
    let angle = radians * angle_scale - 0.5;
    let mut first_bin = angle.floor() as i32;
    let fraction = angle - first_bin as f32;
    if first_bin < 0 {
        first_bin += bins;
    } else if first_bin >= bins {
        first_bin -= bins;
    }
    let mut second_bin = first_bin + 1;
    if second_bin >= bins {
        second_bin = 0;
    }
    values[x * 2] = magnitude * (1.0 - fraction);
    values[x * 2 + 1] = magnitude * fraction;
    angles[x * 2] = first_bin as u8;
    angles[x * 2 + 1] = second_bin as u8;
}

fn gradient_row_scalar(
    dx: &[f32],
    dy: &[f32],
    values: &mut [f32],
    angles: &mut [u8],
    bins: usize,
    angle_scale: f32,
) {
    let bins = bins as i32;
    for x in 0..dx.len() {
        gradient_pixel_scalar(dx[x], dy[x], values, angles, x, bins, angle_scale);
    }
}

/// 勾配の大きさと方向ビンへの配分をAVX2で8画素ずつ求める（`cartToPolar32f` と `computeGradient`）。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
#[expect(
    unsafe_code,
    reason = "AVX2とFMAの組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn gradient_row_avx2(
    row: &[u8],
    previous: &[u8],
    next: &[u8],
    xmap: &[usize],
    values: &mut [f32],
    angles: &mut [u8],
    bins: usize,
    angle_scale: f32,
) {
    use std::arch::x86_64::{
        _CMP_GE_OQ, _CMP_LT_OQ, _mm_loadl_epi64, _mm_packs_epi32, _mm_packus_epi16,
        _mm_storeu_si128, _mm_unpacklo_epi8, _mm256_add_epi32, _mm256_add_ps, _mm256_and_si256,
        _mm256_andnot_si256, _mm256_blendv_ps, _mm256_castps_si256, _mm256_castsi256_ps,
        _mm256_castsi256_si128, _mm256_cmp_ps, _mm256_cmpgt_epi32, _mm256_cvtepi32_ps,
        _mm256_cvtepu8_epi32, _mm256_cvtps_epi32, _mm256_div_ps, _mm256_extracti128_si256,
        _mm256_floor_ps, _mm256_fmadd_ps, _mm256_max_ps, _mm256_min_ps, _mm256_mul_ps,
        _mm256_permute2f128_ps, _mm256_set1_epi32, _mm256_set1_ps, _mm256_setzero_ps,
        _mm256_sqrt_ps, _mm256_storeu_ps, _mm256_sub_epi32, _mm256_sub_ps, _mm256_unpackhi_ps,
        _mm256_unpacklo_ps,
    };
    let width = row.len();
    let bins_i = bins as i32;
    if width < 3 {
        for x in 0..width {
            let dx = f32::from(row[xmap[x + 2]]) - f32::from(row[xmap[x]]);
            let dy = f32::from(next[xmap[x + 1]]) - f32::from(previous[xmap[x + 1]]);
            gradient_pixel_scalar(dx, dy, values, angles, x, bins_i, angle_scale);
        }
        return;
    }
    {
        let dx = f32::from(row[xmap[2]]) - f32::from(row[xmap[0]]);
        let dy = f32::from(next[xmap[1]]) - f32::from(previous[xmap[1]]);
        gradient_pixel_scalar(dx, dy, values, angles, 0, bins_i, angle_scale);
    }
    let eps = f64::EPSILON as f32;
    let p1 = _mm256_set1_ps(ATAN2_P1);
    let p3 = _mm256_set1_ps(ATAN2_P3);
    let p5 = _mm256_set1_ps(ATAN2_P5);
    let p7 = _mm256_set1_ps(ATAN2_P7);
    let eps = _mm256_set1_ps(eps);
    let zero = _mm256_setzero_ps();
    let abs_mask = _mm256_set1_epi32(0x7fff_ffff);
    let ninety = _mm256_set1_ps(90.0);
    let one_eighty = _mm256_set1_ps(180.0);
    let three_sixty = _mm256_set1_ps(360.0);
    let pi_over_180 = _mm256_set1_ps((std::f64::consts::PI / 180.0) as f32);
    let scale = _mm256_set1_ps(angle_scale);
    let half = _mm256_set1_ps(0.5);
    let one = _mm256_set1_ps(1.0);
    let bins_i_vector = _mm256_set1_epi32(bins_i);
    let bins_minus_one = _mm256_set1_epi32(bins_i - 1);
    let one_i = _mm256_set1_epi32(1);
    let zero_i = _mm256_set1_epi32(0);
    let mut x = 1;
    while x + 8 < width {
        // SAFETY: `x + 8 <= width - 1` なので、左右の画素と上下の画素、出力8画素分はどれも範囲内。
        unsafe {
            let left_bytes = _mm256_cvtepu8_epi32(_mm_loadl_epi64(row.as_ptr().add(x - 1).cast()));
            let right_bytes = _mm256_cvtepu8_epi32(_mm_loadl_epi64(row.as_ptr().add(x + 1).cast()));
            let vx = _mm256_cvtepi32_ps(_mm256_sub_epi32(right_bytes, left_bytes));
            let top_bytes = _mm256_cvtepu8_epi32(_mm_loadl_epi64(next.as_ptr().add(x).cast()));
            let bottom_bytes =
                _mm256_cvtepu8_epi32(_mm_loadl_epi64(previous.as_ptr().add(x).cast()));
            let vy = _mm256_cvtepi32_ps(_mm256_sub_epi32(top_bytes, bottom_bytes));
            let yy = _mm256_mul_ps(vy, vy);
            let magnitude = _mm256_sqrt_ps(_mm256_fmadd_ps(vx, vx, yy));
            let ax = _mm256_castsi256_ps(_mm256_and_si256(_mm256_castps_si256(vx), abs_mask));
            let ay = _mm256_castsi256_ps(_mm256_and_si256(_mm256_castps_si256(vy), abs_mask));
            let c = _mm256_div_ps(
                _mm256_min_ps(ax, ay),
                _mm256_add_ps(_mm256_max_ps(ax, ay), eps),
            );
            let cc = _mm256_mul_ps(c, c);
            let polynomial =
                _mm256_fmadd_ps(_mm256_fmadd_ps(_mm256_fmadd_ps(cc, p7, p5), cc, p3), cc, p1);
            let a = _mm256_mul_ps(polynomial, c);
            let ge = _mm256_cmp_ps(ax, ay, _CMP_GE_OQ);
            let a = _mm256_blendv_ps(_mm256_sub_ps(ninety, a), a, ge);
            let negative_x = _mm256_cmp_ps(vx, zero, _CMP_LT_OQ);
            let a = _mm256_blendv_ps(a, _mm256_sub_ps(one_eighty, a), negative_x);
            let negative_y = _mm256_cmp_ps(vy, zero, _CMP_LT_OQ);
            let a = _mm256_blendv_ps(a, _mm256_sub_ps(three_sixty, a), negative_y);
            let radians = _mm256_mul_ps(a, pi_over_180);
            let angle = _mm256_sub_ps(_mm256_mul_ps(radians, scale), half);
            let floor = _mm256_floor_ps(angle);
            let fraction = _mm256_sub_ps(angle, floor);
            let first = _mm256_mul_ps(magnitude, _mm256_sub_ps(one, fraction));
            let second = _mm256_mul_ps(magnitude, fraction);
            let low = _mm256_unpacklo_ps(first, second);
            let high = _mm256_unpackhi_ps(first, second);
            let out0 = _mm256_permute2f128_ps(low, high, 0x20);
            let out1 = _mm256_permute2f128_ps(low, high, 0x31);
            _mm256_storeu_ps(values.as_mut_ptr().add(x * 2), out0);
            _mm256_storeu_ps(values.as_mut_ptr().add(x * 2 + 8), out1);

            let mut first_bin = _mm256_cvtps_epi32(floor);
            let negative = _mm256_cmpgt_epi32(zero_i, first_bin);
            first_bin = _mm256_add_epi32(first_bin, _mm256_and_si256(negative, bins_i_vector));
            let too_large = _mm256_cmpgt_epi32(first_bin, bins_minus_one);
            first_bin = _mm256_sub_epi32(first_bin, _mm256_and_si256(too_large, bins_i_vector));
            let mut second_bin = _mm256_add_epi32(first_bin, one_i);
            let second_large = _mm256_cmpgt_epi32(second_bin, bins_minus_one);
            second_bin = _mm256_andnot_si256(second_large, second_bin);
            let first16 = _mm_packs_epi32(
                _mm256_castsi256_si128(first_bin),
                _mm256_extracti128_si256(first_bin, 1),
            );
            let second16 = _mm_packs_epi32(
                _mm256_castsi256_si128(second_bin),
                _mm256_extracti128_si256(second_bin, 1),
            );
            let first8 = _mm_packus_epi16(first16, first16);
            let second8 = _mm_packus_epi16(second16, second16);
            let interleaved = _mm_unpacklo_epi8(first8, second8);
            _mm_storeu_si128(angles.as_mut_ptr().add(x * 2).cast(), interleaved);
        }
        x += 8;
    }
    while x < width - 1 {
        let dx = f32::from(row[x + 1]) - f32::from(row[x - 1]);
        let dy = f32::from(next[x]) - f32::from(previous[x]);
        gradient_pixel_scalar(dx, dy, values, angles, x, bins_i, angle_scale);
        x += 1;
    }
    let last = width - 1;
    let dx = f32::from(row[xmap[last + 2]]) - f32::from(row[xmap[last]]);
    let dy = f32::from(next[xmap[last + 1]]) - f32::from(previous[xmap[last + 1]]);
    gradient_pixel_scalar(dx, dy, values, angles, last, bins_i, angle_scale);
}

/// 画像外の添字を端の画素を繰り返さずに折り返す（`BORDER_REFLECT_101`、`gfedcb|abcdefgh|gfedcba`）。
/// `-1..=length` の各添字を変換した結果を順に返す。
fn reflect_map(length: usize) -> Vec<usize> {
    (0..length + 2)
        .map(|index| reflect101(index as isize - 1, length))
        .collect()
}

fn reflect101(index: isize, length: usize) -> usize {
    if length <= 1 {
        return 0;
    }
    let length = length as isize;
    let period = 2 * (length - 1);
    let mut index = index % period;
    if index < 0 {
        index += period;
    }
    if index >= length {
        index = period - index;
    }
    index as usize
}

/// `atan2(y, x)` の近似値を0〜360度で返す。
/// 多項式の係数と演算順はOpenCVの `atan_f32` に合わせる。
fn atan_degrees(y: f32, x: f32) -> f32 {
    let ax = x.abs();
    let ay = y.abs();
    let epsilon = f64::EPSILON as f32;
    let c = if ax >= ay {
        ay / (ax + epsilon)
    } else {
        ax / (ay + epsilon)
    };
    let c2 = c * c;
    let polynomial = (((ATAN2_P7 * c2 + ATAN2_P5) * c2 + ATAN2_P3) * c2 + ATAN2_P1) * c;
    let mut angle = if ax >= ay {
        polynomial
    } else {
        90.0 - polynomial
    };
    if x < 0.0 {
        angle = 180.0 - angle;
    }
    if y < 0.0 {
        angle = 360.0 - angle;
    }
    angle
}

// OpenCVの `mathfuncs_core.simd.hpp` の係数を度に換算する。
// 係数のリテラルは元の値と同じ `f32` に丸められる最短の表記。
const ATAN2_P1: f32 = 0.999_787_87 * (180.0 / std::f64::consts::PI) as f32;
const ATAN2_P3: f32 = -0.325_808_4 * (180.0 / std::f64::consts::PI) as f32;
const ATAN2_P5: f32 = 0.155_578_66 * (180.0 / std::f64::consts::PI) as f32;
const ATAN2_P7: f32 = -0.044_326_555 * (180.0 / std::f64::consts::PI) as f32;

/// ブロック内の画素ごとのガウス重み（`HOGCache::init` の `weights`）。
fn pixel_weights(block: (usize, usize)) -> Vec<f32> {
    let sigma = (block.0 + block.1) as f64 / 8.0;
    let sigma = sigma as f32;
    let scale = 1.0 / (sigma * sigma * 2.0);
    let half_width = block.0 as f32 * 0.5;
    let half_height = block.1 as f32 * 0.5;
    let mut weights = Vec::with_capacity(block.0 * block.1);
    for row in 0..block.1 {
        let dy = row as f32 - half_height;
        let dy = dy * dy;
        for column in 0..block.0 {
            let dx = column as f32 - half_width;
            let dx = dx * dx;
            weights.push((-(dy + dx) * scale).exp());
        }
    }
    weights
}

/// 画素の勾配を配分するセルと重み（OpenCVの `PixData`）。
#[derive(Clone, Copy, Debug)]
struct PixelData {
    hist_offset: [usize; 4],
    hist_weight: [f32; 4],
    gradient_offset: usize,
    weight: f32,
}

/// 画素の寄与はブロック内のセルにだけ加える。
/// OpenCVと同じく、加算先のセル数（1・2・4）で画素を分ける。
struct PixelLayout {
    one: Vec<PixelData>,
    two: Vec<PixelData>,
    four: Vec<PixelData>,
}

fn pixel_data(config: Config, width: usize, weights: &[f32]) -> PixelLayout {
    let (block_width, block_height) = config.block;
    let (cell_width, cell_height) = config.cell;
    let cells = (block_width / cell_width, block_height / cell_height);
    let bins = config.bins;
    let mut one = Vec::new();
    let mut two = Vec::new();
    let mut four = Vec::new();
    for column in 0..block_width {
        for row in 0..block_height {
            let mut cell_x = (column as f32 + 0.5) / cell_width as f32 - 0.5;
            let mut cell_y = (row as f32 + 0.5) / cell_height as f32 - 0.5;
            let cell_x0 = cell_x.floor() as i32;
            let cell_y0 = cell_y.floor() as i32;
            let mut cell_x1 = cell_x0 + 1;
            let mut cell_y1 = cell_y0 + 1;
            cell_x -= cell_x0 as f32;
            cell_y -= cell_y0 as f32;
            let x0 = (0..cells.0 as i32).contains(&cell_x0);
            let x1 = (0..cells.0 as i32).contains(&cell_x1);
            let y0 = (0..cells.1 as i32).contains(&cell_y0);
            let y1 = (0..cells.1 as i32).contains(&cell_y1);
            let hist = |x: i32, y: i32| ((x as usize) * cells.1 + y as usize) * bins;
            let gradient_offset = row * width + column;
            let weight = weights[row * block_width + column];
            let mut data = PixelData {
                hist_offset: [0; 4],
                hist_weight: [0.0; 4],
                gradient_offset,
                weight,
            };
            if x0 && x1 {
                if y0 && y1 {
                    data.hist_offset = [
                        hist(cell_x0, cell_y0),
                        hist(cell_x1, cell_y0),
                        hist(cell_x0, cell_y1),
                        hist(cell_x1, cell_y1),
                    ];
                    data.hist_weight = [
                        (1.0 - cell_x) * (1.0 - cell_y),
                        cell_x * (1.0 - cell_y),
                        (1.0 - cell_x) * cell_y,
                        cell_x * cell_y,
                    ];
                    four.push(data);
                } else {
                    if y0 {
                        cell_y1 = cell_y0;
                        cell_y = 1.0 - cell_y;
                    }
                    data.hist_offset = [hist(cell_x0, cell_y1), hist(cell_x1, cell_y1), 0, 0];
                    data.hist_weight = [(1.0 - cell_x) * cell_y, cell_x * cell_y, 0.0, 0.0];
                    two.push(data);
                }
            } else {
                if x0 {
                    cell_x1 = cell_x0;
                    cell_x = 1.0 - cell_x;
                }
                if y0 && y1 {
                    data.hist_offset = [hist(cell_x1, cell_y0), hist(cell_x1, cell_y1), 0, 0];
                    data.hist_weight = [cell_x * (1.0 - cell_y), cell_x * cell_y, 0.0, 0.0];
                    two.push(data);
                } else {
                    if y0 {
                        cell_y1 = cell_y0;
                        cell_y = 1.0 - cell_y;
                    }
                    data.hist_offset = [hist(cell_x1, cell_y1), 0, 0, 0];
                    data.hist_weight = [cell_x * cell_y, 0.0, 0.0, 0.0];
                    one.push(data);
                }
            }
        }
    }
    PixelLayout { one, two, four }
}

/// 画素の寄与をセルのヒストグラムに加える。
///
/// OpenCVの `HOGCache::getBlock` と同じく、両方の加算を済ませてから先のビン、後のビンの順に書き込む。
/// 方向ビンが1個しかないときは両方の書き込み先が同じなので、後のビンに加えた分だけが残る。
#[expect(
    unsafe_code,
    reason = "画素ごとの加算先がセルの範囲内であることを `pixel_data` が保証しているため、境界の検査を省く"
)]
unsafe fn accumulate_pixel_scalar(
    values: *const f32,
    bins: *const u8,
    base: usize,
    histogram: *mut f32,
    pixel: &PixelData,
    cells: usize,
) {
    // SAFETY: 呼び出し元が渡すブロックは画像内に収まるため、`base + gradient_offset` は勾配の範囲内。
    // `hist_offset` はセルの先頭を指し、方向ビンはそのセルの範囲内。
    unsafe {
        let offset = base + pixel.gradient_offset;
        let first = *values.add(offset * 2);
        let second = *values.add(offset * 2 + 1);
        let first_bin = usize::from(*bins.add(offset * 2));
        let second_bin = usize::from(*bins.add(offset * 2 + 1));
        for index in 0..cells {
            let weight = pixel.weight * pixel.hist_weight[index];
            let cell = histogram.add(pixel.hist_offset[index]);
            let first_value = *cell.add(first_bin) + first * weight;
            let second_value = *cell.add(second_bin) + second * weight;
            *cell.add(first_bin) = first_value;
            *cell.add(second_bin) = second_value;
        }
    }
}

/// 2セルまたは4セルに寄与する画素の勾配に、AVX2で2画素ずつ重みを掛ける。
/// 加算先のセルが離れていて書き込み先が重なることもあるため、加算はOpenCVと同じくセルごとにスカラーで行う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しと、`pixel_data` が保証する範囲の添字だけに unsafe を使う"
)]
unsafe fn accumulate_pixels_avx2(
    values: *const f32,
    bins: *const u8,
    base: usize,
    histogram: *mut f32,
    pixels: &[PixelData],
    cells: usize,
) {
    use std::arch::x86_64::{
        _mm_loadu_ps, _mm_set1_ps, _mm256_mul_ps, _mm256_set_m128, _mm256_storeu_ps,
    };
    // SAFETY: `base + gradient_offset` は勾配の範囲内。`hist_offset` が指すセルの先頭から各方向ビンに届く。
    unsafe {
        let (pairs, remainder) = pixels.as_chunks::<2>();
        for pair in pairs {
            let [first, second] = pair;
            let weights = _mm256_set_m128(
                _mm_loadu_ps(second.hist_weight.as_ptr()),
                _mm_loadu_ps(first.hist_weight.as_ptr()),
            );
            let grad_weight =
                _mm256_set_m128(_mm_set1_ps(second.weight), _mm_set1_ps(first.weight));
            let weight = _mm256_mul_ps(grad_weight, weights);
            let first_offset = base + first.gradient_offset;
            let second_offset = base + second.gradient_offset;
            let first_gradient = _mm256_set_m128(
                _mm_set1_ps(*values.add(second_offset * 2)),
                _mm_set1_ps(*values.add(first_offset * 2)),
            );
            let second_gradient = _mm256_set_m128(
                _mm_set1_ps(*values.add(second_offset * 2 + 1)),
                _mm_set1_ps(*values.add(first_offset * 2 + 1)),
            );
            let mut products_first = [0.0f32; 8];
            let mut products_second = [0.0f32; 8];
            _mm256_storeu_ps(
                products_first.as_mut_ptr(),
                _mm256_mul_ps(first_gradient, weight),
            );
            _mm256_storeu_ps(
                products_second.as_mut_ptr(),
                _mm256_mul_ps(second_gradient, weight),
            );
            for (pair_index, pixel) in [first, second].iter().enumerate() {
                let offset = base + pixel.gradient_offset;
                let first_bin = usize::from(*bins.add(offset * 2));
                let second_bin = usize::from(*bins.add(offset * 2 + 1));
                let lane = pair_index * 4;
                for index in 0..cells {
                    let cell = histogram.add(pixel.hist_offset[index]);
                    let first_value = *cell.add(first_bin) + products_first[lane + index];
                    let second_value = *cell.add(second_bin) + products_second[lane + index];
                    *cell.add(first_bin) = first_value;
                    *cell.add(second_bin) = second_value;
                }
            }
        }
        if let Some(pixel) = remainder.first() {
            accumulate_pixel_scalar(values, bins, base, histogram, pixel, cells);
        }
    }
}

/// ブロックのヒストグラム（`HOGCache::getBlock` と `normalizeBlockHistogram`）。
#[expect(
    unsafe_code,
    reason = "画素ごとの加算先がセルの範囲内であることを `pixel_data` が保証しているため、境界の検査を省く"
)]
fn block_histogram_into(
    gradients: &Gradients,
    width: usize,
    pixels: &PixelLayout,
    top_left: (usize, usize),
    out: &mut [f32],
    path: Simd,
) {
    out.fill(0.0);
    let base = top_left.1 * width + top_left.0;
    // SAFETY: ブロックは画像に収まる窓の内側にあるため、`base + gradient_offset` は勾配の範囲内。
    // `out` はブロック内の全セルのヒストグラムを持つ。`pixel_data` が作る `hist_offset` はセルの先頭を指す。
    // 方向ビンは対応するセルの範囲内。AVX2経路は呼び出し側で対応を確認済み。
    unsafe {
        let values = gradients.values.as_ptr();
        let bins = gradients.bins.as_ptr();
        let histogram = out.as_mut_ptr();
        for pixel in &pixels.one {
            accumulate_pixel_scalar(values, bins, base, histogram, pixel, 1);
        }
        #[cfg(target_arch = "x86_64")]
        if path == Simd::Avx2 {
            accumulate_pixels_avx2(values, bins, base, histogram, &pixels.two, 2);
            accumulate_pixels_avx2(values, bins, base, histogram, &pixels.four, 4);
        } else {
            for pixel in &pixels.two {
                accumulate_pixel_scalar(values, bins, base, histogram, pixel, 2);
            }
            for pixel in &pixels.four {
                accumulate_pixel_scalar(values, bins, base, histogram, pixel, 4);
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            for pixel in &pixels.two {
                accumulate_pixel_scalar(values, bins, base, histogram, pixel, 2);
            }
            for pixel in &pixels.four {
                accumulate_pixel_scalar(values, bins, base, histogram, pixel, 4);
            }
        }
    }
    normalize_path(out, path);
}

/// `L2Hys` 正規化。正規化した値を上限0.2で切り詰めてから再正規化する。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn normalize_path(histogram: &mut [f32], path: Simd) {
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        unsafe {
            normalize_avx2(histogram);
        }
        return;
    }
    normalize_scalar(histogram);
}

fn normalize_scalar(histogram: &mut [f32]) {
    let size = histogram.len();
    let mut sum = [0.0f32; 4];
    let mut index = 0;
    while index + 4 <= size {
        sum[0] += histogram[index] * histogram[index];
        sum[1] += histogram[index + 1] * histogram[index + 1];
        sum[2] += histogram[index + 2] * histogram[index + 2];
        sum[3] += histogram[index + 3] * histogram[index + 3];
        index += 4;
    }
    let mut total = (sum[0] + sum[1]) + (sum[2] + sum[3]);
    while index < size {
        total += histogram[index] * histogram[index];
        index += 1;
    }
    let scale = 1.0 / (total.sqrt() + size as f32 * 0.1);
    let threshold = 0.2f32;
    let mut sum = [0.0f32; 4];
    let mut index = 0;
    while index + 4 <= size {
        for lane in 0..4 {
            histogram[index + lane] = (histogram[index + lane] * scale).min(threshold);
            sum[lane] += histogram[index + lane] * histogram[index + lane];
        }
        index += 4;
    }
    let mut total = (sum[0] + sum[1]) + (sum[2] + sum[3]);
    while index < size {
        histogram[index] = (histogram[index] * scale).min(threshold);
        total += histogram[index] * histogram[index];
        index += 1;
    }
    let scale = 1.0 / (total.sqrt() + 1e-3);
    for value in histogram.iter_mut() {
        *value *= scale;
    }
}

/// [`normalize_scalar`] のAVX2経路。4レーンの部分和の足す順は、OpenCVの `CV_SIMD128` の区画と同じに保つ。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn normalize_avx2(histogram: &mut [f32]) {
    use std::arch::x86_64::{
        _mm_add_ps, _mm_loadu_ps, _mm_min_ps, _mm_mul_ps, _mm_set1_ps, _mm_storeu_ps,
        _mm256_castps256_ps128, _mm256_extractf128_ps, _mm256_loadu_ps, _mm256_min_ps,
        _mm256_mul_ps, _mm256_set1_ps, _mm256_storeu_ps,
    };
    let size = histogram.len();
    if size < 4 {
        normalize_scalar(histogram);
        return;
    }
    let threshold = 0.2f32;
    let mut total: f32;
    let mut index: usize;
    // SAFETY: 下の各読み書きは、添字の範囲を `index + 4 <= size` または `index + 8 <= size` で確認している。
    unsafe {
        let first = _mm_loadu_ps(histogram.as_ptr());
        let mut sum4 = _mm_mul_ps(first, first);
        index = 4;
        while index + 8 <= size {
            let chunk = _mm256_loadu_ps(histogram.as_ptr().add(index));
            let squared = _mm256_mul_ps(chunk, chunk);
            sum4 = _mm_add_ps(sum4, _mm256_castps256_ps128(squared));
            sum4 = _mm_add_ps(sum4, _mm256_extractf128_ps(squared, 1));
            index += 8;
        }
        while index + 4 <= size {
            let chunk = _mm_loadu_ps(histogram.as_ptr().add(index));
            sum4 = _mm_add_ps(sum4, _mm_mul_ps(chunk, chunk));
            index += 4;
        }
        let mut parts = [0.0f32; 4];
        _mm_storeu_ps(parts.as_mut_ptr(), sum4);
        total = (parts[0] + parts[1]) + (parts[2] + parts[3]);
        while index < size {
            total += histogram[index] * histogram[index];
            index += 1;
        }
        let scale = 1.0f32 / (total.sqrt() + size as f32 * 0.1);
        let scale8 = _mm256_set1_ps(scale);
        let threshold8 = _mm256_set1_ps(threshold);
        let scale4 = _mm_set1_ps(scale);
        let threshold4 = _mm_set1_ps(threshold);
        let first = _mm_loadu_ps(histogram.as_ptr());
        let clamped = _mm_min_ps(_mm_mul_ps(first, scale4), threshold4);
        _mm_storeu_ps(histogram.as_mut_ptr(), clamped);
        let mut sum4 = _mm_mul_ps(clamped, clamped);
        index = 4;
        while index + 8 <= size {
            let values = _mm256_loadu_ps(histogram.as_ptr().add(index));
            let clamped = _mm256_min_ps(_mm256_mul_ps(values, scale8), threshold8);
            _mm256_storeu_ps(histogram.as_mut_ptr().add(index), clamped);
            let squared = _mm256_mul_ps(clamped, clamped);
            sum4 = _mm_add_ps(sum4, _mm256_castps256_ps128(squared));
            sum4 = _mm_add_ps(sum4, _mm256_extractf128_ps(squared, 1));
            index += 8;
        }
        while index + 4 <= size {
            let values = _mm_loadu_ps(histogram.as_ptr().add(index));
            let clamped = _mm_min_ps(_mm_mul_ps(values, scale4), threshold4);
            _mm_storeu_ps(histogram.as_mut_ptr().add(index), clamped);
            sum4 = _mm_add_ps(sum4, _mm_mul_ps(clamped, clamped));
            index += 4;
        }
        let mut parts = [0.0f32; 4];
        _mm_storeu_ps(parts.as_mut_ptr(), sum4);
        total = (parts[0] + parts[1]) + (parts[2] + parts[3]);
        while index < size {
            histogram[index] = (histogram[index] * scale).min(threshold);
            total += histogram[index] * histogram[index];
            index += 1;
        }
        let scale2 = 1.0f32 / (total.sqrt() + 1e-3);
        let scale2_8 = _mm256_set1_ps(scale2);
        let scale2_4 = _mm_set1_ps(scale2);
        index = 0;
        while index + 8 <= size {
            let values = _mm256_loadu_ps(histogram.as_ptr().add(index));
            _mm256_storeu_ps(
                histogram.as_mut_ptr().add(index),
                _mm256_mul_ps(values, scale2_8),
            );
            index += 8;
        }
        while index + 4 <= size {
            let values = _mm_loadu_ps(histogram.as_ptr().add(index));
            _mm_storeu_ps(
                histogram.as_mut_ptr().add(index),
                _mm_mul_ps(values, scale2_4),
            );
            index += 4;
        }
        while index < size {
            histogram[index] *= scale2;
            index += 1;
        }
    }
    let _ = total;
}

/// OpenCVの `HOGCache::blockCache` と同じく、行を循環させてブロックのヒストグラムを窓間で再利用する。
///
/// 格子の間隔は縦横それぞれ、窓とブロックの移動間隔の最大公約数（OpenCVの `cacheStride`）。
/// 列数は `(画像幅 - ブロック幅) / 横の間隔 + 1`、行数は `窓の高さ / 縦の間隔 + 1`（整数除算）。
/// 行ごとにキャッシュしたブロックの `y` を記録し、別の `y` に割り当てるときに計算済みの印を消す（OpenCVの `ymaxCached`）。
struct BlockCache {
    stride: (usize, usize),
    columns: usize,
    rows: usize,
    histogram_length: usize,
    histograms: Vec<f32>,
    computed: Vec<bool>,
    row_y: Vec<usize>,
}

impl BlockCache {
    fn new(layout: &Layout) -> Option<Self> {
        let stride = (
            gcd(layout.window_stride.0, layout.block_stride.0),
            gcd(layout.window_stride.1, layout.block_stride.1),
        );
        let columns = (layout.width - layout.block.0)
            .checked_div(stride.0)?
            .checked_add(1)?;
        let rows = layout.window.1.checked_div(stride.1)?.checked_add(1)?;
        let slots = columns.checked_mul(rows)?;
        let values = slots.checked_mul(layout.block_histogram)?;
        crate::checked_allocation::<f32>(values)?;
        crate::checked_allocation::<bool>(slots)?;
        crate::checked_allocation::<usize>(rows)?;
        Some(Self {
            stride,
            columns,
            rows,
            histogram_length: layout.block_histogram,
            histograms: vec![0.0; values],
            computed: vec![false; slots],
            row_y: vec![usize::MAX; rows],
        })
    }

    /// 位置 `(x, y)` のブロックのスロット。行が別の `y` のブロックに変わっていれば、その行の印を消す。
    fn slot(&mut self, x: usize, y: usize) -> usize {
        let row = (y / self.stride.1) % self.rows;
        if self.row_y[row] != y {
            let start = row * self.columns;
            self.computed[start..start + self.columns].fill(false);
            self.row_y[row] = y;
        }
        row * self.columns + x / self.stride.0
    }

    fn is_computed(&self, slot: usize) -> bool {
        self.computed[slot]
    }

    fn mark_computed(&mut self, slot: usize) {
        self.computed[slot] = true;
    }

    fn histogram(&self, slot: usize) -> &[f32] {
        let start = slot * self.histogram_length;
        &self.histograms[start..start + self.histogram_length]
    }

    fn histogram_mut(&mut self, slot: usize) -> &mut [f32] {
        let start = slot * self.histogram_length;
        &mut self.histograms[start..start + self.histogram_length]
    }
}

fn gcd(left: usize, right: usize) -> usize {
    let mut a = left;
    let mut b = right;
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    const MEASURED: Config = Config {
        window: (56, 64),
        block: (16, 16),
        block_stride: (8, 8),
        cell: (8, 8),
        bins: 9,
    };

    #[test]
    #[expect(unsafe_code, reason = "累積の関数へ範囲内の配列を渡す")]
    fn a_single_bin_keeps_only_the_second_weight_before_normalization() {
        let pixels = vec![
            PixelData {
                hist_offset: [0, 1, 0, 0],
                hist_weight: [1.0, 1.0, 0.0, 0.0],
                gradient_offset: 0,
                weight: 2.0,
            },
            PixelData {
                hist_offset: [0, 1, 0, 0],
                hist_weight: [1.0, 1.0, 0.0, 0.0],
                gradient_offset: 1,
                weight: 3.0,
            },
        ];
        let values = [3.0f32, 5.0, 7.0, 11.0];
        let bins = [0u8; 4];
        let expected = [5.0 * 2.0 + 11.0 * 3.0, 5.0 * 2.0 + 11.0 * 3.0];
        let mut scalar = [0.0f32; 2];
        for pixel in &pixels {
            // SAFETY: `values`・`bins` と `scalar` の長さは、この画素の範囲を満たす。
            unsafe {
                accumulate_pixel_scalar(
                    values.as_ptr(),
                    bins.as_ptr(),
                    0,
                    scalar.as_mut_ptr(),
                    pixel,
                    2,
                );
            }
        }
        assert_eq!(scalar, expected, "scalar");
        #[cfg(target_arch = "x86_64")]
        if Simd::Avx2.supported() {
            let mut avx2 = [0.0f32; 2];
            // SAFETY: `values`・`bins` と `avx2` の長さは、この画素の範囲を満たす。
            unsafe {
                accumulate_pixels_avx2(
                    values.as_ptr(),
                    bins.as_ptr(),
                    0,
                    avx2.as_mut_ptr(),
                    &pixels,
                    2,
                );
            }
            assert_eq!(avx2, expected, "avx2");
        }
    }

    #[test]
    fn the_hog_paths_agree_within_the_float_tolerance() {
        let config = MEASURED;
        for &(width, height) in &[(56usize, 64usize), (350, 64), (120, 104), (200, 130)] {
            let mut seed = width as u64 * 41 + height as u64;
            let data: Vec<u8> = (0..width * height)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    (seed >> 33) as u8
                })
                .collect();
            let image = Image8::new(&data, width, height, Channels::One).expect("a valid image");
            let expected = compute_path(image, config, Simd::None).expect("cv computes");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual = compute_path(image, config, path).expect("cv computes");
                assert_eq!(actual.len(), expected.len());
                let max = actual
                    .iter()
                    .zip(&expected)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0f32, f32::max);
                assert!(
                    max <= 1e-4,
                    "{width}x{height} {path:?}: max difference {max}"
                );
            }
        }
    }
}
