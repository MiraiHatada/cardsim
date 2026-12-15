// OpenCV 4.14.0の `modules/imgproc/src/thresh.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
//! 二値化（OpenCVの `threshold`）。
//!
//! 8ビットの1チャンネル画像を `THRESH_BINARY` か `THRESH_BINARY_INV` で二値化する。
//! `THRESH_OTSU` にも対応し、大津の方法で求めた閾値を返す。

use crate::simd::Simd;
use crate::{Image8, Image8Buf};

/// 二値化の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThresholdKind {
    /// `THRESH_BINARY`。閾値より大きい画素が `max_value`、ほかが0。
    Binary,
    /// `THRESH_BINARY_INV`。閾値以下の画素が `max_value`、ほかが0。
    BinaryInv,
}

/// 二値化した画像と適用した閾値。
#[derive(Clone, Debug, PartialEq)]
pub struct Thresholded {
    pub image: Image8Buf,
    pub threshold: f64,
}

/// 二値化する。1チャンネルでないとき、`max_value` が非有限か、丸めた値が `i32` に収まらないときは `None`。
/// `otsu` が偽で `threshold` が非有限か、丸めた値が `i32` に収まらないときも `None`。
///
/// `otsu` が真なら `threshold` を無視し、大津の方法で閾値を決める。
pub fn threshold(
    image: Image8<'_>,
    threshold: f64,
    max_value: f64,
    kind: ThresholdKind,
    otsu: bool,
) -> Option<Thresholded> {
    threshold_path(image, threshold, max_value, kind, otsu, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn threshold_path(
    image: Image8<'_>,
    threshold: f64,
    max_value: f64,
    kind: ThresholdKind,
    otsu: bool,
    path: Simd,
) -> Option<Thresholded> {
    if image.channels_count() != 1 {
        return None;
    }
    let pixels = image.width().checked_mul(image.height())?;
    crate::checked_allocation::<u8>(pixels)?;
    // OpenCVは `cvFloor`・`cvRound` で `int` に丸める。範囲外では結果が実装に依存するため受け付けない。
    let fits = |value: f64| {
        value.is_finite() && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value)
    };
    if !fits(max_value.round_ties_even()) {
        return None;
    }
    // Otsuのときは渡した閾値を使わないので、最大値だけを見る。
    if !otsu && !fits(threshold.floor()) {
        return None;
    }
    let threshold = if otsu {
        otsu_threshold(image.data())
    } else {
        threshold
    };
    let integer_threshold = threshold.floor();
    let max_value = max_value.round_ties_even().clamp(0.0, 255.0) as u8;
    let width = image.width();
    let height = image.height();
    if !(0.0..255.0).contains(&integer_threshold) {
        let value = match kind {
            ThresholdKind::Binary => {
                if integer_threshold >= 255.0 {
                    0
                } else {
                    max_value
                }
            }
            ThresholdKind::BinaryInv => {
                if integer_threshold >= 255.0 {
                    max_value
                } else {
                    0
                }
            }
        };
        let data = vec![value; width * height];
        return Some(Thresholded {
            image: Image8Buf::from_vec(data, width, height, crate::Channels::One)?,
            threshold: integer_threshold,
        });
    }
    let threshold = integer_threshold as u8;
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        let data =
            unsafe { threshold_avx2(image.data(), width * height, threshold, max_value, kind) };
        return Some(Thresholded {
            image: Image8Buf::from_vec(data, width, height, crate::Channels::One)?,
            threshold: integer_threshold,
        });
    }
    let _ = path;
    let mut data = Vec::with_capacity(width * height);
    for &value in image.data() {
        let output = match kind {
            ThresholdKind::Binary => {
                if value > threshold {
                    max_value
                } else {
                    0
                }
            }
            ThresholdKind::BinaryInv => {
                if value <= threshold {
                    max_value
                } else {
                    0
                }
            }
        };
        data.push(output);
    }
    Some(Thresholded {
        image: Image8Buf::from_vec(data, width, height, crate::Channels::One)?,
        threshold: integer_threshold,
    })
}

