// OpenCV 4.14.0の `modules/core/src/minmax.dispatch.cpp`・`minmax.simd.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// 元の著作権の表示：
//
// // This file is part of OpenCV project.
// // It is subject to the license terms in the LICENSE file found in the top-level directory
// // of this distribution and at http://opencv.org/license.html
//
// // Copyright (C) 2026, Advanced Micro Devices, Inc., all rights reserved.
//! 画像の最小値と最大値、その位置（OpenCVの `minMaxLoc`）。
//!
//! 8ビットと `f32` の1チャンネル画像を扱う。
//! 最小値や最大値が複数の画素にあれば、行優先の走査で最初に見つけた位置を返す。

use crate::simd::Simd;
use crate::{Image8, ImageF32};

/// 最小値と最大値、その位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinMaxLoc {
    pub min: f32,
    pub max: f32,
    pub min_x: usize,
    pub min_y: usize,
    pub max_x: usize,
    pub max_y: usize,
}

/// 8ビットの1チャンネルの画像の最小値と最大値。
pub fn min_max_loc(image: Image8<'_>) -> Option<MinMaxLoc> {
    min_max_loc_path(image, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn min_max_loc_path(image: Image8<'_>, path: Simd) -> Option<MinMaxLoc> {
    if image.channels_count() != 1 {
        return None;
    }
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && image.data().len() >= 32 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { scan_u8_avx2(image.data(), image.width()) });
    }
    let _ = path;
    Some(scan_u8(image.data(), image.width()))
}

/// `f32` の1チャンネルの画像の最小値と最大値。
pub fn min_max_loc_f32(image: ImageF32<'_>) -> Option<MinMaxLoc> {
    min_max_loc_f32_path(image, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn min_max_loc_f32_path(image: ImageF32<'_>, path: Simd) -> Option<MinMaxLoc> {
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && image.data().len() >= 8 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { scan_f32_avx2(image.data(), image.width()) });
    }
    let _ = path;
    Some(scan_f32(image.data(), image.width()))
}

/// 同じ値では位置を更新せず、行優先の走査で最初に見つけた位置を残す。
fn scan_u8(data: &[u8], width: usize) -> MinMaxLoc {
    let mut min = 255u8;
    let mut max = 0u8;
    let mut min_index = 0;
    let mut max_index = 0;
    for (index, &value) in data.iter().enumerate() {
        if value < min {
            min = value;
            min_index = index;
        }
        if value > max {
            max = value;
            max_index = index;
        }
    }
    MinMaxLoc {
        min: f32::from(min),
        max: f32::from(max),
        min_x: min_index % width,
        min_y: min_index / width,
        max_x: max_index % width,
        max_y: max_index / width,
    }
}

fn scan_f32(data: &[f32], width: usize) -> MinMaxLoc {
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    let mut min_index = 0;
    let mut max_index = 0;
    for (index, &value) in data.iter().enumerate() {
        if value < min {
            min = value;
            min_index = index;
        }
        if value > max {
            max = value;
            max_index = index;
        }
    }
    MinMaxLoc {
        min,
        max,
        min_x: min_index % width,
        min_y: min_index / width,
        max_x: max_index % width,
        max_y: max_index / width,
    }
}

#[cfg(target_arch = "x86_64")]
fn location(index: usize, width: usize) -> (usize, usize) {
    (index % width, index / width)
}

