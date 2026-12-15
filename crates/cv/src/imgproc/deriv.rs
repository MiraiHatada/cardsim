// OpenCV 4.14.0の `modules/imgproc/src/deriv.cpp`・`modules/imgproc/src/filter.simd.hpp` をRustへ移し、
// 変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
//                        Intel License Agreement
//                For Open Source Computer Vision Library
//
// Copyright (C) 2000, Intel Corporation, all rights reserved.
// Copyright (C) 2014, Itseez, Inc, all rights reserved.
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
//   * The name of Intel Corporation may not be used to endorse or promote products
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
//! Sobelフィルターによる微分（OpenCVの `Sobel`）。
//!
//! 8ビットの1チャンネル画像から `f32` の1チャンネル画像を返す。
//! `(dx, dy)` は `(1, 0)` または `(0, 1)`。`ksize` は3、`scale` は1、`delta` は0。端は `BORDER_REFLECT_101`。
//!
//! OpenCVの `sepFilter2D` と同様に、横方向の中間結果を核の高さ（3行）分だけリングバッファに保持する。

use crate::core::reflect101;
use crate::simd::Simd;
use crate::{Image8, ImageF32Buf};

/// 微分する向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Derivative {
    /// `dx = 1`、`dy = 0`。横の変化を取る。
    X,
    /// `dx = 0`、`dy = 1`。縦の変化を取る。
    Y,
}

/// Sobelの微分。1チャンネルでなければ `None`。
pub fn sobel(image: Image8<'_>, direction: Derivative) -> Option<ImageF32Buf> {
    sobel_path(image, direction, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn sobel_path(image: Image8<'_>, direction: Derivative, path: Simd) -> Option<ImageF32Buf> {
    if image.channels_count() != 1 {
        return None;
    }
    let pixels = image.width().checked_mul(image.height())?;
    crate::checked_allocation::<i32>(pixels)?;
    crate::checked_allocation::<f32>(pixels)?;
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { sobel_avx2(image, direction) });
    }
    let _ = path;
    Some(sobel_scalar(image, direction))
}

fn sobel_scalar(image: Image8<'_>, direction: Derivative) -> ImageF32Buf {
    let width = image.width();
    let height = image.height();
    let source = image.data();
    let mut left = Vec::with_capacity(width);
    let mut right = Vec::with_capacity(width);
    for x in 0..width {
        left.push(reflect101(x as isize - 1, width));
        right.push(reflect101(x as isize + 1, width));
    }
    let mut above = Vec::with_capacity(height);
    let mut below = Vec::with_capacity(height);
    for y in 0..height {
        above.push(reflect101(y as isize - 1, height));
        below.push(reflect101(y as isize + 1, height));
    }
    // 横方向に畳み込む。微分の核は `[-1 0 1]`、平滑化の核は `[1 2 1]`。
    let mut horizontal = vec![0i32; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            horizontal[row + x] = match direction {
                Derivative::X => {
                    i32::from(source[row + right[x]]) - i32::from(source[row + left[x]])
                }
                Derivative::Y => {
                    i32::from(source[row + left[x]])
                        + 2 * i32::from(source[row + x])
                        + i32::from(source[row + right[x]])
                }
            };
        }
    }
    // 横方向の結果を縦方向に畳み込む。
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let value = match direction {
                Derivative::X => {
                    horizontal[above[y] * width + x]
                        + 2 * horizontal[y * width + x]
                        + horizontal[below[y] * width + x]
                }
                Derivative::Y => {
                    horizontal[below[y] * width + x] - horizontal[above[y] * width + x]
                }
            };
            data.push(value as f32);
        }
    }
    ImageF32Buf::from_vec(data, width, height).expect("the result has the image's shape")
}

