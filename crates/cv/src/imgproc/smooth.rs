// OpenCV 4.14.0の `modules/imgproc/src/smooth.dispatch.cpp`・`smooth.simd.hpp`・`filter.simd.hpp`・`fixedpoint.inl.hpp` をRustへ移し、変更を加えたもの。
// OpenCVの部分の条件はApache-2.0。
// 元の著作権の表示：
//
// `smooth.dispatch.cpp`・`smooth.simd.hpp`：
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
// Copyright (C) 2025, Advanced Micro Devices, all rights reserved.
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
//
// `fixedpoint.inl.hpp`：
// // This file is part of OpenCV project.
// // It is subject to the license terms in the LICENSE file found in the top-level directory
// // of this distribution and at http://opencv.org/license.html.
// //
// // Copyright (C) 2017, Intel Corporation, all rights reserved.
// // Third party copyrights are property of their respective owners.
//! ガウスぼかし（OpenCVの `GaussianBlur`）。
//!
//! 8ビットと `f32` の1チャンネル画像を扱う。核の大きさを指定するか、`(0, 0)` を渡して標準偏差から求める。
//! `sigma_y` が0以下なら `sigma_x` を使う。端は `BORDER_REFLECT_101`。
//! 8ビット画像にはOpenCVと同じ固定小数点の経路を使う。核の小数部は8ビット。
//! 標準偏差が非有限なら、核の大きさを指定していても `None`。

use crate::core::reflect101;
use crate::simd::Simd;
use crate::{Image8, Image8Buf, ImageF32, ImageF32Buf};

/// 8ビットの1チャンネル画像をぼかす。チャンネル数が1でないか、いずれかの標準偏差が非有限なら `None`。
pub fn gaussian_blur(
    image: Image8<'_>,
    ksize: (usize, usize),
    sigma_x: f64,
    sigma_y: f64,
) -> Option<Image8Buf> {
    gaussian_blur_path(image, ksize, sigma_x, sigma_y, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn gaussian_blur_path(
    image: Image8<'_>,
    ksize: (usize, usize),
    sigma_x: f64,
    sigma_y: f64,
    path: Simd,
) -> Option<Image8Buf> {
    if image.channels_count() != 1 {
        return None;
    }
    let (width, height) = (image.width(), image.height());
    let pixels = width.checked_mul(height)?;
    crate::checked_allocation::<u32>(pixels)?;
    crate::checked_allocation::<u8>(pixels)?;
    let (kx, ky) = kernels(width, height, ksize, sigma_x, sigma_y, 3)?;
    let kx = fixed_kernel(&kx);
    let ky = fixed_kernel(&ky);
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && width >= 16 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { gaussian_blur_avx2(image.data(), width, height, &kx, &ky) });
    }
    let _ = path;
    gaussian_blur_scalar(image.data(), width, height, &kx, &ky)
}

#[expect(
    unsafe_code,
    reason = "全要素を書いてから出力の `Vec` の長さを設定する"
)]
fn gaussian_blur_scalar(
    source: &[u8],
    width: usize,
    height: usize,
    kx: &[u16],
    ky: &[u16],
) -> Option<Image8Buf> {
    let half_width = kx.len() / 2;
    let half_height = ky.len() / 2;
    let mut horizontal = vec![0u32; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut sum = 0u32;
            if x >= half_width && x + half_width < width {
                let start = row + x - half_width;
                for (index, &weight) in kx.iter().enumerate() {
                    sum += u32::from(weight) * u32::from(source[start + index]);
                }
            } else {
                for (index, &weight) in kx.iter().enumerate() {
                    let source_x =
                        reflect101(x as isize + index as isize - half_width as isize, width);
                    sum += u32::from(weight) * u32::from(source[row + source_x]);
                }
            }
            horizontal[row + x] = sum;
        }
    }
    let mut data = crate::OutputBuffer::new(width * height);
    let spare = data.spare_capacity_mut();
    for y in 0..height {
        let inside = y >= half_height && y + half_height < height;
        for x in 0..width {
            let mut sum = 0u32;
            if inside {
                let start = (y - half_height) * width + x;
                for (index, &weight) in ky.iter().enumerate() {
                    sum += u32::from(weight) * horizontal[start + index * width];
                }
            } else {
                for (index, &weight) in ky.iter().enumerate() {
                    let source_y =
                        reflect101(y as isize + index as isize - half_height as isize, height);
                    sum += u32::from(weight) * horizontal[source_y * width + x];
                }
            }
            spare[y * width + x].write(((sum + 32768) >> 16).min(255) as u8);
        }
    }
    // SAFETY: 上のループが `y * width + x` のすべての画素を書く。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, width, height, crate::Channels::One)
}

/// [`gaussian_blur_path`] のAVX2経路。5×5の二項核は専用経路で16ビットのまま縦方向に集約できる。
/// それ以外の5×5は汎用の5×5経路、ほかの核はスカラー経路で処理する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn gaussian_blur_avx2(
    source: &[u8],
    width: usize,
    height: usize,
    kx: &[u16],
    ky: &[u16],
) -> Image8Buf {
    // 1-4-6-4-1の二項の核（小数部8ビットで [16, 64, 96, 64, 16]）は専用の形で回す。
    // OpenCVの `fixedSmoothInvoker` も、核が1-4-6-4-1で幅と高さが5より大きければ
    // `smooth5N14641`（列の帯を縦に回す形）をどの大きさでも選ぶ。
    const BINOMIAL: [u16; 5] = [16, 64, 96, 64, 16];
    if kx == &BINOMIAL[..] && ky == &BINOMIAL[..] && width > 5 && height > 5 {
        // SAFETY: 呼び出し元がAVX2の検出を確かめている。
        return unsafe { gaussian_blur_binomial_combined(source, width, height) };
    }
    if kx.len() != 5 || ky.len() != 5 {
        return gaussian_blur_scalar(source, width, height, kx, ky)
            .expect("the result has the image's shape");
    }
    // SAFETY: 呼び出し元がAVX2の検出を確かめている。
    unsafe { gaussian_blur_general_avx2(source, width, height, kx, ky) }
}