/// [`min_max_loc_path`] のAVX2経路。128バイトずつ各レーンの極値を更新する。
/// レーンの極値が変わったときだけレーン間の極値を求め、画像全体の極値が変われば区画内の最初の位置を採る。
/// 4本のベクトルをペアごとに集約してから極値の変化を1回だけ調べる。32バイトずつ調べる場合に比べて128バイトあたりの命令数がほぼ半分になる。
/// OpenCVの8ビットの経路はレーンごとに添字を持つ別の作りなので、その幅には合わせない。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn scan_u8_avx2(data: &[u8], width: usize) -> MinMaxLoc {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_max_epu8, _mm256_min_epu8, _mm256_or_si256, _mm256_set1_epi8,
        _mm256_setzero_si256, _mm256_subs_epu8, _mm256_testz_si256, _mm256_xor_si256,
    };
    let mut vector_min = _mm256_set1_epi8(-1);
    let mut vector_max = _mm256_setzero_si256();
    let mut min = 255u8;
    let mut max = 0u8;
    let mut min_index = 0usize;
    let mut max_index = 0usize;
    let mut offset = 0usize;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `data` の128バイトずつの範囲を確かめている。
    unsafe {
        while offset + 128 <= data.len() {
            let blocks = [
                _mm256_loadu_si256(data[offset..].as_ptr().cast()),
                _mm256_loadu_si256(data[offset + 32..].as_ptr().cast()),
                _mm256_loadu_si256(data[offset + 64..].as_ptr().cast()),
                _mm256_loadu_si256(data[offset + 96..].as_ptr().cast()),
            ];
            let block_min = _mm256_min_epu8(
                _mm256_min_epu8(blocks[0], blocks[1]),
                _mm256_min_epu8(blocks[2], blocks[3]),
            );
            let block_max = _mm256_max_epu8(
                _mm256_max_epu8(blocks[0], blocks[1]),
                _mm256_max_epu8(blocks[2], blocks[3]),
            );
            let changed = _mm256_or_si256(
                _mm256_subs_epu8(vector_min, block_min),
                _mm256_subs_epu8(block_max, vector_max),
            );
            if _mm256_testz_si256(changed, changed) == 0 {
                let block_min_value = fold_min(block_min);
                let block_max_value = fold_max(block_max);
                if block_min_value < min {
                    min = block_min_value;
                    min_index = locate_u8(&blocks, block_min_value, offset);
                }
                if block_max_value > max {
                    max = block_max_value;
                    max_index = locate_u8(&blocks, block_max_value, offset);
                }
                vector_min = _mm256_min_epu8(vector_min, block_min);
                vector_max = _mm256_max_epu8(vector_max, block_max);
            }
            offset += 128;
        }
        while offset + 32 <= data.len() {
            let block = _mm256_loadu_si256(data[offset..].as_ptr().cast());
            let new_min = _mm256_min_epu8(vector_min, block);
            let new_max = _mm256_max_epu8(vector_max, block);
            let changed = _mm256_or_si256(
                _mm256_xor_si256(vector_min, new_min),
                _mm256_xor_si256(vector_max, new_max),
            );
            if _mm256_testz_si256(changed, changed) == 0 {
                let blocks = [block];
                let block_min_value = fold_min(block);
                let block_max_value = fold_max(block);
                if block_min_value < min {
                    min = block_min_value;
                    min_index = locate_u8(&blocks, block_min_value, offset);
                }
                if block_max_value > max {
                    max = block_max_value;
                    max_index = locate_u8(&blocks, block_max_value, offset);
                }
                vector_min = new_min;
                vector_max = new_max;
            }
            offset += 32;
        }
        for (index, &value) in data[offset..].iter().enumerate() {
            if value < min {
                min = value;
                min_index = offset + index;
            }
            if value > max {
                max = value;
                max_index = offset + index;
            }
        }
    }
    let (min_x, min_y) = location(min_index, width);
    let (max_x, max_y) = location(max_index, width);
    MinMaxLoc {
        min: f32::from(min),
        max: f32::from(max),
        min_x,
        min_y,
        max_x,
        max_y,
    }
}

/// 32バイトのベクトルから全レーンの最小値を求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fold_min(block: std::arch::x86_64::__m256i) -> u8 {
    use std::arch::x86_64::{
        _mm_cvtsi128_si32, _mm_min_epu8, _mm_srli_si128, _mm256_castsi256_si128,
        _mm256_extracti128_si256,
    };
    // SAFETY: AVX2の検出をした関数から呼ばれるので、AVX2の組み込み関数を呼べる。
    let low = _mm256_castsi256_si128(block);
    let high = _mm256_extracti128_si256(block, 1);
    let mut folded = _mm_min_epu8(low, high);
    folded = _mm_min_epu8(folded, _mm_srli_si128(folded, 8));
    folded = _mm_min_epu8(folded, _mm_srli_si128(folded, 4));
    folded = _mm_min_epu8(folded, _mm_srli_si128(folded, 2));
    folded = _mm_min_epu8(folded, _mm_srli_si128(folded, 1));
    _mm_cvtsi128_si32(folded) as u8
}

