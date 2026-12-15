// OpenCV 4.14.0の `modules/imgproc/src/resize.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
// Copyright (C) 2000-2008, 2017, Intel Corporation, all rights reserved.
// Copyright (C) 2009, Willow Garage Inc., all rights reserved.
// Copyright (C) 2014-2015, Itseez Inc., all rights reserved.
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
//! 拡大縮小（OpenCVの `resize`）。
//!
//! - [`Interpolation::Area`]（`INTER_AREA`）：どちらの軸も拡大しないときは、画素を覆う面積の重み（`f32`）で平均する。
//!   どちらかの軸を拡大するときは、OpenCVと同じく `INTER_LINEAR` の係数を求める経路（`area_mode`）で双線形に読む。
//! - [`Interpolation::Cubic`]（`INTER_CUBIC`）：4つの画素の3次畳み込み。
//!
//! 端の画素を複製する（`BORDER_REPLICATE`）のは、`INTER_CUBIC` と、どちらかの軸を拡大する `INTER_AREA`。
//! どちらの軸も拡大しない `INTER_AREA` は端を複製せず、画像に収まる範囲の面積の重みで平均する。
//! 双線形と3次畳み込みの `u8` の重みは、OpenCVの固定小数点（`INTER_RESIZE_COEF_SCALE` の11ビット）で持つ。

use crate::simd::Simd;
use crate::{Image8, Image8Buf};

/// 拡大縮小の補間の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    /// 画素を足し合わせて平均する（`INTER_AREA`）。拡大では双線形になる。
    Area,
    /// 4つの画素の3次畳み込み（`INTER_CUBIC`）。
    Cubic,
}

/// 固定小数点の重みのスケール（`INTER_RESIZE_COEF_SCALE`）。
const COEF_SCALE: f32 = (1 << 11) as f32;

/// 画像を `width` × `height` に拡大縮小する。
///
/// `width` か `height` が0なら `None`。`Interpolation::Area` は縮小にも拡大にも使える。
pub fn resize(
    image: Image8<'_>,
    width: usize,
    height: usize,
    interpolation: Interpolation,
) -> Option<Image8Buf> {
    resize_path(image, width, height, interpolation, Simd::available())
}