/// OpenCVの `smooth5N14641Impl` と同じ二項核の処理。32画素幅の帯ごとに、横方向の和を5行分レジスタに保持して縦に進む。
/// 帯に入らない列は1列ずつ、画像の上下端は2行ずつ別に処理する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn gaussian_blur_binomial_combined(source: &[u8], width: usize, height: usize) -> Image8Buf {
    let mut data = crate::OutputBuffer::new(width * height);
    let output = data.as_mut_ptr();
    // SAFETY: 上下2行と内側の行・列の書き込みが `width * height` 個すべてを覆う。
    unsafe {
        for y in (0..2).chain(height - 2..height) {
            binomial_row(source, output, width, height, y);
        }
        let inner_end = width - 2;
        let mut x = 2;
        // 帯はOpenCVの `VECSZ = VTraits<v_uint8>::vlanes()`（AVX2で32画素）と同じ幅。
        while x + 32 <= inner_end {
            binomial_band(source, output, width, x, height);
            x += 32;
        }
        // OpenCVのスカラー経路と同様に左右端と帯の端数は1列ずつ処理し、横方向の和を次の行に持ち越す。
        for column in (0..2).chain(x..inner_end).chain(inner_end..width) {
            binomial_inner_column(source, output, width, height, column);
        }
    }
    // SAFETY: 上の行と列の書き込みが `width * height` 個すべてを覆う。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, width, height, crate::Channels::One)
        .expect("the result has the image's shape")
}

/// 二項の5点の核で、横幅の内側の32画素の帯を、上下2行を除くすべての行について求める。
/// 縦は5行分の横の和をレジスタに持ち越し、新しい行の和だけを求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn binomial_band(source: &[u8], output: *mut u8, width: usize, x: usize, height: usize) {
    use std::arch::x86_64::{
        _mm256_packus_epi16, _mm256_permute4x64_epi64, _mm256_setzero_si256, _mm256_storeu_si256,
    };
    let mut horizontal = [[_mm256_setzero_si256(); 2]; 5];
    // SAFETY: 帯は左右の2列を除いた内側にあり、行は上下2行を除いた内側にある。
    unsafe {
        for (index, value) in horizontal.iter_mut().enumerate() {
            *value = binomial_horizontal_band(source.as_ptr().add(index * width), x);
        }
        for y in 2..height - 2 {
            let mut values = [_mm256_setzero_si256(); 2];
            for (lane, value) in values.iter_mut().enumerate() {
                *value = binomial_vertical([
                    horizontal[0][lane],
                    horizontal[1][lane],
                    horizontal[2][lane],
                    horizontal[3][lane],
                    horizontal[4][lane],
                ]);
            }
            let packed = _mm256_packus_epi16(values[0], values[1]);
            let ordered = _mm256_permute4x64_epi64(packed, 0xd8);
            _mm256_storeu_si256(output.add(y * width + x).cast(), ordered);
            if y + 1 < height - 2 {
                for index in 0..4 {
                    horizontal[index] = horizontal[index + 1];
                }
                horizontal[4] = binomial_horizontal_band(source.as_ptr().add((y + 3) * width), x);
            }
        }
    }
}

/// 1行分・32画素の横の和。二項の核 `[1, 4, 6, 4, 1]` を16ビットで求める。
/// 32バイトの読みを、OpenCVの `v_expand` と同じく16ビットの2本に分ける。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn binomial_horizontal_band(row: *const u8, x: usize) -> [std::arch::x86_64::__m256i; 2] {
    use std::arch::x86_64::{
        _mm256_castsi256_si128, _mm256_cvtepu8_epi16, _mm256_extracti128_si256, _mm256_loadu_si256,
        _mm256_setzero_si256,
    };
    let mut low_taps = [_mm256_setzero_si256(); 5];
    let mut high_taps = [_mm256_setzero_si256(); 5];
    // SAFETY: 帯は左右の2列を除いた内側にあり、各タップから32バイトを読める。
    unsafe {
        for (index, (low, high)) in low_taps.iter_mut().zip(high_taps.iter_mut()).enumerate() {
            let value = _mm256_loadu_si256(row.add(x + index - 2).cast());
            *low = _mm256_cvtepu8_epi16(_mm256_castsi256_si128(value));
            *high = _mm256_cvtepu8_epi16(_mm256_extracti128_si256(value, 1));
        }
    }
    // SAFETY: タップの和は16ビットの範囲に収まる。
    unsafe {
        [
            binomial_horizontal_sum(&low_taps),
            binomial_horizontal_sum(&high_taps),
        ]
    }
}

/// 上下2行のうち1行分を、横の和を5行求めてから縦に集約して書く。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn binomial_row(source: &[u8], output: *mut u8, width: usize, height: usize, y: usize) {
    use std::arch::x86_64::{
        _mm_packus_epi16, _mm_storeu_si128, _mm256_castsi256_si128, _mm256_extracti128_si256,
    };
    let rows = [
        reflect101(y as isize - 2, height),
        reflect101(y as isize - 1, height),
        y,
        reflect101(y as isize + 1, height),
        reflect101(y as isize + 2, height),
    ];
    // SAFETY: 行の範囲は `reflect101` が画像の中に収め、列の範囲は下のループの条件が見る。
    unsafe {
        for column in 0..2 {
            binomial_row_pixel(source, output, width, &rows, column);
        }
        let mut x = 2;
        while x + 18 <= width {
            let mut horizontal = [std::arch::x86_64::_mm256_setzero_si256(); 5];
            for (index, value) in horizontal.iter_mut().enumerate() {
                *value = binomial_horizontal(source.as_ptr().add(rows[index] * width), x);
            }
            let value = binomial_vertical(horizontal);
            let low = _mm256_castsi256_si128(value);
            let high = _mm256_extracti128_si256(value, 1);
            _mm_storeu_si128(
                output.add(y * width + x).cast(),
                _mm_packus_epi16(low, high),
            );
            x += 16;
        }
        for column in x..width {
            binomial_row_pixel(source, output, width, &rows, column);
        }
    }
}

/// 1行分の内側16画素の横の和。二項の核 `[1, 4, 6, 4, 1]` を16ビットで求める。
/// `x` は2以上で、`x + 18 <= width`。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn binomial_horizontal(row: *const u8, x: usize) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{_mm_loadu_si128, _mm256_cvtepu8_epi16, _mm256_setzero_si256};
    let mut taps = [_mm256_setzero_si256(); 5];
    // SAFETY: `x + 18 <= width` なので、各タップから16バイトを読める。
    unsafe {
        for (index, tap) in taps.iter_mut().enumerate() {
            *tap = _mm256_cvtepu8_epi16(_mm_loadu_si128(row.add(x + index - 2).cast()));
        }
    }
    // SAFETY: タップの和は16ビットの範囲に収まる。
    unsafe { binomial_horizontal_sum(&taps) }
}