/// 32バイトのベクトルから全レーンの最大値を求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fold_max(block: std::arch::x86_64::__m256i) -> u8 {
    use std::arch::x86_64::{
        _mm_cvtsi128_si32, _mm_max_epu8, _mm_srli_si128, _mm256_castsi256_si128,
        _mm256_extracti128_si256,
    };
    // SAFETY: AVX2の検出をした関数から呼ばれるので、AVX2の組み込み関数を呼べる。
    let low = _mm256_castsi256_si128(block);
    let high = _mm256_extracti128_si256(block, 1);
    let mut folded = _mm_max_epu8(low, high);
    folded = _mm_max_epu8(folded, _mm_srli_si128(folded, 8));
    folded = _mm_max_epu8(folded, _mm_srli_si128(folded, 4));
    folded = _mm_max_epu8(folded, _mm_srli_si128(folded, 2));
    folded = _mm_max_epu8(folded, _mm_srli_si128(folded, 1));
    _mm_cvtsi128_si32(folded) as u8
}

/// `blocks` を先頭から調べ、`value` が最初に現れる位置を返す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn locate_u8(blocks: &[std::arch::x86_64::__m256i], value: u8, offset: usize) -> usize {
    use std::arch::x86_64::{_mm256_cmpeq_epi8, _mm256_movemask_epi8, _mm256_set1_epi8};
    // SAFETY: AVX2の検出をした関数から呼ばれるので、AVX2の組み込み関数を呼べる。
    let target = _mm256_set1_epi8(value as i8);
    for (index, &block) in blocks.iter().enumerate() {
        let mask = _mm256_movemask_epi8(_mm256_cmpeq_epi8(block, target));
        if mask != 0 {
            return offset + index * 32 + (mask as u32).trailing_zeros() as usize;
        }
    }
    offset
}