/// [`sobel_path`] のAVX2経路。横方向は16画素ずつ計算し、縦方向の結果は8画素ずつ書き込む。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn sobel_avx2(image: Image8<'_>, direction: Derivative) -> ImageF32Buf {
    use std::arch::x86_64::{
        _mm256_add_epi16, _mm256_castsi256_si128, _mm256_cvtepi16_epi32, _mm256_cvtepi32_ps,
        _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_slli_epi16, _mm256_sub_epi16,
    };
    let width = image.width();
    let height = image.height();
    let source = image.data();
    let mut left = Vec::with_capacity(width);
    let mut right = Vec::with_capacity(width);
    for x in 0..width {
        left.push(reflect101(x as isize - 1, width));
        right.push(reflect101(x as isize + 1, width));
    }
    let mut above = Vec::with_capacity(height);
    let mut below = Vec::with_capacity(height);
    for y in 0..height {
        above.push(reflect101(y as isize - 1, height));
        below.push(reflect101(y as isize + 1, height));
    }
    // 元画像の行番号を記録して横方向の中間結果を再利用する。
    let mut ring: [Vec<i16>; 3] = [vec![0i16; width], vec![0i16; width], vec![0i16; width]];
    let mut ring_row = [usize::MAX; 3];
    let mut data = crate::OutputBuffer::new(width * height);
    let output: *mut f32 = data.as_mut_ptr();
    // SAFETY: AVX2の組み込み関数を呼ぶ。`ensure_horizontal` が行を用意してから、横幅の範囲で読む。
    unsafe {
        for y in 0..height {
            let slots = [
                ensure_horizontal(&mut ring, &mut ring_row, source, width, above[y], direction),
                ensure_horizontal(&mut ring, &mut ring_row, source, width, y, direction),
                ensure_horizontal(&mut ring, &mut ring_row, source, width, below[y], direction),
            ];
            let target = y * width;
            let mut x = 0;
            while x + 32 <= width {
                let above_low = _mm256_loadu_si256(ring[slots[0]][x..].as_ptr().cast());
                let center_low = _mm256_loadu_si256(ring[slots[1]][x..].as_ptr().cast());
                let below_low = _mm256_loadu_si256(ring[slots[2]][x..].as_ptr().cast());
                let above_high = _mm256_loadu_si256(ring[slots[0]][x + 16..].as_ptr().cast());
                let center_high = _mm256_loadu_si256(ring[slots[1]][x + 16..].as_ptr().cast());
                let below_high = _mm256_loadu_si256(ring[slots[2]][x + 16..].as_ptr().cast());
                let (value_low, value_high) = match direction {
                    Derivative::X => (
                        _mm256_add_epi16(
                            above_low,
                            _mm256_add_epi16(_mm256_slli_epi16(center_low, 1), below_low),
                        ),
                        _mm256_add_epi16(
                            above_high,
                            _mm256_add_epi16(_mm256_slli_epi16(center_high, 1), below_high),
                        ),
                    ),
                    Derivative::Y => (
                        _mm256_sub_epi16(below_low, above_low),
                        _mm256_sub_epi16(below_high, above_high),
                    ),
                };
                let low = _mm256_cvtepi16_epi32(_mm256_castsi256_si128(value_low));
                let high = _mm256_cvtepi16_epi32(_mm256_extracti128_si256(value_low, 1));
                store_f32x8(output.add(y * width + x), _mm256_cvtepi32_ps(low));
                store_f32x8(output.add(y * width + x + 8), _mm256_cvtepi32_ps(high));
                let low = _mm256_cvtepi16_epi32(_mm256_castsi256_si128(value_high));
                let high = _mm256_cvtepi16_epi32(_mm256_extracti128_si256(value_high, 1));
                store_f32x8(output.add(y * width + x + 16), _mm256_cvtepi32_ps(low));
                store_f32x8(output.add(y * width + x + 24), _mm256_cvtepi32_ps(high));
                x += 32;
            }
            while x + 16 <= width {
                let above_value = _mm256_loadu_si256(ring[slots[0]][x..].as_ptr().cast());
                let center_value = _mm256_loadu_si256(ring[slots[1]][x..].as_ptr().cast());
                let below_value = _mm256_loadu_si256(ring[slots[2]][x..].as_ptr().cast());
                let value = match direction {
                    Derivative::X => _mm256_add_epi16(
                        above_value,
                        _mm256_add_epi16(_mm256_slli_epi16(center_value, 1), below_value),
                    ),
                    Derivative::Y => _mm256_sub_epi16(below_value, above_value),
                };
                let low = _mm256_cvtepi16_epi32(_mm256_castsi256_si128(value));
                let high = _mm256_cvtepi16_epi32(_mm256_extracti128_si256(value, 1));
                store_f32x8(output.add(y * width + x), _mm256_cvtepi32_ps(low));
                store_f32x8(output.add(y * width + x + 8), _mm256_cvtepi32_ps(high));
                x += 16;
            }
            for column in x..width {
                let value = match direction {
                    Derivative::X => {
                        i32::from(ring[slots[0]][column])
                            + 2 * i32::from(ring[slots[1]][column])
                            + i32::from(ring[slots[2]][column])
                    }
                    Derivative::Y => {
                        i32::from(ring[slots[2]][column]) - i32::from(ring[slots[0]][column])
                    }
                } as f32;
                output.add(target + column).write(value);
            }
        }
    }
    // SAFETY: 各行のベクトルのループが `x` までを書き、残りを添字のループが横幅の末尾まで書く。
    // 書き込みは `width * height` 個すべてを覆う。
    let data = unsafe { data.into_vec() };
    ImageF32Buf::from_vec(data, width, height).expect("the result has the image's shape")
}