/// 行の1画素分を、横の和5行と縦の集約で求める。列は `BORDER_REFLECT_101` で補う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(unsafe_code, reason = "出力の生のポインタを書く")]
unsafe fn binomial_row_pixel(
    source: &[u8],
    output: *mut u8,
    width: usize,
    rows: &[usize; 5],
    column: usize,
) {
    let taps = [
        reflect101(column as isize - 2, width),
        reflect101(column as isize - 1, width),
        column,
        reflect101(column as isize + 1, width),
        reflect101(column as isize + 2, width),
    ];
    let horizontal = |row: usize| -> u16 {
        let row = row * width;
        6 * u16::from(source[row + taps[2]])
            + 4 * (u16::from(source[row + taps[1]]) + u16::from(source[row + taps[3]]))
            + u16::from(source[row + taps[0]])
            + u16::from(source[row + taps[4]])
    };
    let mut b = [0u16; 5];
    for (value, &row) in b.iter_mut().zip(rows) {
        *value = horizontal(row);
    }
    let sum = 6 * u32::from(b[2])
        + 4 * (u32::from(b[1]) + u32::from(b[3]))
        + u32::from(b[0])
        + u32::from(b[4])
        + 128;
    // SAFETY: `output` は `width * height` 要素を書ける。
    unsafe { output.add(rows[2] * width + column).write((sum >> 8) as u8) };
}

/// 二項の5点の核で、上下2行を除く1列分を求める。横の和は行ごとに繰り越す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(unsafe_code, reason = "出力の生のポインタを書く")]
unsafe fn binomial_inner_column(
    source: &[u8],
    output: *mut u8,
    width: usize,
    height: usize,
    column: usize,
) {
    let [t0, t1, t2, t3, t4] = [
        reflect101(column as isize - 2, width),
        reflect101(column as isize - 1, width),
        column,
        reflect101(column as isize + 1, width),
        reflect101(column as isize + 2, width),
    ];
    // OpenCVの `smooth5N14641Impl` の端数と同じく、列を縦へ下り、横の和を5行分ずらして持つ。
    // 画素ごとに横の和を1つ求め、縦は5つの和を足すだけにする。
    // SAFETY: `source` の各タップと `output` の各画素は、`column` が `0..width`、
    // `y` が `2..height-2` にあるので範囲の中にある。
    unsafe {
        let source = source.as_ptr();
        let horizontal = |row: *const u8| -> u16 {
            let center = u16::from(*row.add(t2));
            let inner = u16::from(*row.add(t1)) + u16::from(*row.add(t3));
            let outer = u16::from(*row.add(t0)) + u16::from(*row.add(t4));
            6 * center + (inner << 2) + outer
        };
        let mut row = source;
        let mut b0 = horizontal(row);
        row = row.add(width);
        let mut b1 = horizontal(row);
        row = row.add(width);
        let mut b2 = horizontal(row);
        row = row.add(width);
        let mut b3 = horizontal(row);
        row = row.add(width);
        let mut b4 = horizontal(row);
        let mut next_row = source.add(5 * width);
        let mut out = output.add(2 * width + column);
        let end = output.add((height - 2) * width + column);
        while out < end {
            let sum = 6 * u32::from(b2)
                + 4 * (u32::from(b1) + u32::from(b3))
                + u32::from(b0)
                + u32::from(b4)
                + 128;
            out.write((sum >> 8) as u8);
            out = out.add(width);
            if out < end {
                b0 = b1;
                b1 = b2;
                b2 = b3;
                b3 = b4;
                b4 = horizontal(next_row);
                next_row = next_row.add(width);
            }
        }
    }
}

/// 5行分の横の和から、二項の核の縦の和を16ビットで求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn binomial_vertical(rows: [std::arch::x86_64::__m256i; 5]) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{
        _mm256_add_epi16, _mm256_mullo_epi16, _mm256_set1_epi16, _mm256_slli_epi16,
        _mm256_srli_epi16,
    };
    let six = _mm256_set1_epi16(6);
    let center = _mm256_mullo_epi16(rows[2], six);
    let inner = _mm256_slli_epi16(_mm256_add_epi16(rows[1], rows[3]), 2);
    let outer = _mm256_add_epi16(rows[0], rows[4]);
    let sum = _mm256_add_epi16(
        _mm256_add_epi16(center, inner),
        _mm256_add_epi16(outer, _mm256_set1_epi16(128)),
    );
    _mm256_srli_epi16(sum, 8)
}

/// 5つのタップの和から、二項の核の横の和を16ビットで求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn binomial_horizontal_sum(
    taps: &[std::arch::x86_64::__m256i; 5],
) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{
        _mm256_add_epi16, _mm256_mullo_epi16, _mm256_set1_epi16, _mm256_slli_epi16,
    };
    let six = _mm256_set1_epi16(6);
    let center = _mm256_mullo_epi16(taps[2], six);
    let inner = _mm256_slli_epi16(_mm256_add_epi16(taps[1], taps[3]), 2);
    let outer = _mm256_add_epi16(taps[0], taps[4]);
    _mm256_add_epi16(_mm256_add_epi16(center, inner), outer)
}