/// [`min_max_loc_f32_path`] のAVX2経路。画素を64・32・8値の区画に分けて各レーンの極値を更新する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn scan_f32_avx2(data: &[f32], width: usize) -> MinMaxLoc {
    use std::arch::x86_64::{
        _CMP_EQ_OQ, _CMP_GT_OQ, _CMP_LT_OQ, _mm256_cmp_ps, _mm256_loadu_ps, _mm256_max_ps,
        _mm256_min_ps, _mm256_movemask_ps, _mm256_set1_ps, _mm256_storeu_ps,
    };
    let mut vector_min = _mm256_set1_ps(f32::INFINITY);
    let mut vector_max = _mm256_set1_ps(f32::NEG_INFINITY);
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    let mut min_index = 0usize;
    let mut max_index = 0usize;
    let mut min_set = false;
    let mut max_set = false;
    let mut folded_values = [0.0f32; 8];
    let mut offset = 0usize;
    // `_mm256_min_ps` と `_mm256_max_ps` はどちらかの入力がNaNなら第2オペランドを返す。
    // 最初に比較する各対の第2オペランドだけNaNを無限大（最小値では正、最大値では負）に置き換える。
    // 第1オペランドがNaNでも第2オペランドが返るので、それ以降の比較にはNaNが入らない。
    let positive_infinite = _mm256_set1_ps(f32::INFINITY);
    let negative_infinite = _mm256_set1_ps(f32::NEG_INFINITY);
    // SAFETY: 各ループの条件が `data` に64・32・8値の読み取り範囲が残っていることを保証する。
    unsafe {
        while offset + 64 <= data.len() {
            let blocks = [
                _mm256_loadu_ps(data[offset..].as_ptr()),
                _mm256_loadu_ps(data[offset + 8..].as_ptr()),
                _mm256_loadu_ps(data[offset + 16..].as_ptr()),
                _mm256_loadu_ps(data[offset + 24..].as_ptr()),
                _mm256_loadu_ps(data[offset + 32..].as_ptr()),
                _mm256_loadu_ps(data[offset + 40..].as_ptr()),
                _mm256_loadu_ps(data[offset + 48..].as_ptr()),
                _mm256_loadu_ps(data[offset + 56..].as_ptr()),
            ];
            let block_min = _mm256_min_ps(
                _mm256_min_ps(
                    _mm256_min_ps(blocks[0], _mm256_min_ps(blocks[1], positive_infinite)),
                    _mm256_min_ps(blocks[2], _mm256_min_ps(blocks[3], positive_infinite)),
                ),
                _mm256_min_ps(
                    _mm256_min_ps(blocks[4], _mm256_min_ps(blocks[5], positive_infinite)),
                    _mm256_min_ps(blocks[6], _mm256_min_ps(blocks[7], positive_infinite)),
                ),
            );
            let block_max = _mm256_max_ps(
                _mm256_max_ps(
                    _mm256_max_ps(blocks[0], _mm256_max_ps(blocks[1], negative_infinite)),
                    _mm256_max_ps(blocks[2], _mm256_max_ps(blocks[3], negative_infinite)),
                ),
                _mm256_max_ps(
                    _mm256_max_ps(blocks[4], _mm256_max_ps(blocks[5], negative_infinite)),
                    _mm256_max_ps(blocks[6], _mm256_max_ps(blocks[7], negative_infinite)),
                ),
            );
            let new_min = _mm256_min_ps(vector_min, block_min);
            let new_max = _mm256_max_ps(vector_max, block_max);
            let below = _mm256_movemask_ps(_mm256_cmp_ps(block_min, vector_min, _CMP_LT_OQ));
            let above = _mm256_movemask_ps(_mm256_cmp_ps(block_max, vector_max, _CMP_GT_OQ));
            if below | above != 0 {
                _mm256_storeu_ps(folded_values.as_mut_ptr(), block_min);
                let block_min_value = folded_values.iter().copied().fold(f32::INFINITY, f32::min);
                _mm256_storeu_ps(folded_values.as_mut_ptr(), block_max);
                let block_max_value = folded_values
                    .iter()
                    .copied()
                    .fold(f32::NEG_INFINITY, f32::max);
                if block_min_value < min {
                    min = block_min_value;
                    min_index = locate_f32(&blocks, block_min_value, offset);
                    min_set = true;
                }
                if block_max_value > max {
                    max = block_max_value;
                    max_index = locate_f32(&blocks, block_max_value, offset);
                    max_set = true;
                }
                vector_min = new_min;
                vector_max = new_max;
            }
            offset += 64;
        }
        while offset + 32 <= data.len() {
            let blocks = [
                _mm256_loadu_ps(data[offset..].as_ptr()),
                _mm256_loadu_ps(data[offset + 8..].as_ptr()),
                _mm256_loadu_ps(data[offset + 16..].as_ptr()),
                _mm256_loadu_ps(data[offset + 24..].as_ptr()),
            ];
            let block_min = _mm256_min_ps(
                _mm256_min_ps(blocks[0], _mm256_min_ps(blocks[1], positive_infinite)),
                _mm256_min_ps(blocks[2], _mm256_min_ps(blocks[3], positive_infinite)),
            );
            let block_max = _mm256_max_ps(
                _mm256_max_ps(blocks[0], _mm256_max_ps(blocks[1], negative_infinite)),
                _mm256_max_ps(blocks[2], _mm256_max_ps(blocks[3], negative_infinite)),
            );
            let new_min = _mm256_min_ps(vector_min, block_min);
            let new_max = _mm256_max_ps(vector_max, block_max);
            let changed = _mm256_movemask_ps(_mm256_cmp_ps(vector_min, new_min, _CMP_EQ_OQ))
                & _mm256_movemask_ps(_mm256_cmp_ps(vector_max, new_max, _CMP_EQ_OQ));
            if changed != 0xFF {
                _mm256_storeu_ps(folded_values.as_mut_ptr(), block_min);
                let block_min_value = folded_values.iter().copied().fold(f32::INFINITY, f32::min);
                _mm256_storeu_ps(folded_values.as_mut_ptr(), block_max);
                let block_max_value = folded_values
                    .iter()
                    .copied()
                    .fold(f32::NEG_INFINITY, f32::max);
                if block_min_value < min {
                    min = block_min_value;
                    min_index = locate_f32(&blocks, block_min_value, offset);
                    min_set = true;
                }
                if block_max_value > max {
                    max = block_max_value;
                    max_index = locate_f32(&blocks, block_max_value, offset);
                    max_set = true;
                }
                vector_min = new_min;
                vector_max = new_max;
            }
            offset += 32;
        }
        while offset + 8 <= data.len() {
            let block = _mm256_loadu_ps(data[offset..].as_ptr());
            let lowest = _mm256_min_ps(block, positive_infinite);
            let highest = _mm256_max_ps(block, negative_infinite);
            let new_min = _mm256_min_ps(vector_min, lowest);
            let new_max = _mm256_max_ps(vector_max, highest);
            let changed = _mm256_movemask_ps(_mm256_cmp_ps(vector_min, new_min, _CMP_EQ_OQ))
                & _mm256_movemask_ps(_mm256_cmp_ps(vector_max, new_max, _CMP_EQ_OQ));
            if changed != 0xFF {
                let blocks = [block];
                _mm256_storeu_ps(folded_values.as_mut_ptr(), lowest);
                let block_min_value = folded_values.iter().copied().fold(f32::INFINITY, f32::min);
                _mm256_storeu_ps(folded_values.as_mut_ptr(), highest);
                let block_max_value = folded_values
                    .iter()
                    .copied()
                    .fold(f32::NEG_INFINITY, f32::max);
                if block_min_value < min {
                    min = block_min_value;
                    min_index = locate_f32(&blocks, block_min_value, offset);
                    min_set = true;
                }
                if block_max_value > max {
                    max = block_max_value;
                    max_index = locate_f32(&blocks, block_max_value, offset);
                    max_set = true;
                }
                vector_min = new_min;
                vector_max = new_max;
            }
            offset += 8;
        }
        for (index, &value) in data[offset..].iter().enumerate() {
            if value < min {
                min = value;
                min_index = offset + index;
                min_set = true;
            }
            if value > max {
                max = value;
                max_index = offset + index;
                max_set = true;
            }
        }
    }
    // 同じ値では位置を更新しないスカラーの走査に合わせ、値は最初に見つけた画素から取り直す。
    // ベクトルの最小・最大は0の符号（+0.0と-0.0）を区別しないため。
    if min_set {
        min = data[min_index];
    }
    if max_set {
        max = data[max_index];
    }
    let (min_x, min_y) = location(min_index, width);
    let (max_x, max_y) = location(max_index, width);
    MinMaxLoc {
        min,
        max,
        min_x,
        min_y,
        max_x,
        max_y,
    }
}