/// 経路を指定して拡大縮小する。
pub(crate) fn resize_path(
    image: Image8<'_>,
    width: usize,
    height: usize,
    interpolation: Interpolation,
    path: Simd,
) -> Option<Image8Buf> {
    let (source_width, source_height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    let channels = image.channels_count();
    let elements = width.checked_mul(channels)?;
    crate::checked_allocation::<u8>(width.checked_mul(height)?.checked_mul(channels)?)?;
    crate::checked_allocation::<i64>(width)?;
    crate::checked_allocation::<usize>(elements)?;
    crate::checked_allocation::<i16>(width.checked_mul(4)?)?;
    crate::checked_allocation::<i16>(height.checked_mul(4)?)?;
    crate::checked_allocation::<i32>(elements.checked_mul(4)?)?;
    crate::checked_allocation::<Tap>(source_width.checked_mul(2)?)?;
    crate::checked_allocation::<Tap>(source_height.checked_mul(2)?)?;
    resize_path_inner(image, width, height, interpolation, path)
}

fn resize_path_inner(
    image: Image8<'_>,
    width: usize,
    height: usize,
    interpolation: Interpolation,
    path: Simd,
) -> Option<Image8Buf> {
    let (source_width, source_height) = (image.width(), image.height());
    // OpenCVは大きさが同じなら中身を写すだけ（`resize` の `dsize == ssize`）。
    if width == source_width && height == source_height {
        return Image8Buf::from_vec(image.data().to_vec(), width, height, image.channels());
    }
    let inv_scale_x = width as f64 / source_width as f64;
    let inv_scale_y = height as f64 / source_height as f64;
    let scale_x = 1.0 / inv_scale_x;
    let scale_y = 1.0 / inv_scale_y;
    let area_mode = interpolation == Interpolation::Area;
    if area_mode && scale_x >= 1.0 && scale_y >= 1.0 {
        let iscale_x = saturate_int(scale_x);
        let iscale_y = saturate_int(scale_y);
        let is_integer_x = (scale_x - f64::from(iscale_x)).abs() < f64::EPSILON;
        let is_integer_y = (scale_y - f64::from(iscale_y)).abs() < f64::EPSILON;
        if is_integer_x && is_integer_y {
            return resize_area_fast_path(
                image,
                width,
                height,
                iscale_x as usize,
                iscale_y as usize,
                path,
            );
        }
        return resize_area(image, width, height, scale_x, scale_y);
    }
    let ksize = if interpolation == Interpolation::Cubic {
        4
    } else {
        2
    };
    resize_generic(
        image,
        width,
        height,
        scale_x,
        scale_y,
        inv_scale_x,
        inv_scale_y,
        area_mode,
        ksize,
        path,
    )
}

/// 整数倍の縮小（`resizeAreaFast_`）。画素を足し合わせて面積で割る。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn resize_area_fast_path(
    image: Image8<'_>,
    width: usize,
    height: usize,
    scale_x: usize,
    scale_y: usize,
    path: Simd,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let elements = width.checked_mul(channels)?;
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let area = scale_x * scale_y;
    let scale = 1.0f32 / area as f32;
    let full_elements = (source_width / scale_x) * channels;
    let mut ofs = Vec::with_capacity(area);
    for sy in 0..scale_y {
        for sx in 0..scale_x {
            ofs.push(sy * source_width * channels + sx * channels);
        }
    }
    let mut xofs = vec![0usize; elements];
    for (dx, target) in xofs.iter_mut().enumerate() {
        let pixel = dx / channels;
        *target = pixel * scale_x * channels + dx % channels;
    }
    let fast_2x2 = scale_x == 2 && scale_y == 2 && (channels == 1 || channels == 3);
    // OpenCVは `int` で足すので、区画が約842万画素を超えるとあふれる。超えるときだけ `i64` で足し、正しい平均を返す。
    let sum_fits_i32 = area <= i32::MAX as usize / 255;
    let _ = path;
    for dy in 0..height {
        let sy0 = dy * scale_y;
        if sy0 >= source_height {
            continue;
        }
        let row = &mut out.data_mut()[dy * elements..(dy + 1) * elements];
        let full = if sy0 + scale_y <= source_height {
            full_elements.min(elements)
        } else {
            0
        };
        let mut dx = 0;
        #[cfg(target_arch = "x86_64")]
        if path == Simd::Avx2 && fast_2x2 {
            // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
            dx = unsafe {
                resize_area_fast_2x2_avx2(source, source_width, channels, sy0, row, full)
            };
        }
        let row_base = sy0 * source_width * channels;
        for element in dx..full {
            let base = row_base + xofs[element];
            if !sum_fits_i32 {
                let sum: i64 = ofs.iter().map(|&o| i64::from(source[base + o])).sum();
                row[element] = saturate_uchar_f32(sum as f32 * scale);
                continue;
            }
            let mut sum = 0i32;
            for &offset in &ofs {
                sum += i32::from(source[base + offset]);
            }
            row[element] = if fast_2x2 {
                ((sum + 2) >> 2) as u8
            } else {
                saturate_uchar_f32(sum as f32 * scale)
            };
        }
        // 右端や下端で元画像からはみ出す区画は、画像内の画素だけで平均する。
        for (element, target) in row.iter_mut().enumerate().skip(full) {
            let x0 = xofs[element];
            let mut sum = 0i64;
            let mut count = 0i64;
            for sy in 0..scale_y {
                if sy0 + sy >= source_height {
                    break;
                }
                let stride = (sy0 + sy) * source_width * channels;
                for sx in (0..scale_x * channels).step_by(channels) {
                    if x0 + sx >= source_width * channels {
                        break;
                    }
                    sum += i64::from(source[stride + x0 + sx]);
                    count += 1;
                }
            }
            *target = if count == 0 {
                0
            } else {
                saturate_uchar_f32(sum as f32 / count as f32)
            };
        }
    }
    Some(out)
}

