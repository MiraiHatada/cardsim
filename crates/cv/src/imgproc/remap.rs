// OpenCV 4.14.0の `modules/imgproc/src/imgwarp.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
// Copyright (C) 2014-2015, Itseez Inc., all rights reserved.
// Copyright (C) 2026, Advanced Micro Devices, all rights reserved.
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
//! `remap`（OpenCVの `INTER_LINEAR`、端は `BORDER_REPLICATE`）。RGBの8ビット。
//!
//! 座標マップが `f32` のとき、OpenCVはまずHAL（`cv_hal_remap32f`）を呼ぶ。
//! IPPのHALが扱うのは `BORDER_CONSTANT` と `BORDER_TRANSPARENT` だけなので、`BORDER_REPLICATE` では汎用の `RemapInvoker` を使う。
//! ここではその経路を移植した。座標を1/32画素単位の固定小数点に変換し、`remapBilinear` で補間する。
//! 重みは分母を1024とする整数で表す。OpenCVの重みはその32倍。
//! 整数座標では `i16` の飽和でOpenCVの重みが `[32767, 0, 0, 1]` になるが、丸めると左上の画素値になる。
//! AVX2ではOpenCVのように座標の整数部と小数部の表を作らず、座標マップから直接8画素ずつ補間する。
//! 横、縦の順に補間しても、整数の積和なので4画素の加重和を直接求めた値と一致する。

use crate::simd::Simd;
use crate::{Channels, Image8, Image8Buf, ImageF32};

/// 座標の固定小数点のビット数（`INTER_BITS`）と、その倍率（`1 << INTER_BITS`）。
const INTER_BITS: i32 = 5;
const INTER_TAB_SIZE: i32 = 1 << INTER_BITS;

/// `map_x`・`map_y` が指定する `image` 上の各点の画素値を双線形補間し、座標マップと同じ大きさの画像を返す。
///
/// 画像の外は端の画素を複製する。`image` が3チャンネルでないか、座標マップの大きさが異なれば `None`。
/// 画像か座標マップの幅または高さが `i16::MAX` 以上でも `None`。
/// 32倍して丸めた値が非有限か `i32` の範囲外なら、OpenCVと同じくその軸の先頭の画素を使う。
pub fn remap(image: Image8<'_>, map_x: ImageF32<'_>, map_y: ImageF32<'_>) -> Option<Image8Buf> {
    remap_path(image, map_x, map_y, Simd::available())
}

/// 実行経路を指定して再サンプリングする。
pub(crate) fn remap_path(
    image: Image8<'_>,
    map_x: ImageF32<'_>,
    map_y: ImageF32<'_>,
    path: Simd,
) -> Option<Image8Buf> {
    let (width, height) = (map_x.width(), map_x.height());
    let limit = usize::from(i16::MAX.unsigned_abs());
    if image.channels() != Channels::Three
        || map_y.width() != width
        || map_y.height() != height
        || [width, height, image.width(), image.height()]
            .iter()
            .any(|&side| side >= limit)
    {
        return None;
    }
    let source = Source {
        data: image.data(),
        width: image.width(),
        height: image.height(),
    };
    let mut out = Image8Buf::zeroed(width, height, Channels::Three)?;
    let rows = map_x
        .data()
        .chunks_exact(width)
        .zip(map_y.data().chunks_exact(width))
        .zip(out.data_mut().chunks_exact_mut(width * 3));
    for ((xs, ys), row) in rows {
        remap_row(&source, xs, ys, row, path);
    }
    Some(out)
}

struct Source<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
}

/// `v_round(v * 32)`（`cvtps2dq`）と同じ値。偶数への丸めで、範囲外とNaNは `i32::MIN`。
fn to_fixed(v: f32) -> i32 {
    let rounded = (v * INTER_TAB_SIZE as f32).round_ties_even();
    // `-2^31` 以上 `2^31` 未満（NaNは偽）。
    if (-2_147_483_648.0..2_147_483_648.0).contains(&rounded) {
        rounded as i32
    } else {
        i32::MIN
    }
}