/// 汎用の5×5のAVX2経路。横方向の結果を `u16` のリングバッファに保持する。
/// 縦方向は16ビット値の積を `vpmaddwd` で32ビットに集約する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn gaussian_blur_general_avx2(
    source: &[u8],
    width: usize,
    height: usize,
    kx: &[u16],
    ky: &[u16],
) -> Image8Buf {
    use std::arch::x86_64::{
        _mm_packus_epi16, _mm_storeu_si128, _mm256_add_epi32, _mm256_castsi256_si128,
        _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_min_epi32,
        _mm256_packus_epi32, _mm256_set1_epi16, _mm256_set1_epi32, _mm256_setzero_si256,
        _mm256_srli_epi32, _mm256_unpackhi_epi16, _mm256_unpacklo_epi16, _mm256_xor_si256,
    };
    let half_width = kx.len() / 2;
    let half_height = ky.len() / 2;
    let rows = ky.len();
    let mut ring = vec![vec![0u16; width]; rows];
    let mut ring_row = vec![usize::MAX; rows];
    let slots = super::ring_slots(height, rows);
    let reflected = super::reflected_rows(height, half_height);
    let mut data = crate::OutputBuffer::new(width * height);
    let output: *mut u8 = data.as_mut_ptr();
    // 重みと丸めは行ごとに作り直さず、一度だけ作る。
    let bias = _mm256_set1_epi16(i16::MIN);
    let weights04 = _mm256_set1_epi32((u32::from(ky[4]) << 16 | u32::from(ky[0])) as i32);
    let weights13 = _mm256_set1_epi32((u32::from(ky[3]) << 16 | u32::from(ky[1])) as i32);
    let weights2 = _mm256_set1_epi32(u32::from(ky[2]) as i32);
    let zero = _mm256_setzero_si256();
    // 横の和はu16で0..65280、縦の和は256倍して最大16711680なので、
    // 32768 + 128 * 65536を足してから16ビット右へ移すと四捨五入になる。
    let rounding = _mm256_set1_epi32(8_421_376);
    // SAFETY: AVX2の組み込み関数を呼ぶ。行の用意と縦の範囲は下のループの条件が確かめている。
    unsafe {
        for y in 0..height {
            for (index, _) in ky.iter().enumerate() {
                let source_y = reflected[y + index];
                let slot = slots[source_y];
                if ring_row[slot] != source_y {
                    fill_horizontal8(
                        &mut ring[slot],
                        &source[source_y * width..(source_y + 1) * width],
                        kx,
                        half_width,
                    );
                    ring_row[slot] = source_y;
                }
            }
            let source_rows: [&[u16]; 5] = [
                &ring[slots[reflected[y]]],
                &ring[slots[reflected[y + 1]]],
                &ring[slots[reflected[y + 2]]],
                &ring[slots[reflected[y + 3]]],
                &ring[slots[reflected[y + 4]]],
            ];
            let target = y * width;
            let mut x = 0;
            while x + 16 <= width {
                let h0 = _mm256_xor_si256(
                    _mm256_loadu_si256(source_rows[0][x..].as_ptr().cast()),
                    bias,
                );
                let h1 = _mm256_xor_si256(
                    _mm256_loadu_si256(source_rows[1][x..].as_ptr().cast()),
                    bias,
                );
                let h2 = _mm256_xor_si256(
                    _mm256_loadu_si256(source_rows[2][x..].as_ptr().cast()),
                    bias,
                );
                let h3 = _mm256_xor_si256(
                    _mm256_loadu_si256(source_rows[3][x..].as_ptr().cast()),
                    bias,
                );
                let h4 = _mm256_xor_si256(
                    _mm256_loadu_si256(source_rows[4][x..].as_ptr().cast()),
                    bias,
                );
                let mut values = [zero; 2];
                for (half, lower) in values.iter_mut().enumerate() {
                    let (pair04, pair13, pair2) = if half == 0 {
                        (
                            _mm256_unpacklo_epi16(h0, h4),
                            _mm256_unpacklo_epi16(h1, h3),
                            _mm256_unpacklo_epi16(h2, zero),
                        )
                    } else {
                        (
                            _mm256_unpackhi_epi16(h0, h4),
                            _mm256_unpackhi_epi16(h1, h3),
                            _mm256_unpackhi_epi16(h2, zero),
                        )
                    };
                    let sum = _mm256_add_epi32(
                        _mm256_madd_epi16(pair04, weights04),
                        _mm256_add_epi32(
                            _mm256_madd_epi16(pair13, weights13),
                            _mm256_madd_epi16(pair2, weights2),
                        ),
                    );
                    *lower = _mm256_add_epi32(sum, rounding);
                }
                let value0 =
                    _mm256_min_epi32(_mm256_srli_epi32(values[0], 16), _mm256_set1_epi32(255));
                let value1 =
                    _mm256_min_epi32(_mm256_srli_epi32(values[1], 16), _mm256_set1_epi32(255));
                let packed16 = _mm256_packus_epi32(value0, value1);
                let low = _mm256_castsi256_si128(packed16);
                let high = _mm256_extracti128_si256(packed16, 1);
                let result = _mm_packus_epi16(low, high);
                _mm_storeu_si128(output.add(target + x).cast(), result);
                x += 16;
            }
            for column in x..width {
                let mut sum = 0u32;
                for (index, &weight) in ky.iter().enumerate() {
                    sum += u32::from(weight) * u32::from(source_rows[index][column]);
                }
                output
                    .add(target + column)
                    .write(((sum + 32768) >> 16).min(255) as u8);
            }
        }
    }
    // SAFETY: 各行のベクトルのループが `x` までを書き、残りを添字のループが横幅の末尾まで書く。
    // 書き込みは `width * height` 個すべてを覆う。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, width, height, crate::Channels::One)
        .expect("the result has the image's shape")
}

/// 横方向のぼかしを1行分書き込む。画像外は `BORDER_REFLECT_101` で補う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fill_horizontal8(target: &mut [u16], source: &[u8], kernel: &[u16], half: usize) {
    use std::arch::x86_64::{
        _mm_loadu_si128, _mm256_add_epi16, _mm256_cvtepu8_epi16, _mm256_mullo_epi16,
        _mm256_set1_epi16, _mm256_setzero_si256, _mm256_storeu_si256,
    };
    let width = target.len();
    for column in 0..half.min(width) {
        let mut sum = 0u32;
        for (index, &weight) in kernel.iter().enumerate() {
            let source_x = reflect101(column as isize + index as isize - half as isize, width);
            sum += u32::from(weight) * u32::from(source[source_x]);
        }
        target[column] = sum as u16;
    }
    let mut x = half;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が行の横幅の範囲を確かめている。
    unsafe {
        while x + 16 + half <= width {
            let mut sum = _mm256_setzero_si256();
            for (index, &weight) in kernel.iter().enumerate() {
                let value = _mm256_cvtepu8_epi16(_mm_loadu_si128(
                    source[x + index - half..].as_ptr().cast(),
                ));
                sum = _mm256_add_epi16(
                    sum,
                    _mm256_mullo_epi16(value, _mm256_set1_epi16(weight as i16)),
                );
            }
            _mm256_storeu_si256(target[x..].as_mut_ptr().cast(), sum);
            x += 16;
        }
    }
    for column in x..width {
        let mut sum = 0u32;
        for (index, &weight) in kernel.iter().enumerate() {
            let source_x = reflect101(column as isize + index as isize - half as isize, width);
            sum += u32::from(weight) * u32::from(source[source_x]);
        }
        target[column] = sum as u16;
    }
}

/// `f32` の画像をぼかす。いずれかの標準偏差が非有限なら `None`。
pub fn gaussian_blur_f32(
    image: ImageF32<'_>,
    ksize: (usize, usize),
    sigma_x: f64,
    sigma_y: f64,
) -> Option<ImageF32Buf> {
    gaussian_blur_f32_path(image, ksize, sigma_x, sigma_y, Simd::available())
}

/// 経路を指定して `f32` の画像をぼかす。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
pub(crate) fn gaussian_blur_f32_path(
    image: ImageF32<'_>,
    ksize: (usize, usize),
    sigma_x: f64,
    sigma_y: f64,
    path: Simd,
) -> Option<ImageF32Buf> {
    let (width, height) = (image.width(), image.height());
    let pixels = width.checked_mul(height)?;
    crate::checked_allocation::<f32>(pixels)?;
    let (kx, ky) = kernels(width, height, ksize, sigma_x, sigma_y, 4)?;
    let kx: Vec<f32> = kx.into_iter().map(|value| value as f32).collect();
    let ky: Vec<f32> = ky.into_iter().map(|value| value as f32).collect();
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && width >= 8 {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        return Some(unsafe { gaussian_blur_f32_avx2(image.data(), width, height, &kx, &ky) });
    }
    let _ = path;
    gaussian_blur_f32_scalar(image.data(), width, height, &kx, &ky)
}