/// [`resize_area_fast_path`] の2×2のAVX2経路。処理した出力のバイト数を返す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn resize_area_fast_2x2_avx2(
    source: &[u8],
    source_width: usize,
    channels: usize,
    sy0: usize,
    row: &mut [u8],
    full: usize,
) -> usize {
    use std::arch::x86_64::{
        _mm_cvtsi128_si32, _mm_loadu_si128, _mm_packus_epi16, _mm_setr_epi8, _mm_shuffle_epi8,
        _mm_srli_si128, _mm_storel_epi64, _mm_storeu_si128, _mm256_add_epi16, _mm256_and_si256,
        _mm256_castsi256_si128, _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_maddubs_epi16,
        _mm256_set_m128i, _mm256_set1_epi8, _mm256_set1_epi16, _mm256_setr_epi8,
        _mm256_shuffle_epi8, _mm256_srli_epi16,
    };
    debug_assert!((channels == 1 || channels == 3) && full <= row.len());
    if channels == 1 {
        let mask = _mm256_set1_epi16(0x00ff);
        let two = _mm256_set1_epi16(2);
        let mut dx = 0;
        while dx + 16 <= full {
            // SAFETY: `dx + 16 <= full` なので、2行の `2 * dx` からの32バイトは入力の行の中にある。
            unsafe {
                let row0 = source.as_ptr().add(sy0 * source_width * channels);
                let row1 = source.as_ptr().add((sy0 + 1) * source_width * channels);
                let out = row.as_mut_ptr();
                let r0 = _mm256_loadu_si256(row0.add(dx * 2).cast());
                let r1 = _mm256_loadu_si256(row1.add(dx * 2).cast());
                let s0 = _mm256_add_epi16(_mm256_srli_epi16(r0, 8), _mm256_and_si256(r0, mask));
                let s1 = _mm256_add_epi16(_mm256_srli_epi16(r1, 8), _mm256_and_si256(r1, mask));
                let sum = _mm256_add_epi16(s0, s1);
                let rounded = _mm256_srli_epi16(_mm256_add_epi16(sum, two), 2);
                let packed = _mm_packus_epi16(
                    _mm256_castsi256_si128(rounded),
                    _mm256_extracti128_si256(rounded, 1),
                );
                _mm_storeu_si128(out.add(dx).cast(), packed);
            }
            dx += 16;
        }
        dx
    } else {
        let mask = _mm256_setr_epi8(
            0, 3, 1, 4, 2, 5, 6, 9, 7, 10, 8, 11, -1, -1, -1, -1, 0, 3, 1, 4, 2, 5, 6, 9, 7, 10, 8,
            11, -1, -1, -1, -1,
        );
        let ones = _mm256_set1_epi8(1);
        let two = _mm256_set1_epi16(2);
        let compact_mask = _mm_setr_epi8(0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, -1, -1, -1, -1);
        let mut dx = 0;
        while dx + 14 <= full {
            let offset = dx * 2;
            // SAFETY: `dx + 14 <= full` なので、2行の `2 * dx` と `2 * dx + 12` からの16バイトは行の中にある。
            unsafe {
                let row0 = source.as_ptr().add(sy0 * source_width * channels);
                let row1 = source.as_ptr().add((sy0 + 1) * source_width * channels);
                let out = row.as_mut_ptr();
                let a = _mm256_set_m128i(
                    _mm_loadu_si128(row0.add(offset + 12).cast()),
                    _mm_loadu_si128(row0.add(offset).cast()),
                );
                let b = _mm256_set_m128i(
                    _mm_loadu_si128(row1.add(offset + 12).cast()),
                    _mm_loadu_si128(row1.add(offset).cast()),
                );
                let sa = _mm256_maddubs_epi16(_mm256_shuffle_epi8(a, mask), ones);
                let sb = _mm256_maddubs_epi16(_mm256_shuffle_epi8(b, mask), ones);
                let sum = _mm256_add_epi16(sa, sb);
                let rounded = _mm256_srli_epi16(_mm256_add_epi16(sum, two), 2);
                let packed = _mm_packus_epi16(
                    _mm256_castsi256_si128(rounded),
                    _mm256_extracti128_si256(rounded, 1),
                );
                let compact = _mm_shuffle_epi8(packed, compact_mask);
                _mm_storel_epi64(out.add(dx).cast(), compact);
                let high = _mm_cvtsi128_si32(_mm_srli_si128(compact, 8));
                out.add(dx + 8).cast::<i32>().write_unaligned(high);
            }
            dx += 12;
        }
        dx
    }
}