/// `f32` を8個書き込む。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn store_f32x8(pointer: *mut f32, value: std::arch::x86_64::__m256) {
    use std::arch::x86_64::_mm256_storeu_ps;
    // SAFETY: 呼び出し側は `pointer` から `f32` を8個書き込めることを保証する。
    unsafe {
        _mm256_storeu_ps(pointer, value);
    }
}

/// 横方向の結果をリングの行に用意し、その行の場所を返す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn ensure_horizontal(
    ring: &mut [Vec<i16>; 3],
    ring_row: &mut [usize; 3],
    source: &[u8],
    width: usize,
    row: usize,
    direction: Derivative,
) -> usize {
    use std::arch::x86_64::{
        _mm_loadu_si128, _mm256_add_epi16, _mm256_cvtepu8_epi16, _mm256_slli_epi16,
        _mm256_storeu_si256, _mm256_sub_epi16,
    };
    let slot = row % 3;
    if ring_row[slot] == row {
        return slot;
    }
    let row_source = &source[row * width..(row + 1) * width];
    let target = &mut ring[slot];
    let mut x = 1;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が行の横幅の範囲を確かめている。
    unsafe {
        while x + 16 < width {
            let left_value =
                _mm256_cvtepu8_epi16(_mm_loadu_si128(row_source[x - 1..].as_ptr().cast()));
            let center_value =
                _mm256_cvtepu8_epi16(_mm_loadu_si128(row_source[x..].as_ptr().cast()));
            let right_value =
                _mm256_cvtepu8_epi16(_mm_loadu_si128(row_source[x + 1..].as_ptr().cast()));
            let value = match direction {
                Derivative::X => _mm256_sub_epi16(right_value, left_value),
                Derivative::Y => _mm256_add_epi16(
                    _mm256_add_epi16(left_value, right_value),
                    _mm256_slli_epi16(center_value, 1),
                ),
            };
            _mm256_storeu_si256(target[x..].as_mut_ptr().cast(), value);
            x += 16;
        }
    }
    // ベクトルで処理しない先頭画素と行末の残りだけを個別に書き込む。
    target[0] = match direction {
        Derivative::X => {
            i16::from(row_source[reflect101(1, width)])
                - i16::from(row_source[reflect101(-1, width)])
        }
        Derivative::Y => {
            i16::from(row_source[reflect101(-1, width)])
                + 2 * i16::from(row_source[0])
                + i16::from(row_source[reflect101(1, width)])
        }
    };
    for column in x..width {
        let left_column = reflect101(column as isize - 1, width);
        let right_column = reflect101(column as isize + 1, width);
        target[column] = match direction {
            Derivative::X => {
                i16::from(row_source[right_column]) - i16::from(row_source[left_column])
            }
            Derivative::Y => {
                i16::from(row_source[left_column])
                    + 2 * i16::from(row_source[column])
                    + i16::from(row_source[right_column])
            }
        };
    }
    ring_row[slot] = row;
    slot
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    #[test]
    fn the_sobel_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            for direction in [Derivative::X, Derivative::Y] {
                let expected = sobel_path(image, direction, Simd::None).expect("cv differentiates");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    assert_eq!(
                        sobel_path(image, direction, path),
                        Some(expected.clone()),
                        "{width}x{height} {direction:?} {path:?}"
                    );
                }
            }
        }
    }
}