#[expect(
    unsafe_code,
    reason = "全要素を書いてから出力の `Vec` の長さを設定する"
)]
fn gaussian_blur_f32_scalar(
    source: &[f32],
    width: usize,
    height: usize,
    kx: &[f32],
    ky: &[f32],
) -> Option<ImageF32Buf> {
    let mut horizontal = vec![0.0f32; width * height];
    for y in 0..height {
        for x in 0..width {
            horizontal[y * width + x] = blur_row(source, y * width, x, width, kx);
        }
    }
    let half_height = ky.len() / 2;
    let mut data = crate::OutputBuffer::new(width * height);
    let spare = data.spare_capacity_mut();
    for y in 0..height {
        let inside = y >= half_height && y + half_height < height;
        for x in 0..width {
            if inside {
                let mut sum = horizontal[y * width + x].mul_add(ky[half_height], 0.0);
                for offset in 1..=half_height {
                    let above = (y - offset) * width + x;
                    let below = (y + offset) * width + x;
                    sum = (horizontal[above] + horizontal[below])
                        .mul_add(ky[half_height + offset], sum);
                }
                spare[y * width + x].write(sum);
            } else {
                let mut sum = horizontal[y * width + x].mul_add(ky[half_height], 0.0);
                for offset in 1..=half_height {
                    let above = reflect101(y as isize - offset as isize, height) * width + x;
                    let below = reflect101(y as isize + offset as isize, height) * width + x;
                    sum = (horizontal[above] + horizontal[below])
                        .mul_add(ky[half_height + offset], sum);
                }
                spare[y * width + x].write(sum);
            }
        }
    }
    // SAFETY: 上のループが `y * width + x` のすべての画素を書く。
    let data = unsafe { data.into_vec() };
    ImageF32Buf::from_vec(data, width, height)
}