/// 出力の画素が読む元の位置と重み（`DecimateAlpha`）。
struct Tap {
    di: usize,
    si: usize,
    alpha: f32,
}

/// 縮小の重みの表を作る（`computeResizeAreaTab`）。
fn area_taps(source: usize, destination: usize, channels: usize, scale: f64) -> Vec<Tap> {
    let mut taps = Vec::with_capacity(source * 2);
    for dx in 0..destination {
        let fsx1 = dx as f64 * scale;
        let fsx2 = fsx1 + scale;
        let cell_width = scale.min(source as f64 - fsx1);
        let mut sx1 = fsx1.ceil() as i64;
        let mut sx2 = fsx2.floor() as i64;
        sx2 = sx2.min(source as i64 - 1);
        sx1 = sx1.min(sx2);
        if sx1 as f64 - fsx1 > 1e-3 {
            taps.push(Tap {
                di: dx * channels,
                si: (sx1 as usize - 1) * channels,
                alpha: ((sx1 as f64 - fsx1) / cell_width) as f32,
            });
        }
        for sx in sx1..sx2 {
            taps.push(Tap {
                di: dx * channels,
                si: sx as usize * channels,
                alpha: (1.0 / cell_width) as f32,
            });
        }
        if fsx2 - sx2 as f64 > 1e-3 {
            taps.push(Tap {
                di: dx * channels,
                si: sx2 as usize * channels,
                alpha: ((fsx2 - sx2 as f64).min(1.0).min(cell_width) / cell_width) as f32,
            });
        }
    }
    taps
}

/// 整数倍でない縮小（`resizeArea_`）。横と縦の重みの表を掛ける。
fn resize_area(
    image: Image8<'_>,
    width: usize,
    height: usize,
    scale_x: f64,
    scale_y: f64,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let x_taps = area_taps(source_width, width, channels, scale_x);
    let y_taps = area_taps(source_height, height, 1, scale_y);
    let elements = width * channels;
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let mut sum = vec![0.0f32; elements];
    let mut buffer = vec![0.0f32; elements];
    let mut next = 0;
    for dy in 0..height {
        sum.fill(0.0);
        while next < y_taps.len() && y_taps[next].di == dy {
            let beta = y_taps[next].alpha;
            let source_row = y_taps[next].si * source_width * channels;
            buffer.fill(0.0);
            for tap in &x_taps {
                for channel in 0..channels {
                    buffer[tap.di + channel] +=
                        f32::from(source[source_row + tap.si + channel]) * tap.alpha;
                }
            }
            for (total, value) in sum.iter_mut().zip(&buffer) {
                *total += beta * value;
            }
            next += 1;
        }
        let row = &mut out.data_mut()[dy * elements..(dy + 1) * elements];
        for (target, &value) in row.iter_mut().zip(&sum) {
            *target = saturate_uchar_f32(value);
        }
    }
    Some(out)
}