/// 固定小数点の座標 `(tx, ty)` の1画素を引く。外の画素は端の画素（`BORDER_REPLICATE`）。
fn remap_pixel(source: &Source<'_>, tx: i32, ty: i32, target: &mut [u8]) {
    let (sx, sy) = (tx >> INTER_BITS, ty >> INTER_BITS);
    let (fx, fy) = (tx & (INTER_TAB_SIZE - 1), ty & (INTER_TAB_SIZE - 1));
    let weights = [
        (INTER_TAB_SIZE - fx) * (INTER_TAB_SIZE - fy),
        fx * (INTER_TAB_SIZE - fy),
        (INTER_TAB_SIZE - fx) * fy,
        fx * fy,
    ];
    let clip = |value: i32, size: usize| value.clamp(0, size as i32 - 1) as usize;
    let x0 = clip(sx, source.width);
    let x1 = clip(sx + 1, source.width);
    let y0 = clip(sy, source.height);
    let y1 = clip(sy + 1, source.height);
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
    for (channel, value) in target.iter_mut().enumerate() {
        let sum: i32 = corners
            .iter()
            .zip(weights)
            .map(|(&(x, y), w)| i32::from(source.data[(y * source.width + x) * 3 + channel]) * w)
            .sum();
        *value = ((sum + 512) >> 10) as u8;
    }
}

fn remap_row(source: &Source<'_>, xs: &[f32], ys: &[f32], row: &mut [u8], path: Simd) {
    // AVX2の核は画素の位置を `i32` で持つ。
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && i32::try_from(source.data.len()).is_ok() {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        #[expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")]
        unsafe {
            remap_row_avx2(source, xs, ys, row);
        }
        return;
    }
    let _ = path;
    remap_row_scalar(source, xs, ys, row, 0);
}