/// [`gaussian_blur_f32_path`] のAVX2・FMA経路。横方向の中間結果を核の高さ分のリングバッファに保持する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn gaussian_blur_f32_avx2(
    source: &[f32],
    width: usize,
    height: usize,
    kx: &[f32],
    ky: &[f32],
) -> ImageF32Buf {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps,
        _mm256_storeu_ps,
    };
    let half_height = ky.len() / 2;
    let half_width = kx.len() / 2;
    let rows = ky.len();
    if rows > 16 || kx.len() > 16 {
        return gaussian_blur_f32_scalar(source, width, height, kx, ky)
            .expect("the result has the image's shape");
    }
    let mut ring = vec![0.0f32; rows * width];
    let mut ring_row = vec![usize::MAX; rows];
    let slots = super::ring_slots(height, rows);
    let reflected = super::reflected_rows(height, half_height);
    let mut data = crate::OutputBuffer::new(width * height);
    let output: *mut f32 = data.as_mut_ptr();
    // SAFETY: AVX2の組み込み関数を呼ぶ。行の用意と縦の範囲は下のループの条件が確かめている。
    unsafe {
        let ring_pointer = ring.as_mut_ptr();
        let ring_row_pointer = ring_row.as_mut_ptr();
        let slots_pointer = slots.as_ptr();
        let reflected_pointer = reflected.as_ptr();
        let center_weight = _mm256_set1_ps(ky[half_height]);
        let mut side_weights = [center_weight; 16];
        for offset in 1..=half_height {
            side_weights[offset] = _mm256_set1_ps(ky[half_height + offset]);
        }
        let inner_weight = if rows == 5 {
            _mm256_set1_ps(ky[3])
        } else {
            center_weight
        };
        let outer_weight = if rows == 5 {
            _mm256_set1_ps(ky[4])
        } else {
            center_weight
        };
        for y in 0..height {
            for index in 0..rows {
                let source_y = *reflected_pointer.add(y + index);
                let slot = *slots_pointer.add(source_y);
                if *ring_row_pointer.add(slot) != source_y {
                    let target_row =
                        std::slice::from_raw_parts_mut(ring_pointer.add(slot * width), width);
                    let source_row = &source[source_y * width..(source_y + 1) * width];
                    fill_horizontal_f32(target_row, source_row, kx, half_width);
                    *ring_row_pointer.add(slot) = source_y;
                }
            }
            let mut row_pointers = [std::ptr::null::<f32>(); 16];
            for index in 0..rows {
                let slot = *slots_pointer.add(*reflected_pointer.add(y + index));
                row_pointers[index] = ring_pointer.add(slot * width);
            }
            let target = output.add(y * width);
            let mut x = 0;
            // OpenCVの `SymmColumnVec_32f` と同様に8画素のベクトルを4本ずつ処理する。
            // 中心から等距離の上下の行を足してからFMAで累算する。
            if rows == 5 {
                let p0 = row_pointers[0];
                let p1 = row_pointers[1];
                let p2 = row_pointers[2];
                let p3 = row_pointers[3];
                let p4 = row_pointers[4];
                while x + 32 <= width {
                    let c0 = p2.add(x);
                    let c1 = p2.add(x + 8);
                    let c2 = p2.add(x + 16);
                    let c3 = p2.add(x + 24);
                    let mut sum0 = _mm256_mul_ps(_mm256_loadu_ps(c0), center_weight);
                    let mut sum1 = _mm256_mul_ps(_mm256_loadu_ps(c1), center_weight);
                    let mut sum2 = _mm256_mul_ps(_mm256_loadu_ps(c2), center_weight);
                    let mut sum3 = _mm256_mul_ps(_mm256_loadu_ps(c3), center_weight);
                    sum0 = _mm256_fmadd_ps(
                        _mm256_add_ps(_mm256_loadu_ps(p1.add(x)), _mm256_loadu_ps(p3.add(x))),
                        inner_weight,
                        sum0,
                    );
                    sum1 = _mm256_fmadd_ps(
                        _mm256_add_ps(
                            _mm256_loadu_ps(p1.add(x + 8)),
                            _mm256_loadu_ps(p3.add(x + 8)),
                        ),
                        inner_weight,
                        sum1,
                    );
                    sum2 = _mm256_fmadd_ps(
                        _mm256_add_ps(
                            _mm256_loadu_ps(p1.add(x + 16)),
                            _mm256_loadu_ps(p3.add(x + 16)),
                        ),
                        inner_weight,
                        sum2,
                    );
                    sum3 = _mm256_fmadd_ps(
                        _mm256_add_ps(
                            _mm256_loadu_ps(p1.add(x + 24)),
                            _mm256_loadu_ps(p3.add(x + 24)),
                        ),
                        inner_weight,
                        sum3,
                    );
                    sum0 = _mm256_fmadd_ps(
                        _mm256_add_ps(_mm256_loadu_ps(p0.add(x)), _mm256_loadu_ps(p4.add(x))),
                        outer_weight,
                        sum0,
                    );
                    sum1 = _mm256_fmadd_ps(
                        _mm256_add_ps(
                            _mm256_loadu_ps(p0.add(x + 8)),
                            _mm256_loadu_ps(p4.add(x + 8)),
                        ),
                        outer_weight,
                        sum1,
                    );
                    sum2 = _mm256_fmadd_ps(
                        _mm256_add_ps(
                            _mm256_loadu_ps(p0.add(x + 16)),
                            _mm256_loadu_ps(p4.add(x + 16)),
                        ),
                        outer_weight,
                        sum2,
                    );
                    sum3 = _mm256_fmadd_ps(
                        _mm256_add_ps(
                            _mm256_loadu_ps(p0.add(x + 24)),
                            _mm256_loadu_ps(p4.add(x + 24)),
                        ),
                        outer_weight,
                        sum3,
                    );
                    _mm256_storeu_ps(target.add(x), sum0);
                    _mm256_storeu_ps(target.add(x + 8), sum1);
                    _mm256_storeu_ps(target.add(x + 16), sum2);
                    _mm256_storeu_ps(target.add(x + 24), sum3);
                    x += 32;
                }
                while x + 8 <= width {
                    let mut sum = _mm256_mul_ps(_mm256_loadu_ps(p2.add(x)), center_weight);
                    sum = _mm256_fmadd_ps(
                        _mm256_add_ps(_mm256_loadu_ps(p1.add(x)), _mm256_loadu_ps(p3.add(x))),
                        inner_weight,
                        sum,
                    );
                    sum = _mm256_fmadd_ps(
                        _mm256_add_ps(_mm256_loadu_ps(p0.add(x)), _mm256_loadu_ps(p4.add(x))),
                        outer_weight,
                        sum,
                    );
                    _mm256_storeu_ps(target.add(x), sum);
                    x += 8;
                }
                for column in x..width {
                    let center = *p2.add(column);
                    let mut sum = center.mul_add(ky[half_height], 0.0);
                    sum = (*p1.add(column) + *p3.add(column)).mul_add(ky[3], sum);
                    sum = (*p0.add(column) + *p4.add(column)).mul_add(ky[4], sum);
                    target.add(column).write(sum);
                }
            } else {
                while x + 32 <= width {
                    let center = row_pointers[half_height];
                    let mut sum0 = _mm256_mul_ps(_mm256_loadu_ps(center.add(x)), center_weight);
                    let mut sum1 = _mm256_mul_ps(_mm256_loadu_ps(center.add(x + 8)), center_weight);
                    let mut sum2 =
                        _mm256_mul_ps(_mm256_loadu_ps(center.add(x + 16)), center_weight);
                    let mut sum3 =
                        _mm256_mul_ps(_mm256_loadu_ps(center.add(x + 24)), center_weight);
                    for offset in 1..=half_height {
                        let weight = *side_weights.get_unchecked(offset);
                        let above = *row_pointers.get_unchecked(half_height - offset);
                        let below = *row_pointers.get_unchecked(half_height + offset);
                        sum0 = _mm256_fmadd_ps(
                            _mm256_add_ps(
                                _mm256_loadu_ps(above.add(x)),
                                _mm256_loadu_ps(below.add(x)),
                            ),
                            weight,
                            sum0,
                        );
                        sum1 = _mm256_fmadd_ps(
                            _mm256_add_ps(
                                _mm256_loadu_ps(above.add(x + 8)),
                                _mm256_loadu_ps(below.add(x + 8)),
                            ),
                            weight,
                            sum1,
                        );
                        sum2 = _mm256_fmadd_ps(
                            _mm256_add_ps(
                                _mm256_loadu_ps(above.add(x + 16)),
                                _mm256_loadu_ps(below.add(x + 16)),
                            ),
                            weight,
                            sum2,
                        );
                        sum3 = _mm256_fmadd_ps(
                            _mm256_add_ps(
                                _mm256_loadu_ps(above.add(x + 24)),
                                _mm256_loadu_ps(below.add(x + 24)),
                            ),
                            weight,
                            sum3,
                        );
                    }
                    _mm256_storeu_ps(target.add(x), sum0);
                    _mm256_storeu_ps(target.add(x + 8), sum1);
                    _mm256_storeu_ps(target.add(x + 16), sum2);
                    _mm256_storeu_ps(target.add(x + 24), sum3);
                    x += 32;
                }
                while x + 8 <= width {
                    let center = row_pointers[half_height];
                    let mut sum = _mm256_mul_ps(_mm256_loadu_ps(center.add(x)), center_weight);
                    for offset in 1..=half_height {
                        let above = *row_pointers.get_unchecked(half_height - offset);
                        let below = *row_pointers.get_unchecked(half_height + offset);
                        let weight = *side_weights.get_unchecked(offset);
                        sum = _mm256_fmadd_ps(
                            _mm256_add_ps(
                                _mm256_loadu_ps(above.add(x)),
                                _mm256_loadu_ps(below.add(x)),
                            ),
                            weight,
                            sum,
                        );
                    }
                    _mm256_storeu_ps(target.add(x), sum);
                    x += 8;
                }
                for column in x..width {
                    let center = *row_pointers[half_height].add(column);
                    let mut sum = center.mul_add(ky[half_height], 0.0);
                    for offset in 1..=half_height {
                        let above = *row_pointers.get_unchecked(half_height - offset).add(column);
                        let below = *row_pointers.get_unchecked(half_height + offset).add(column);
                        sum = (above + below).mul_add(ky[half_height + offset], sum);
                    }
                    target.add(column).write(sum);
                }
            }
        }
    }
    // SAFETY: 各行のベクトルのループが `x` までを書き、残りを添字のループが横幅の末尾まで書く。
    // 書き込みは `width * height` 個すべてを覆う。
    let data = unsafe { data.into_vec() };
    ImageF32Buf::from_vec(data, width, height).expect("the result has the image's shape")
}