/// 双線形と3次畳み込みの共通の手順（`resize` の一般の経路と `resizeGeneric_Invoker`）。
///
/// 横方向を先に整数で求め、その結果を縦方向に足してから固定小数点の桁を戻す。分けて求めるのはOpenCVと同じ。
/// 双線形は途中で切り捨てるので、2次元の積を1回で足すと丸めが変わる。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn resize_generic(
    image: Image8<'_>,
    width: usize,
    height: usize,
    scale_x: f64,
    scale_y: f64,
    inv_scale_x: f64,
    inv_scale_y: f64,
    area_mode: bool,
    ksize: usize,
    path: Simd,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let ksize2 = ksize / 2;
    let mut xofs = vec![0i64; width];
    let mut alpha = vec![0i16; width * ksize];
    for dx in 0..width {
        let (mut sx, mut fx) = source_position(dx, scale_x, inv_scale_x, area_mode);
        if ksize == 2 {
            // 双線形は画素の外を読まないよう、位置と端数を端の画素に寄せる（OpenCVの `resize`）。
            if sx < 0 {
                fx = 0.0;
                sx = 0;
            }
            if sx >= source_width as i64 - 1 {
                fx = 0.0;
                sx = source_width as i64 - 1;
            }
        }
        xofs[dx] = sx;
        let coefficients = coefficients(fx, ksize);
        for k in 0..ksize {
            alpha[dx * ksize + k] = fixed_coefficient(coefficients[k]);
        }
    }
    let mut yofs = vec![0i64; height];
    let mut beta = vec![0i16; height * ksize];
    for dy in 0..height {
        let (sy, fy) = source_position(dy, scale_y, inv_scale_y, area_mode);
        yofs[dy] = sy;
        let coefficients = coefficients(fy, ksize);
        for k in 0..ksize {
            beta[dy * ksize + k] = fixed_coefficient(coefficients[k]);
        }
    }

    let elements = width * channels;
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let mut rows = vec![vec![0i32; elements]; ksize];
    let mut row_source = vec![usize::MAX; ksize];
    for dy in 0..height {
        let sy0 = yofs[dy];
        for k in 0..ksize {
            let sy =
                (sy0 - ksize2 as i64 + 1 + k as i64).clamp(0, source_height as i64 - 1) as usize;
            // 直前に求めた行を使い回す（OpenCVの `prev_sy` と同じ）。
            // 探すのは `k` 以降の枠だけで、見つけた行は `k` の枠へ写す。
            match (k..ksize).find(|&slot| row_source[slot] == sy) {
                Some(slot) => {
                    if slot > k {
                        let (before, after) = rows.split_at_mut(slot);
                        before[k].copy_from_slice(&after[0]);
                    }
                }
                None => horizontal_row(
                    &mut rows[k],
                    source,
                    source_width,
                    channels,
                    sy,
                    &xofs,
                    &alpha,
                    ksize,
                ),
            }
            row_source[k] = sy;
        }
        let row = &mut out.data_mut()[dy * elements..(dy + 1) * elements];
        if ksize == 2 {
            for (element, target) in row.iter_mut().enumerate() {
                // OpenCVの双線形の8ビットの縦は、16ビットに縮めてから掛け、4ビット戻す（丸めが別）。
                let first = (rows[0][element] >> 4) * i32::from(beta[dy * 2]);
                let second = (rows[1][element] >> 4) * i32::from(beta[dy * 2 + 1]);
                let sum = (first >> 16) + (second >> 16);
                *target = ((sum + 2) >> 2).clamp(0, 255) as u8;
            }
        } else {
            let beta_row = [
                beta[dy * 4],
                beta[dy * 4 + 1],
                beta[dy * 4 + 2],
                beta[dy * 4 + 3],
            ];
            #[cfg(target_arch = "x86_64")]
            if path == Simd::Avx2 {
                // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
                unsafe {
                    vertical_cubic_avx2(
                        [&rows[0][..], &rows[1][..], &rows[2][..], &rows[3][..]],
                        &beta_row,
                        row,
                    );
                }
            } else {
                vertical_cubic_scalar(
                    [&rows[0][..], &rows[1][..], &rows[2][..], &rows[3][..]],
                    &beta_row,
                    row,
                );
            }
            #[cfg(not(target_arch = "x86_64"))]
            vertical_cubic_scalar(
                [&rows[0][..], &rows[1][..], &rows[2][..], &rows[3][..]],
                &beta_row,
                row,
            );
        }
    }
    Some(out)
}