/// `blocks` の中で `value` が最初に現れる位置を返す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn locate_f32(blocks: &[std::arch::x86_64::__m256], value: f32, offset: usize) -> usize {
    use std::arch::x86_64::{_CMP_EQ_OQ, _mm256_cmp_ps, _mm256_movemask_ps, _mm256_set1_ps};
    // SAFETY: AVX2の検出をした関数から呼ばれるので、AVX2の組み込み関数を呼べる。
    let target = _mm256_set1_ps(value);
    for (index, &block) in blocks.iter().enumerate() {
        let mask = _mm256_movemask_ps(_mm256_cmp_ps(block, target, _CMP_EQ_OQ));
        if mask != 0 {
            return offset + index * 8 + (mask as u32).trailing_zeros() as usize;
        }
    }
    offset
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    fn picture(width: usize, height: usize) -> Vec<u8> {
        (0..width * height)
            .map(|index| ((index * 37 + 11) % 7) as u8 * 30 + (index % 3) as u8)
            .collect()
    }

    #[test]
    fn the_u8_extremes_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let pixels = picture(width, height);
            let image =
                Image8::new(&pixels, width, height, crate::Channels::One).expect("a valid image");
            let expected = min_max_loc_path(image, Simd::None).expect("cv finds the extremes");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                assert_eq!(
                    min_max_loc_path(image, path),
                    Some(expected),
                    "{width}x{height} {path:?}"
                );
            }
        }
    }

    #[test]
    fn the_f32_extremes_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let pixels: Vec<f32> = (0..width * height)
                .map(|index| ((index * 17) % 41) as f32 * 0.5 - 10.0)
                .collect();
            let image = crate::ImageF32::new(&pixels, width, height).expect("a valid image");
            let expected = min_max_loc_f32_path(image, Simd::None).expect("cv finds the extremes");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                assert_eq!(
                    min_max_loc_f32_path(image, path),
                    Some(expected),
                    "{width}x{height} {path:?}"
                );
            }
        }
    }

    /// `MinMaxLoc` の値をビット単位で比較する。`f32` の `==` はNaN同士を等しいと判定せず、0の符号も区別しない。
    fn assert_the_same_extremes(case: &str, actual: MinMaxLoc, expected: MinMaxLoc) {
        assert_eq!(actual.min.to_bits(), expected.min.to_bits(), "{case}: min");
        assert_eq!(actual.max.to_bits(), expected.max.to_bits(), "{case}: max");
        assert_eq!(actual.min_x, expected.min_x, "{case}: min_x");
        assert_eq!(actual.min_y, expected.min_y, "{case}: min_y");
        assert_eq!(actual.max_x, expected.max_x, "{case}: max_x");
        assert_eq!(actual.max_y, expected.max_y, "{case}: max_y");
    }

    #[test]
    fn nan_values_agree_with_the_scalar_path() {
        let mut nan_in_a_lane = vec![100.0f32; 128];
        for index in (0..64).step_by(8) {
            nan_in_a_lane[index] = f32::NAN;
        }
        nan_in_a_lane[64] = 50.0;
        let spread: Vec<f32> = (0..37 * 23)
            .map(|index| {
                if index % 7 == 0 {
                    f32::NAN
                } else {
                    ((index * 13) % 41) as f32 * 0.5 - 10.0
                }
            })
            .collect();
        let all_nan = vec![f32::NAN; 37 * 23];
        // 区画の先頭にNaNを置き、同じ区画の後続のベクトルで同じレーンに極値を置く。
        let mut nan_at_lane_starts = vec![100.0f32; 64];
        for index in (0..64).step_by(8) {
            nan_at_lane_starts[index] = f32::NAN;
        }
        nan_at_lane_starts[8] = 50.0;
        nan_at_lane_starts[16] = 150.0;
        let mut nan_at_four_lane_starts = vec![100.0f32; 32];
        for index in (0..32).step_by(8) {
            nan_at_four_lane_starts[index] = f32::NAN;
        }
        nan_at_four_lane_starts[8] = 50.0;
        nan_at_four_lane_starts[16] = 150.0;
        for (width, height, pixels) in [
            (128, 1, nan_in_a_lane),
            (64, 1, nan_at_lane_starts),
            (32, 1, nan_at_four_lane_starts),
            (37, 23, spread),
            (37, 23, all_nan),
        ] {
            let image = crate::ImageF32::new(&pixels, width, height).expect("a valid image");
            let expected = min_max_loc_f32_path(image, Simd::None).expect("cv finds the extremes");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual = min_max_loc_f32_path(image, path).expect("cv finds the extremes");
                assert_the_same_extremes(&format!("{width}x{height} {path:?}"), actual, expected);
            }
        }
    }

    #[test]
    fn signed_zeros_agree_with_the_scalar_path() {
        // 全画素が0なら最小値・最大値の符号は先頭画素の符号になる。
        // AVX2の64・32・8値の区画とスカラーで処理する端数を網羅する。
        for width in [8, 32, 64, 70] {
            for first in [0.0f32, -0.0] {
                let pixels: Vec<f32> = (0..width)
                    .map(|index| if index % 3 == 0 { first } else { -first })
                    .collect();
                let image = crate::ImageF32::new(&pixels, width, 1).expect("a valid image");
                let expected =
                    min_max_loc_f32_path(image, Simd::None).expect("cv finds the extremes");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    let actual = min_max_loc_f32_path(image, path).expect("cv finds the extremes");
                    assert_the_same_extremes(
                        &format!("signed zeros {width}x1 from {first:?} {path:?}"),
                        actual,
                        expected,
                    );
                }
            }
        }
    }
}