/// 横方向のぼかしを1行分 `f32` で書き込む。画像外は `BORDER_REFLECT_101` で補う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fill_horizontal_f32(target: &mut [f32], source: &[f32], kernel: &[f32], half: usize) {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps,
        _mm256_storeu_ps,
    };
    let width = target.len();
    let size = kernel.len();
    // 3点と5点の核は端の反射先を添字で直接指定し、内側は8画素ずつ処理する。
    // OpenCVの `SymmRowSmallVec_32f` と同様に画素ごとの核の長さの分岐を避ける。
    // SAFETY: 核の幅と画像の幅で各経路を選び、各タップが入力行に収まる列だけをベクトルで処理する。
    unsafe {
        if size == 5 && width >= 5 {
            let w0 = _mm256_set1_ps(kernel[0]);
            let w1 = _mm256_set1_ps(kernel[1]);
            let w2 = _mm256_set1_ps(kernel[2]);
            let read = |index: usize| *source.as_ptr().add(index);
            let tap = |p0: usize, p1: usize, p2: usize, p3: usize, p4: usize| -> f32 {
                let inner = read(p2).mul_add(kernel[2], (read(p1) + read(p3)) * kernel[1]);
                (read(p0) + read(p4)).mul_add(kernel[0], inner)
            };
            target[0] = tap(2, 1, 0, 1, 2);
            target[1] = tap(1, 0, 1, 2, 3);
            let mut x = 2;
            let mut vector = |x: usize| {
                let pointer = source.as_ptr().add(x);
                let center = _mm256_loadu_ps(pointer);
                let inner = _mm256_add_ps(
                    _mm256_loadu_ps(pointer.sub(1)),
                    _mm256_loadu_ps(pointer.add(1)),
                );
                let inner = _mm256_fmadd_ps(center, w2, _mm256_mul_ps(inner, w1));
                let outer = _mm256_add_ps(
                    _mm256_loadu_ps(pointer.sub(2)),
                    _mm256_loadu_ps(pointer.add(2)),
                );
                _mm256_storeu_ps(
                    target.as_mut_ptr().add(x),
                    _mm256_fmadd_ps(outer, w0, inner),
                );
            };
            while x + 10 <= width {
                vector(x);
                x += 8;
            }
            if x < width - 2 {
                if width >= 12 {
                    let tail = width - 10;
                    vector(tail);
                    x = width - 2;
                }
                for column in x..width - 2 {
                    target[column] = tap(column - 2, column - 1, column, column + 1, column + 2);
                }
            }
            target[width - 2] = tap(width - 4, width - 3, width - 2, width - 1, width - 2);
            target[width - 1] = tap(width - 3, width - 2, width - 1, width - 2, width - 3);
            return;
        }
        if size == 3 && width >= 3 {
            let w0 = _mm256_set1_ps(kernel[0]);
            let w1 = _mm256_set1_ps(kernel[1]);
            let read = |index: usize| *source.as_ptr().add(index);
            let tap = |left: usize, center: usize, right: usize| -> f32 {
                read(center).mul_add(kernel[1], (read(left) + read(right)) * kernel[0])
            };
            target[0] = tap(1, 0, 1);
            let mut x = 1;
            let mut vector = |x: usize| {
                let pointer = source.as_ptr().add(x);
                let center = _mm256_loadu_ps(pointer);
                let sides = _mm256_add_ps(
                    _mm256_loadu_ps(pointer.sub(1)),
                    _mm256_loadu_ps(pointer.add(1)),
                );
                _mm256_storeu_ps(
                    target.as_mut_ptr().add(x),
                    _mm256_fmadd_ps(center, w1, _mm256_mul_ps(sides, w0)),
                );
            };
            while x + 9 <= width {
                vector(x);
                x += 8;
            }
            if x < width - 1 {
                if width >= 10 {
                    let tail = width - 9;
                    vector(tail);
                    x = width - 1;
                }
                for column in x..width - 1 {
                    target[column] = tap(column - 1, column, column + 1);
                }
            }
            target[width - 1] = tap(width - 2, width - 1, width - 2);
            return;
        }
        for column in 0..half.min(width) {
            target[column] = blur_column(source, column, width, kernel);
        }
        let mut x = half;
        while x + 8 + half <= width {
            let value = match size {
                1 => _mm256_mul_ps(
                    _mm256_loadu_ps(source.as_ptr().add(x)),
                    _mm256_set1_ps(kernel[0]),
                ),
                size => {
                    let mut sum = _mm256_mul_ps(
                        _mm256_loadu_ps(source.as_ptr().add(x - half)),
                        _mm256_set1_ps(kernel[0]),
                    );
                    for offset in 1..size {
                        sum = _mm256_fmadd_ps(
                            _mm256_loadu_ps(source.as_ptr().add(x + offset - half)),
                            _mm256_set1_ps(kernel[offset]),
                            sum,
                        );
                    }
                    sum
                }
            };
            _mm256_storeu_ps(target.as_mut_ptr().add(x), value);
            x += 8;
        }
        for column in x..width {
            target[column] = blur_column(source, column, width, kernel);
        }
    }
}

/// 画像外を反射で補い、横方向のぼかしを1画素分求める。
fn blur_column(source: &[f32], column: usize, width: usize, kernel: &[f32]) -> f32 {
    let at = |offset: isize| source[reflect101(column as isize + offset, width)];
    let center = kernel.len() / 2;
    match kernel.len() {
        1 => at(0) * kernel[0],
        3 => at(0).mul_add(kernel[1], (at(-1) + at(1)) * kernel[0]),
        5 => {
            let inner = at(0).mul_add(kernel[2], (at(-1) + at(1)) * kernel[1]);
            (at(-2) + at(2)).mul_add(kernel[0], inner)
        }
        size => {
            let half = center as isize;
            let mut sum = kernel[0] * at(-half);
            for offset in 1..size {
                sum = kernel[offset].mul_add(at(offset as isize - half), sum);
            }
            sum
        }
    }
}

/// 横方向のぼかし。3点と5点の対称な核では、中心から等距離の画素を足してから重みを掛ける。
fn blur_row(source: &[f32], row: usize, x: usize, width: usize, kernel: &[f32]) -> f32 {
    let center = kernel.len() / 2;
    let half = center as isize;
    if x as isize >= half && x + center < width {
        let at = |offset: isize| source[row + (x as isize + offset) as usize];
        return match kernel.len() {
            1 => at(0) * kernel[0],
            3 => at(0).mul_add(kernel[1], (at(-1) + at(1)) * kernel[0]),
            5 => {
                let inner = at(0).mul_add(kernel[2], (at(-1) + at(1)) * kernel[1]);
                (at(-2) + at(2)).mul_add(kernel[0], inner)
            }
            size => {
                let mut sum = kernel[0] * at(-half);
                for offset in 1..size {
                    sum = kernel[offset].mul_add(at(offset as isize - half), sum);
                }
                sum
            }
        };
    }
    let at = |offset: isize| source[row + reflect101(x as isize + offset, width)];
    match kernel.len() {
        1 => at(0) * kernel[0],
        3 => at(0).mul_add(kernel[1], (at(-1) + at(1)) * kernel[0]),
        5 => {
            let inner = at(0).mul_add(kernel[2], (at(-1) + at(1)) * kernel[1]);
            (at(-2) + at(2)).mul_add(kernel[0], inner)
        }
        size => {
            let mut sum = kernel[0] * at(-half);
            for offset in 1..size {
                sum = kernel[offset].mul_add(at(offset as isize - half), sum);
            }
            sum
        }
    }
}