/// [`threshold_path`] のAVX2経路。32画素ずつしきい値と比較し、最大値または0を書き込む。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn threshold_avx2(
    source: &[u8],
    pixels: usize,
    threshold: u8,
    max_value: u8,
    kind: ThresholdKind,
) -> Vec<u8> {
    use std::arch::x86_64::{
        _mm256_and_si256, _mm256_andnot_si256, _mm256_cmpgt_epi8, _mm256_loadu_si256,
        _mm256_set1_epi8, _mm256_storeu_si256, _mm256_xor_si256,
    };
    let mut data = crate::OutputBuffer::new(pixels);
    let output: *mut u8 = data.as_mut_ptr();
    let bias = _mm256_set1_epi8(-128);
    let limit = _mm256_set1_epi8((threshold ^ 0x80) as i8);
    let maximum = _mm256_set1_epi8(max_value as i8);
    let mut offset = 0;
    // 種類の分岐はループの外に置く。OpenCVの `threshold` も `type` の `switch` をループの外に持つ。
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `source` の32バイトずつの範囲を確かめている。
    unsafe {
        match kind {
            ThresholdKind::Binary => {
                while offset + 32 <= source.len() {
                    let value = _mm256_loadu_si256(source.as_ptr().add(offset).cast());
                    let above = _mm256_cmpgt_epi8(_mm256_xor_si256(value, bias), limit);
                    let selected = _mm256_and_si256(above, maximum);
                    _mm256_storeu_si256(output.add(offset).cast(), selected);
                    offset += 32;
                }
            }
            ThresholdKind::BinaryInv => {
                while offset + 32 <= source.len() {
                    let value = _mm256_loadu_si256(source.as_ptr().add(offset).cast());
                    let above = _mm256_cmpgt_epi8(_mm256_xor_si256(value, bias), limit);
                    let selected = _mm256_andnot_si256(above, maximum);
                    _mm256_storeu_si256(output.add(offset).cast(), selected);
                    offset += 32;
                }
            }
        }
    }
    // SAFETY: 残りの要素は `source` の長さまでで、`offset + index` はその範囲にある。
    unsafe {
        for (index, &value) in source[offset..].iter().enumerate() {
            output.add(offset + index).write(match kind {
                ThresholdKind::Binary => {
                    if value > threshold {
                        max_value
                    } else {
                        0
                    }
                }
                ThresholdKind::BinaryInv => {
                    if value <= threshold {
                        max_value
                    } else {
                        0
                    }
                }
            });
        }
    }
    // SAFETY: 上のベクトルのループが `offset` までを書き、残りを添字のループが `source` の末尾まで書く。
    // `pixels` と `source.len()` はどちらも画像の画素数。
    unsafe { data.into_vec() }
}

/// 大津の方法で閾値を決める（OpenCVの `getThreshVal_Otsu_8u`）。
fn otsu_threshold(data: &[u8]) -> f64 {
    // 同じ画素値が続いても加算が直列にならないよう、ヒストグラムを8本に分ける。
    let mut counts = [[0u32; 256]; 8];
    let (chunks, remainder) = data.as_chunks::<8>();
    for chunk in chunks {
        for (counts, &value) in counts.iter_mut().zip(chunk) {
            counts[value as usize] += 1;
        }
    }
    for &value in remainder {
        counts[0][value as usize] += 1;
    }
    let mut histogram = [0u32; 256];
    for counts in &counts {
        for (total, &count) in histogram.iter_mut().zip(counts) {
            *total += count;
        }
    }
    let scale = 1.0 / data.len() as f64;
    let mut total = 0.0f64;
    for (value, &count) in histogram.iter().enumerate() {
        total += value as f64 * f64::from(count);
    }
    let total = total * scale;
    let mut first_moment = 0.0f64;
    let mut first_weight = 0.0f64;
    let mut best_variance = 0.0f64;
    let mut best_value = 0.0f64;
    for (value, &count) in histogram.iter().enumerate() {
        let probability = f64::from(count) * scale;
        first_moment *= first_weight;
        first_weight += probability;
        let second_weight = 1.0 - first_weight;
        if first_weight.min(second_weight) < f64::from(f32::EPSILON)
            || first_weight.max(second_weight) > 1.0 - f64::from(f32::EPSILON)
        {
            continue;
        }
        first_moment = (first_moment + value as f64 * probability) / first_weight;
        let second_moment = (total - first_weight * first_moment) / second_weight;
        let variance = first_weight
            * second_weight
            * (first_moment - second_moment)
            * (first_moment - second_moment);
        if variance > best_variance {
            best_variance = variance;
            best_value = value as f64;
        }
    }
    best_value
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    #[test]
    fn the_threshold_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            for kind in [ThresholdKind::Binary, ThresholdKind::BinaryInv] {
                for otsu in [false, true] {
                    let expected = threshold_path(image, 127.0, 200.0, kind, otsu, Simd::None);
                    for path in PATHS {
                        if !path.supported() {
                            continue;
                        }
                        assert_eq!(
                            threshold_path(image, 127.0, 200.0, kind, otsu, path),
                            expected,
                            "{width}x{height} {kind:?} otsu {otsu} {path:?}"
                        );
                    }
                }
            }
        }
    }
}