/// 3次畳み込みの縦の重み（`VResizeCubicVec_32s8u` の `beta * scale`）。
fn cubic_vertical_weights(beta: &[i16; 4]) -> [f32; 4] {
    let scale = 1.0f32 / (COEF_SCALE * COEF_SCALE);
    [
        f32::from(beta[0]) * scale,
        f32::from(beta[1]) * scale,
        f32::from(beta[2]) * scale,
        f32::from(beta[3]) * scale,
    ]
}

/// 3次畳み込みの縦方向の補間。8要素の組はOpenCVの `VResizeCubicVec_32s8u` と同じ浮動小数点の式、
/// 残りは `FixedPtCast` と同じ整数の式で求める。
fn vertical_cubic_scalar(rows: [&[i32]; 4], beta: &[i16; 4], target: &mut [u8]) {
    let [b0, b1, b2, b3] = cubic_vertical_weights(beta);
    let full = target.len() / 8 * 8;
    for (index, target) in target[..full].iter_mut().enumerate() {
        let s0 = rows[0][index] as f32;
        let s1 = rows[1][index] as f32;
        let s2 = rows[2][index] as f32;
        let s3 = rows[3][index] as f32;
        let value = (s0 * b0) + ((s1 * b1) + ((s2 * b2) + (s3 * b3)));
        let rounded = value.round_ties_even();
        *target = rounded.clamp(0.0, 255.0) as u8;
    }
    for index in full..target.len() {
        target[index] = vertical_cubic_integer(rows, beta, index);
    }
}

/// 3次畳み込みの縦方向の残りの要素。`FixedPtCast<int, uchar, INTER_RESIZE_COEF_BITS * 2>` と同じ丸めと飽和。
fn vertical_cubic_integer(rows: [&[i32]; 4], beta: &[i16; 4], index: usize) -> u8 {
    let value = rows[0][index]
        .wrapping_mul(i32::from(beta[0]))
        .wrapping_add(rows[1][index].wrapping_mul(i32::from(beta[1])))
        .wrapping_add(rows[2][index].wrapping_mul(i32::from(beta[2])))
        .wrapping_add(rows[3][index].wrapping_mul(i32::from(beta[3])))
        .wrapping_add(1 << 21)
        >> 22;
    value.clamp(0, 255) as u8
}

/// [`vertical_cubic_scalar`] のAVX2経路。`VResizeCubicVec_32s8u` と同じ形で、8要素ずつ求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn vertical_cubic_avx2(rows: [&[i32]; 4], beta: &[i16; 4], target: &mut [u8]) {
    use std::arch::x86_64::{
        _mm_packus_epi16, _mm_packus_epi32, _mm_storel_epi64, _mm256_add_ps,
        _mm256_castsi256_si128, _mm256_cvtepi32_ps, _mm256_cvtps_epi32, _mm256_extracti128_si256,
        _mm256_loadu_si256, _mm256_mul_ps, _mm256_set1_ps,
    };
    let [b0, b1, b2, b3] = cubic_vertical_weights(beta);
    let b0 = _mm256_set1_ps(b0);
    let b1 = _mm256_set1_ps(b1);
    let b2 = _mm256_set1_ps(b2);
    let b3 = _mm256_set1_ps(b3);
    let length = target.len();
    let full = length / 8 * 8;
    let mut index = 0;
    while index < full {
        // SAFETY: `index + 8 <= length` なので、4本の行と出力の8要素はどれも範囲内。
        unsafe {
            let s0 = _mm256_cvtepi32_ps(_mm256_loadu_si256(rows[0].as_ptr().add(index).cast()));
            let s1 = _mm256_cvtepi32_ps(_mm256_loadu_si256(rows[1].as_ptr().add(index).cast()));
            let s2 = _mm256_cvtepi32_ps(_mm256_loadu_si256(rows[2].as_ptr().add(index).cast()));
            let s3 = _mm256_cvtepi32_ps(_mm256_loadu_si256(rows[3].as_ptr().add(index).cast()));
            let value = _mm256_add_ps(
                _mm256_mul_ps(s0, b0),
                _mm256_add_ps(
                    _mm256_mul_ps(s1, b1),
                    _mm256_add_ps(_mm256_mul_ps(s2, b2), _mm256_mul_ps(s3, b3)),
                ),
            );
            let rounded = _mm256_cvtps_epi32(value);
            let packed16 = _mm_packus_epi32(
                _mm256_castsi256_si128(rounded),
                _mm256_extracti128_si256(rounded, 1),
            );
            let packed8 = _mm_packus_epi16(packed16, packed16);
            _mm_storel_epi64(target.as_mut_ptr().add(index).cast(), packed8);
        }
        index += 8;
    }
    for index in full..length {
        target[index] = vertical_cubic_integer(rows, beta, index);
    }
}

