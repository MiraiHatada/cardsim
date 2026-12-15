// OpenCV 4.14.0の `modules/core/src/mathfuncs.cpp`・`mathfuncs_core.simd.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// 元の著作権の表示：
//
// `mathfuncs.cpp`：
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
//
// `mathfuncs_core.simd.hpp`：
// // This file is part of OpenCV project.
// // It is subject to the license terms in the LICENSE file found in the top-level directory
// // of this distribution and at http://opencv.org/license.html.
//! ベクトルの大きさ（OpenCVの `magnitude`）。
//!
//! 2枚の `f32` 画像をベクトルの成分とし、画素ごとに `sqrt(x * x + y * y)` を求める。
//! スカラー経路はOpenCVのスカラー経路と同じ順で計算する。
//! AVX2経路はOpenCVのSIMD経路と同じく二乗和を1回のFMAで求めるので、丸めがスカラー経路と違いうる。

use crate::simd::Simd;
use crate::{ImageF32, ImageF32Buf};

/// 画素ごとのベクトルの大きさ。入力画像の寸法が異なれば `None`。
pub fn magnitude(x: ImageF32<'_>, y: ImageF32<'_>) -> Option<ImageF32Buf> {
    magnitude_path(x, y, Simd::available())
}

/// 経路を指定してベクトルの大きさを求める。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
pub(crate) fn magnitude_path(x: ImageF32<'_>, y: ImageF32<'_>, path: Simd) -> Option<ImageF32Buf> {
    if x.width() != y.width() || x.height() != y.height() {
        return None;
    }
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        return Some(unsafe { magnitude_avx2(x, y) });
    }
    let _ = path;
    let mut mag = Vec::with_capacity(x.data().len());
    for (&x0, &y0) in x.data().iter().zip(y.data()) {
        mag.push((x0 * x0 + y0 * y0).sqrt());
    }
    ImageF32Buf::from_vec(mag, x.width(), x.height())
}

/// [`magnitude_path`] のAVX2経路。OpenCVの `magnitude32f` と同じく8画素のベクトルを2本ずつ処理する。
/// 各ベクトルの二乗和を1回のFMAで求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn magnitude_avx2(x: ImageF32<'_>, y: ImageF32<'_>) -> ImageF32Buf {
    use std::arch::x86_64::{
        _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_sqrt_ps, _mm256_storeu_ps,
    };
    let mut data = crate::OutputBuffer::new(x.data().len());
    let output: *mut f32 = data.as_mut_ptr();
    let mut offset = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `x` と `y` の8個ずつの範囲を確かめている。
    unsafe {
        while offset + 16 <= x.data().len() {
            let x0 = _mm256_loadu_ps(x.data().as_ptr().add(offset));
            let x1 = _mm256_loadu_ps(x.data().as_ptr().add(offset + 8));
            let y0 = _mm256_loadu_ps(y.data().as_ptr().add(offset));
            let y1 = _mm256_loadu_ps(y.data().as_ptr().add(offset + 8));
            let squared0 = _mm256_fmadd_ps(x0, x0, _mm256_mul_ps(y0, y0));
            let squared1 = _mm256_fmadd_ps(x1, x1, _mm256_mul_ps(y1, y1));
            _mm256_storeu_ps(output.add(offset), _mm256_sqrt_ps(squared0));
            _mm256_storeu_ps(output.add(offset + 8), _mm256_sqrt_ps(squared1));
            offset += 16;
        }
        while offset + 8 <= x.data().len() {
            let x_value = _mm256_loadu_ps(x.data().as_ptr().add(offset));
            let y_value = _mm256_loadu_ps(y.data().as_ptr().add(offset));
            let squared = _mm256_fmadd_ps(x_value, x_value, _mm256_mul_ps(y_value, y_value));
            _mm256_storeu_ps(output.add(offset), _mm256_sqrt_ps(squared));
            offset += 8;
        }
    }
    // SAFETY: 残りの要素は入力の長さまでで、`offset + index` はその範囲にある。
    unsafe {
        for (index, (&x0, &y0)) in x.data()[offset..]
            .iter()
            .zip(&y.data()[offset..])
            .enumerate()
        {
            output.add(offset + index).write((x0 * x0 + y0 * y0).sqrt());
        }
    }
    // SAFETY: 上のベクトルのループが `offset` までを書き、残りを添字のループが入力の末尾まで書く。
    let data = unsafe { data.into_vec() };
    ImageF32Buf::from_vec(data, x.width(), x.height()).expect("the magnitude has the input's shape")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    #[test]
    fn the_magnitude_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let x: Vec<f32> = (0..width * height)
                .map(|index| ((index * 13) % 101) as f32 * 0.5 - 20.0)
                .collect();
            let y: Vec<f32> = (0..width * height)
                .map(|index| ((index * 29) % 97) as f32 * 0.25 - 10.0)
                .collect();
            let x = ImageF32::new(&x, width, height).expect("a valid image");
            let y = ImageF32::new(&y, width, height).expect("a valid image");
            let expected = magnitude_path(x, y, Simd::None).expect("cv takes the magnitude");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual = magnitude_path(x, y, path).expect("cv takes the magnitude");
                for (&actual, &expected) in actual.data().iter().zip(expected.data()) {
                    assert!(
                        (actual - expected).abs() <= 1e-4,
                        "{width}x{height} {path:?}: {actual} vs {expected}"
                    );
                }
            }
        }
    }
}