fn remap_row_scalar(source: &Source<'_>, xs: &[f32], ys: &[f32], row: &mut [u8], from: usize) {
    let targets = row.as_chunks_mut::<3>().0.iter_mut();
    for ((&x, &y), target) in xs.iter().zip(ys).zip(targets).skip(from) {
        remap_pixel(source, to_fixed(x), to_fixed(y), target);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn remap_row_avx2(source: &Source<'_>, xs: &[f32], ys: &[f32], row: &mut [u8]) {
    use std::arch::x86_64::{
        _mm256_add_epi32, _mm256_and_si256, _mm256_cmpgt_epi32, _mm256_cvtps_epi32,
        _mm256_loadu_ps, _mm256_movemask_epi8, _mm256_mul_ps, _mm256_mullo_epi32, _mm256_or_si256,
        _mm256_set1_epi32, _mm256_set1_ps, _mm256_slli_epi32, _mm256_srai_epi32,
        _mm256_storeu_si256, _mm256_sub_epi32,
    };
    // 8バイトを読む核は `0 <= sx <= width - 3`、`0 <= sy <= height - 2` の画素に使える。
    let (width1, height1) = (source.width as i32 - 2, source.height as i32 - 1);
    let width = row.len() / 3;
    let scale = _mm256_set1_ps(INTER_TAB_SIZE as f32);
    let mask = _mm256_set1_epi32(INTER_TAB_SIZE - 1);
    let size = _mm256_set1_epi32(INTER_TAB_SIZE);
    let below = _mm256_set1_epi32(-1);
    let mut x = 0;
    while x + 8 <= width {
        // SAFETY: `x + 8 <= width` なので、`xs`・`ys` の読みは範囲内。
        let (tx, ty) = unsafe {
            (
                _mm256_cvtps_epi32(_mm256_mul_ps(scale, _mm256_loadu_ps(xs.as_ptr().add(x)))),
                _mm256_cvtps_epi32(_mm256_mul_ps(scale, _mm256_loadu_ps(ys.as_ptr().add(x)))),
            )
        };
        let (sx, sy) = (
            _mm256_srai_epi32(tx, INTER_BITS),
            _mm256_srai_epi32(ty, INTER_BITS),
        );
        let inside = _mm256_and_si256(
            _mm256_and_si256(
                _mm256_cmpgt_epi32(sx, below),
                _mm256_cmpgt_epi32(_mm256_set1_epi32(width1), sx),
            ),
            _mm256_and_si256(
                _mm256_cmpgt_epi32(sy, below),
                _mm256_cmpgt_epi32(_mm256_set1_epi32(height1), sy),
            ),
        );
        if _mm256_movemask_epi8(inside) != -1 {
            let targets = row.as_chunks_mut::<3>().0[x..x + 8].iter_mut();
            for ((&px, &py), target) in xs[x..x + 8].iter().zip(&ys[x..x + 8]).zip(targets) {
                remap_pixel(source, to_fixed(px), to_fixed(py), target);
            }
            x += 8;
            continue;
        }
        let fx = _mm256_and_si256(tx, mask);
        let fy = _mm256_and_si256(ty, mask);
        // 横の重み `(32 - fx, fx)` のバイトの組を2つ並べた値と、縦の重み `(32 - fy, fy)` の `i16` の組。
        let across = _mm256_or_si256(_mm256_sub_epi32(size, fx), _mm256_slli_epi32(fx, 8));
        let across = _mm256_or_si256(across, _mm256_slli_epi32(across, 16));
        let down = _mm256_or_si256(_mm256_sub_epi32(size, fy), _mm256_slli_epi32(fy, 16));
        let offsets = _mm256_add_epi32(
            _mm256_mullo_epi32(sy, _mm256_set1_epi32(source.width as i32 * 3)),
            _mm256_add_epi32(sx, _mm256_add_epi32(sx, sx)),
        );
        let mut at = [0i32; 8];
        // SAFETY: `at` は8個の `i32`。
        unsafe { _mm256_storeu_si256(at.as_mut_ptr().cast(), offsets) };
        for half in 0..2 {
            // SAFETY: 8画素とも内側なので、各画素について2行から8バイトずつ読める。
            // `row` の画素 `x + half * 4` から4画素分の12バイトを書き込む。
            unsafe {
                remap_4_avx2(
                    source,
                    &at,
                    across,
                    down,
                    half,
                    row.as_mut_ptr().add((x + half * 4) * 3),
                );
            }
        }
        x += 8;
    }
    remap_row_scalar(source, xs, ys, row, x);
}

/// 8画素の組のうち前半か後半の4画素（12バイト）を書く。
///
/// `at` は画素の左上のバイト位置、`across` と `down` は8画素分の横と縦の重み。
/// 4画素とも補間領域の左上が `0 <= sx <= width - 3`、`0 <= sy <= height - 2` を満たすこと。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn remap_4_avx2(
    source: &Source<'_>,
    at: &[i32; 8],
    across: std::arch::x86_64::__m256i,
    down: std::arch::x86_64::__m256i,
    half: usize,
    target: *mut u8,
) {
    use std::arch::x86_64::{
        _mm_cvtsi128_si32, _mm_loadl_epi64, _mm_or_si128, _mm_setr_epi8, _mm_shuffle_epi8,
        _mm_slli_si128, _mm_srli_si128, _mm_storel_epi64, _mm_unpacklo_epi64, _mm256_add_epi32,
        _mm256_broadcastsi128_si256, _mm256_castsi256_si128, _mm256_extracti128_si256,
        _mm256_madd_epi16, _mm256_maddubs_epi16, _mm256_packs_epi32, _mm256_packus_epi16,
        _mm256_permutevar8x32_epi32, _mm256_set_m128i, _mm256_set1_epi32, _mm256_setr_epi32,
        _mm256_shuffle_epi8, _mm256_srai_epi32, _mm256_unpackhi_epi16, _mm256_unpacklo_epi16,
    };
    let first = half as i32 * 4;
    // 画素ごとの (R0, R1, G0, G1, B0, B1, 0, 0)。
    let pairs = _mm256_broadcastsi128_si256(_mm_setr_epi8(
        0, 3, 1, 4, 2, 5, -1, -1, 8, 11, 9, 12, 10, 13, -1, -1,
    ));
    let stride = source.width * 3;
    // SAFETY: 呼び出し側の条件から、各画素の2行の8バイトは画像の中にある。
    let load = |row: usize| unsafe {
        let pixel = |k: usize| {
            let offset = at[half * 4 + k] as usize + row;
            _mm_loadl_epi64(source.data.as_ptr().add(offset).cast())
        };
        let low = _mm_unpacklo_epi64(pixel(0), pixel(1));
        let high = _mm_unpacklo_epi64(pixel(2), pixel(3));
        _mm256_shuffle_epi8(_mm256_set_m128i(high, low), pairs)
    };
    // 前の2画素を下の128ビット、後の2画素を上の128ビットに、1画素につき4つの重みの組で置く。
    let wide = _mm256_permutevar8x32_epi32(
        across,
        _mm256_setr_epi32(
            first,
            first,
            first + 1,
            first + 1,
            first + 2,
            first + 2,
            first + 3,
            first + 3,
        ),
    );
    let top = _mm256_maddubs_epi16(load(0), wide);
    let bottom = _mm256_maddubs_epi16(load(stride), wide);
    // 画素0と2（下の8個）、画素1と3（上の8個）に分けて、上下を混ぜる。
    let even = _mm256_setr_epi32(
        first,
        first,
        first,
        first,
        first + 2,
        first + 2,
        first + 2,
        first + 2,
    );
    let odd = _mm256_add_epi32(even, _mm256_set1_epi32(1));
    let half_up = _mm256_set1_epi32(512);
    let low = _mm256_madd_epi16(
        _mm256_unpacklo_epi16(top, bottom),
        _mm256_permutevar8x32_epi32(down, even),
    );
    let high = _mm256_madd_epi16(
        _mm256_unpackhi_epi16(top, bottom),
        _mm256_permutevar8x32_epi32(down, odd),
    );
    let low = _mm256_srai_epi32(_mm256_add_epi32(low, half_up), 10);
    let high = _mm256_srai_epi32(_mm256_add_epi32(high, half_up), 10);
    let words = _mm256_packs_epi32(low, high);
    let bytes = _mm256_packus_epi16(words, words);
    // 1画素4バイトのうち、初めの3バイトを詰める。
    let compact = _mm_setr_epi8(0, 1, 2, 4, 5, 6, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1);
    let first_two = _mm_shuffle_epi8(_mm256_castsi256_si128(bytes), compact);
    let last_two = _mm_shuffle_epi8(_mm256_extracti128_si256(bytes, 1), compact);
    let twelve = _mm_or_si128(first_two, _mm_slli_si128(last_two, 6));
    // SAFETY: `target` から12バイトは行の中にある。
    unsafe {
        _mm_storel_epi64(target.cast(), twelve);
        let third = _mm_cvtsi128_si32(_mm_srli_si128(twelve, 8));
        target.add(8).cast::<i32>().write_unaligned(third);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    /// 決まった種の乱数（線形合同法）。
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as u32
        }
    }

    #[test]
    fn the_remap_paths_agree() {
        let mut rng = Lcg(1);
        for &(width, height) in &[(40usize, 30usize), (37, 29), (5, 7), (3, 3), (64, 9)] {
            let data: Vec<u8> = (0..width * height * 3).map(|_| rng.next() as u8).collect();
            let image = Image8::rgb(&data, width, height).expect("a valid image");
            for &(columns, rows) in &[(1usize, 1usize), (16, 4), (33, 5), (257, 3)] {
                // 整数座標と小数部のある座標を混ぜ、画像の外にも点を取る。
                let points = |rng: &mut Lcg, size: usize| -> Vec<f32> {
                    (0..columns * rows)
                        .map(|_| (rng.next() % ((size as u32 + 6) * 64)) as f32 / 64.0 - 3.0)
                        .collect()
                };
                let xs = points(&mut rng, width);
                let ys = points(&mut rng, height);
                let map = |values| ImageF32::new(values, columns, rows).expect("the map");
                let expected = remap_path(image, map(&xs), map(&ys), Simd::None).expect("cv");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    let actual = remap_path(image, map(&xs), map(&ys), path).expect("cv");
                    assert_eq!(
                        actual.data(),
                        expected.data(),
                        "{width}x{height} {columns}x{rows} {path:?}"
                    );
                }
            }
        }
    }
}