/// 出力の `index` が読む元の位置と、その端数。OpenCVの `resize` の座標の取り方。
fn source_position(index: usize, scale: f64, inv_scale: f64, area_mode: bool) -> (i64, f32) {
    if !area_mode {
        let fx = ((index as f64 + 0.5) * scale - 0.5) as f32;
        let sx = fx.floor() as i64;
        (sx, fx - sx as f32)
    } else {
        let sx = (index as f64 * scale).floor() as i64;
        let fx = ((index + 1) as f64 - (sx + 1) as f64 * inv_scale) as f32;
        let fx = if fx <= 0.0 { 0.0 } else { fx - fx.floor() };
        (sx, fx)
    }
}

/// 補間の係数（`interpolateCubic` と `interpolateLinear`）。
fn coefficients(x: f32, ksize: usize) -> [f32; 4] {
    let mut coefficients = [0.0f32; 4];
    if ksize == 4 {
        const A: f32 = -0.75;
        coefficients[0] = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
        coefficients[1] = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
        coefficients[2] = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
        coefficients[3] = 1.0 - coefficients[0] - coefficients[1] - coefficients[2];
    } else {
        coefficients[0] = 1.0 - x;
        coefficients[1] = x;
    }
    coefficients
}

/// 係数を固定小数点の `short` にする（`saturate_cast<short>(c * INTER_RESIZE_COEF_SCALE)`）。
fn fixed_coefficient(value: f32) -> i16 {
    let scaled = (value * COEF_SCALE).round_ties_even();
    scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// 元の1行を横方向に補間して `row` に書き込む（`HResizeCubic`・`HResizeLinear`）。
///
/// 端の外を読む所は、端の画素を複製する（OpenCVが添字を画像の中へ寄せるのと同じ）。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
#[expect(
    unsafe_code,
    reason = "3次畳み込みの内側の画素は4つの添字が元の行の範囲内であるため、境界の検査を省く"
)]
fn horizontal_row(
    row: &mut [i32],
    source: &[u8],
    source_width: usize,
    channels: usize,
    sy: usize,
    xofs: &[i64],
    alpha: &[i16],
    ksize: usize,
) {
    let ksize2 = ksize / 2;
    let base = sy * source_width * channels;
    let source_row = &source[base..base + source_width * channels];
    let last = source_width as i64 - 1;
    if ksize == 4 {
        for (dx, &sx) in xofs.iter().enumerate() {
            let a0 = i32::from(alpha[dx * 4]);
            let a1 = i32::from(alpha[dx * 4 + 1]);
            let a2 = i32::from(alpha[dx * 4 + 2]);
            let a3 = i32::from(alpha[dx * 4 + 3]);
            if sx >= 1 && sx + 2 <= last {
                let left = (sx - 1) as usize * channels;
                // SAFETY: `sx >= 1 && sx + 2 <= last` なので、`sx - 1` から `sx + 2` までの4画素は入力行の範囲内。
                // `row` は `xofs.len() * channels` 要素で `dx < xofs.len()` なので、出力先の画素も範囲内。
                unsafe {
                    let input = source_row.as_ptr().add(left);
                    let output = row.as_mut_ptr().add(dx * channels);
                    for channel in 0..channels {
                        let at = input.add(channel);
                        *output.add(channel) = i32::from(*at) * a0
                            + i32::from(*at.add(channels)) * a1
                            + i32::from(*at.add(2 * channels)) * a2
                            + i32::from(*at.add(3 * channels)) * a3;
                    }
                }
            } else {
                let output = &mut row[dx * channels..(dx + 1) * channels];
                for channel in 0..channels {
                    let mut sum = 0i32;
                    for k in 0..4 {
                        let column = (sx + k as i64 - 1).clamp(0, last) as usize;
                        sum += i32::from(source_row[column * channels + channel])
                            * i32::from(alpha[dx * 4 + k]);
                    }
                    output[channel] = sum;
                }
            }
        }
    } else {
        for (dx, &sx) in xofs.iter().enumerate() {
            for channel in 0..channels {
                let mut sum = 0i32;
                for k in 0..ksize {
                    let column = (sx + k as i64 - ksize2 as i64 + 1).clamp(0, last) as usize;
                    let value = i32::from(source_row[column * channels + channel]);
                    sum += value * i32::from(alpha[dx * ksize + k]);
                }
                row[dx * channels + channel] = sum;
            }
        }
    }
}

