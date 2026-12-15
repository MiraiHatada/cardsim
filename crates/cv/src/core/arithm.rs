// OpenCV 4.14.0の `modules/core/src/arithm.cpp`・`modules/core/src/arithm.simd.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
// Copyright (C) 2009-2011, Willow Garage Inc., all rights reserved.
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
//! 画素ごとの演算（OpenCVの `absdiff` と `inRange`）。
//!
//! どちらも8ビットの画素だけを扱う。形の合わない入力は `None`。

use crate::simd::Simd;
use crate::{Channels, Image8, Image8Buf};

/// 2つの画像の差の絶対値（`absdiff`）。2つの形が違えば `None`。
pub fn absdiff(left: Image8<'_>, right: Image8<'_>) -> Option<Image8Buf> {
    absdiff_path(left, right, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn absdiff_path(left: Image8<'_>, right: Image8<'_>, path: Simd) -> Option<Image8Buf> {
    if left.width() != right.width()
        || left.height() != right.height()
        || left.channels() != right.channels()
    {
        return None;
    }
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { absdiff_avx2(left, right) });
    }
    let _ = path;
    let data = left
        .data()
        .iter()
        .zip(right.data())
        .map(|(&a, &b)| a.abs_diff(b))
        .collect();
    Image8Buf::from_vec(data, left.width(), left.height(), left.channels())
}

/// [`absdiff_path`] のAVX2経路。32バイトずつ符号なしの飽和減算で絶対差を求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn absdiff_avx2(left: Image8<'_>, right: Image8<'_>) -> Image8Buf {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_or_si256, _mm256_storeu_si256, _mm256_subs_epu8,
    };
    let (a, b) = (left.data(), right.data());
    let mut data = crate::OutputBuffer::new(a.len());
    let output: *mut u8 = data.as_mut_ptr();
    let mut offset = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `a` と `b` の32バイトずつの範囲を確かめている。
    unsafe {
        while offset + 32 <= a.len() {
            let left_value = _mm256_loadu_si256(a.as_ptr().add(offset).cast());
            let right_value = _mm256_loadu_si256(b.as_ptr().add(offset).cast());
            let difference = _mm256_or_si256(
                _mm256_subs_epu8(left_value, right_value),
                _mm256_subs_epu8(right_value, left_value),
            );
            _mm256_storeu_si256(output.add(offset).cast(), difference);
            offset += 32;
        }
    }
    // SAFETY: 残りの要素は `a` の長さまでで、`offset + index` はその範囲にある。
    unsafe {
        for (index, (&x, &y)) in a[offset..].iter().zip(&b[offset..]).enumerate() {
            output.add(offset + index).write(x.abs_diff(y));
        }
    }
    // SAFETY: 上のベクトルのループが `offset` までを書き、残りを添字のループが `a` の末尾まで書く。
    // `a` と `b` の長さは同じで、`offset` より後ろの要素はすべて書かれる。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, left.width(), left.height(), left.channels())
        .expect("the difference has the input's shape")
}

/// すべてのチャンネルの値が下限と上限の間（両端を含む）にある画素を255、ほかを0にする（`inRange`）。
///
/// 入力は3チャンネル、出力は1チャンネル。入力が3チャンネルでなければ `None`。
pub fn in_range(image: Image8<'_>, lower: [u8; 3], upper: [u8; 3]) -> Option<Image8Buf> {
    in_range_path(image, lower, upper, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn in_range_path(
    image: Image8<'_>,
    lower: [u8; 3],
    upper: [u8; 3],
    path: Simd,
) -> Option<Image8Buf> {
    if image.channels() != Channels::Three {
        return None;
    }
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && image.data().len() >= 32 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { in_range_avx2(image, lower, upper) });
    }
    let _ = path;
    let data = image
        .data()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|pixel| {
            let inside = lower[0] <= pixel[0]
                && pixel[0] <= upper[0]
                && lower[1] <= pixel[1]
                && pixel[1] <= upper[1]
                && lower[2] <= pixel[2]
                && pixel[2] <= upper[2];
            if inside { 255 } else { 0 }
        })
        .collect();
    Image8Buf::from_vec(data, image.width(), image.height(), Channels::One)
}

/// [`in_range_path`] のAVX2経路。8画素ずつ各チャンネルの値が範囲内か判定する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn in_range_avx2(image: Image8<'_>, lower: [u8; 3], upper: [u8; 3]) -> Image8Buf {
    use std::arch::x86_64::{
        _mm_storel_epi64, _mm256_and_si256, _mm256_cmpgt_epi32, _mm256_set1_epi32,
    };
    let source = image.data();
    let pixels = image.width() * image.height();
    let inside = |value: std::arch::x86_64::__m256i, channel: usize| {
        let above = _mm256_cmpgt_epi32(value, _mm256_set1_epi32(i32::from(lower[channel]) - 1));
        let below = _mm256_cmpgt_epi32(_mm256_set1_epi32(i32::from(upper[channel]) + 1), value);
        _mm256_and_si256(above, below)
    };
    let mut data = crate::OutputBuffer::new(pixels);
    let output: *mut u8 = data.as_mut_ptr();
    let mut x = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `source` から32バイトを読めることを確かめている。
    unsafe {
        while x + 8 <= pixels && x * 3 + 32 <= source.len() {
            let (r, g, b) = crate::simd::rgb8_to_i32(&source[x * 3..]);
            let mask = _mm256_and_si256(_mm256_and_si256(inside(r, 0), inside(g, 1)), inside(b, 2));
            let mask = _mm256_and_si256(mask, _mm256_set1_epi32(255));
            let packed = crate::simd::narrow_i32_to_u8(mask);
            _mm_storel_epi64(output.add(x).cast(), packed);
            x += 8;
        }
    }
    // SAFETY: 残りの画素は `pixels` 個までで、`x + index` はその範囲にある。
    unsafe {
        for (index, pixel) in source.as_chunks::<3>().0[x..].iter().enumerate() {
            let is_inside = lower[0] <= pixel[0]
                && pixel[0] <= upper[0]
                && lower[1] <= pixel[1]
                && pixel[1] <= upper[1]
                && lower[2] <= pixel[2]
                && pixel[2] <= upper[2];
            output.add(x + index).write(if is_inside { 255 } else { 0 });
        }
    }
    // SAFETY: 上のベクトルのループが `x` までを書き、残りを添字のループが `pixels` まで書く。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, image.width(), image.height(), Channels::One)
        .expect("the mask has the image's shape")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    fn picture(width: usize, height: usize) -> Vec<u8> {
        (0..width * height * 3)
            .map(|index| ((index * 37 + 11) % 256) as u8)
            .collect()
    }

    #[test]
    fn the_difference_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let left = picture(width, height);
            let right: Vec<u8> = left.iter().map(|value| value.wrapping_add(17)).collect();
            let left = Image8::new(&left, width, height, Channels::Three).expect("a valid image");
            let right = Image8::new(&right, width, height, Channels::Three).expect("a valid image");
            let expected = absdiff_path(left, right, Simd::None);
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                assert_eq!(
                    absdiff_path(left, right, path),
                    expected,
                    "{width}x{height} {path:?}"
                );
            }
        }
    }

    #[test]
    fn the_range_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let pixels = picture(width, height);
            let image =
                Image8::new(&pixels, width, height, Channels::Three).expect("a valid image");
            let expected = in_range_path(image, [30, 40, 50], [200, 210, 220], Simd::None);
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                assert_eq!(
                    in_range_path(image, [30, 40, 50], [200, 210, 220], path),
                    expected,
                    "{width}x{height} {path:?}"
                );
            }
        }
    }
}