/// 正規化した横方向と縦方向の核を返す。核の大きさが不正なら `None`。
fn kernels(
    width: usize,
    height: usize,
    ksize: (usize, usize),
    sigma_x: f64,
    sigma_y: f64,
    depth_factor: usize,
) -> Option<(Vec<f64>, Vec<f64>)> {
    if !sigma_x.is_finite() || !sigma_y.is_finite() {
        return None;
    }
    let sigma_x = sigma_x.max(0.0);
    let sigma_y = if sigma_y <= 0.0 {
        sigma_x
    } else {
        sigma_y.max(0.0)
    };
    let (mut kernel_width, mut kernel_height) = ksize;
    if width == 1 {
        kernel_width = 1;
    }
    if height == 1 {
        kernel_height = 1;
    }
    if kernel_width == 0 && sigma_x > 0.0 {
        kernel_width = gaussian_side(sigma_x, depth_factor)?;
    }
    if kernel_height == 0 && sigma_y > 0.0 {
        kernel_height = gaussian_side(sigma_y, depth_factor)?;
    }
    if kernel_width == 0
        || kernel_height == 0
        || kernel_width.is_multiple_of(2)
        || kernel_height.is_multiple_of(2)
    {
        return None;
    }
    crate::checked_allocation::<f64>(kernel_width)?;
    crate::checked_allocation::<f64>(kernel_height)?;
    let kx = gaussian_values(kernel_width, sigma_x);
    let ky = if kernel_width == kernel_height && (sigma_x - sigma_y).abs() < f64::EPSILON {
        kx.clone()
    } else {
        gaussian_values(kernel_height, sigma_y)
    };
    Some((kx, ky))
}

/// `createGaussianKernels` の `cvRound(sigma * factor * 2 + 1) | 1`。
/// OpenCVが `int` で扱う大きさなので、`i32` の上限を超える場合は `None`。
fn gaussian_side(sigma: f64, depth_factor: usize) -> Option<usize> {
    let value = sigma * depth_factor as f64 * 2.0 + 1.0;
    if !value.is_finite() || value > f64::from(i32::MAX) {
        return None;
    }
    Some(value.round_ties_even() as usize | 1)
}

/// OpenCVの `getGaussianKernelBitExact` の正規化した値。
fn gaussian_values(n: usize, sigma: f64) -> Vec<f64> {
    if sigma <= 0.0 {
        let exact: Option<&[f64]> = match n {
            1 => Some(&[1.0]),
            3 => Some(&[0.25, 0.5, 0.25]),
            5 => Some(&[0.0625, 0.25, 0.375, 0.25, 0.0625]),
            7 => Some(&[
                0.03125, 0.109375, 0.21875, 0.28125, 0.21875, 0.109375, 0.03125,
            ]),
            9 => Some(&[
                4.0 / 256.0,
                13.0 / 256.0,
                30.0 / 256.0,
                51.0 / 256.0,
                60.0 / 256.0,
                51.0 / 256.0,
                30.0 / 256.0,
                13.0 / 256.0,
                4.0 / 256.0,
            ]),
            _ => None,
        };
        if let Some(values) = exact {
            return values.to_vec();
        }
    }
    let sigma = if sigma > 0.0 {
        sigma
    } else {
        (n as f64).mul_add(0.15, 0.35)
    };
    let scale = -0.125 / (sigma * sigma);
    let half = (n - 1) / 2;
    let mut values = vec![0.0; n];
    let mut sum = 0.0;
    for index in 0..half {
        let x = (1 - n as isize + 2 * index as isize) as f64;
        let value = (x * x * scale).exp();
        values[index] = value;
        sum += value;
    }
    sum = sum * 2.0 + 1.0;
    let multiplier = 1.0 / sum;
    let mut values_out = vec![0.0; n];
    for index in 0..half {
        let value = values[index] * multiplier;
        values_out[index] = value;
        values_out[n - 1 - index] = value;
    }
    values_out[half] = multiplier;
    values_out
}

/// 8ビット画像用の核。`getGaussianKernelFixedPoint_ED` と同じく丸め誤差を次の要素へ繰り越す。
/// 重みは小数部8ビットの固定小数点数で表す。
fn fixed_kernel(values: &[f64]) -> Vec<u16> {
    let n = values.len();
    let center = n / 2;
    let mut result = vec![0u16; n];
    let mut error = 0.0f64;
    let mut sum = 0i64;
    for index in 0..center {
        let adjusted = values[index] * 256.0 + error;
        let value = adjusted.round_ties_even() as i64;
        error = adjusted - value as f64;
        result[index] = value as u16;
        result[n - 1 - index] = value as u16;
        sum += value;
    }
    sum *= 2;
    result[center] = (256 - sum).max(0) as u16;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    #[test]
    fn the_eight_bit_blur_paths_agree() {
        // 高さが核より小さい画像（16×2）と、核の高さが1に潰れる画像（高さ1）を含める。
        // 二項の核の帯（`width > 5 && height > 5`）は、帯が1本も入らない幅16と、
        // 帯が1本入って端数が出る幅36・37を含める。
        for (width, height) in [
            (1, 1),
            (7, 5),
            (16, 1),
            (16, 2),
            (16, 6),
            (16, 9),
            (31, 1),
            (33, 1),
            (36, 6),
            (37, 6),
            (37, 23),
            (50, 23),
        ] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            for (ksize, sigma) in [((3, 3), 0.0), ((5, 5), 0.0), ((5, 5), 1.2), ((0, 0), 1.5)] {
                let expected = gaussian_blur_path(image, ksize, sigma, 0.0, Simd::None);
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    assert_eq!(
                        gaussian_blur_path(image, ksize, sigma, 0.0, path),
                        expected,
                        "{width}x{height} {ksize:?} sigma {sigma} {path:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_float_blur_paths_agree() {
        for (width, height) in [
            (1, 1),
            (7, 5),
            (16, 1),
            (16, 2),
            (16, 9),
            (31, 1),
            (33, 1),
            (37, 23),
        ] {
            let pixels: Vec<f32> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as f32 * 0.37 - 20.0)
                .collect();
            let image = ImageF32::new(&pixels, width, height).expect("a valid image");
            for (ksize, sigma) in [((3, 3), 0.0), ((5, 5), 0.0), ((5, 5), 1.2), ((0, 0), 1.5)] {
                let expected =
                    gaussian_blur_f32_path(image, ksize, sigma, 0.0, Simd::None).expect("cv blurs");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    let actual =
                        gaussian_blur_f32_path(image, ksize, sigma, 0.0, path).expect("cv blurs");
                    for (&actual, &expected) in actual.data().iter().zip(expected.data()) {
                        assert!(
                            (actual - expected).abs() <= 1e-4,
                            "{width}x{height} {ksize:?} sigma {sigma} {path:?}: {actual} vs {expected}"
                        );
                    }
                }
            }
        }
    }
}