/// `f32` を `u8` にする（`saturate_cast<uchar>(float)`）。ちょうどの `.5` は偶数に丸める。
fn saturate_uchar_f32(value: f32) -> u8 {
    let rounded = value.round_ties_even();
    if rounded <= 0.0 {
        0
    } else if rounded >= 255.0 {
        255
    } else {
        rounded as u8
    }
}

/// `f64` を `i32` にする（`saturate_cast<int>(double)`）。
fn saturate_int(value: f64) -> i32 {
    let rounded = value.round_ties_even();
    if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        rounded as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    #[test]
    fn the_cubic_paths_agree() {
        for &(source_width, source_height, width, height) in &[
            (64usize, 48usize, 32usize, 24usize),
            (41, 29, 57, 43),
            (120, 90, 30, 30),
            (25, 17, 5, 4),
            (17, 13, 33, 27),
        ] {
            for channels in [Channels::One, Channels::Three] {
                let count = source_width * source_height * channels.count();
                let mut seed = source_width as u64 * 37 + channels.count() as u64;
                let data: Vec<u8> = (0..count)
                    .map(|_| {
                        seed = seed
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        (seed >> 33) as u8
                    })
                    .collect();
                let image = Image8::new(&data, source_width, source_height, channels)
                    .expect("a valid image");
                let expected = resize_path(image, width, height, Interpolation::Cubic, Simd::None)
                    .expect("cv resizes");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    let actual = resize_path(image, width, height, Interpolation::Cubic, path)
                        .expect("cv resizes");
                    assert_eq!(
                        actual.data(),
                        expected.data(),
                        "{source_width}x{source_height} -> {width}x{height} x{} {path:?}",
                        channels.count()
                    );
                }
            }
        }
    }

    #[test]
    fn the_area_paths_agree() {
        for &(source_width, source_height, width, height) in &[
            (64usize, 48usize, 32usize, 24usize),
            (96, 64, 32, 16),
            (120, 90, 30, 30),
            (36, 36, 12, 12),
            (25, 17, 5, 4),
            (37, 29, 18, 14),
        ] {
            for channels in [Channels::One, Channels::Three] {
                let count = source_width * source_height * channels.count();
                let mut seed = source_width as u64 * 31 + channels.count() as u64;
                let data: Vec<u8> = (0..count)
                    .map(|_| {
                        seed = seed
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        (seed >> 33) as u8
                    })
                    .collect();
                let image = Image8::new(&data, source_width, source_height, channels)
                    .expect("a valid image");
                let expected = resize_path(image, width, height, Interpolation::Area, Simd::None)
                    .expect("cv resizes");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    let actual = resize_path(image, width, height, Interpolation::Area, path)
                        .expect("cv resizes");
                    assert_eq!(
                        actual.data(),
                        expected.data(),
                        "{source_width}x{source_height} -> {width}x{height} x{} {path:?}",
                        channels.count()
                    );
                }
            }
        }
    }
}
