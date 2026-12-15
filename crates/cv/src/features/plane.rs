// OpenCV 4.14.0の次のファイルをRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// - `modules/imgproc/src/smooth.dispatch.cpp`・`smooth.simd.hpp`：ガウスのぼかし（`GaussianBlur`）。
// - `modules/imgproc/src/resize.cpp`：SIFTの画像ピラミッドを作る拡大と縮小（`resize` の `INTER_LINEAR` の2倍と `INTER_NEAREST` の半分）。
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
// `resize.cpp`：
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
//! SIFTで使う `f32` 画像のぼかし・拡大・縮小。
//!
//! OpenCV 4.14.0のSIFTの処理の順と定数に合わせる。

use crate::core::reflect101;
use crate::simd::Simd;

/// 画素が行優先で隙間なく並ぶ `f32` 画像。
#[derive(Clone, Debug)]
pub(crate) struct Plane {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) data: Vec<f32>,
}

impl Plane {
    #[inline]
    pub(crate) fn at(&self, row: usize, col: usize) -> f32 {
        self.data[row * self.width + col]
    }

    /// 行と列を1つおきに取り出して幅と高さを半分にする（OpenCVの `INTER_NEAREST`）。
    pub(crate) fn half_nearest(&self) -> Self {
        let width = (self.width / 2).max(1);
        let height = (self.height / 2).max(1);
        let mut data = Vec::with_capacity(width * height);
        for row in 0..height {
            for col in 0..width {
                data.push(self.at(row * 2, col * 2));
            }
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// 双線形補間で幅と高さを2倍にする（座標の計算はOpenCVの `resize(INTER_LINEAR)` と同じ）。
    ///
    /// 出力 `(x, y)` は入力の `(0.5x - 0.25, 0.5y - 0.25)` を読む。
    /// 端は複製（`BORDER_REPLICATE`）。
    /// OpenCVの `createInitialImage` は `enable_precise_upscale` が偽ならこの `resize` を使う。
    pub(crate) fn double_bilinear(&self) -> Self {
        let width = self.width * 2;
        let height = self.height * 2;
        let mut data = Vec::with_capacity(width * height);
        for row in 0..height {
            let y = 0.5 * row as f32 - 0.25;
            for col in 0..width {
                let x = 0.5 * col as f32 - 0.25;
                data.push(self.sample_bilinear(x, y));
            }
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// 双線形補間で指定座標の画素値を求める。画像外では端の画素を複製する（OpenCVの `resize` と同じ）。
    fn sample_bilinear(&self, x: f32, y: f32) -> f32 {
        let (x0, fx) = border_sample(x, self.width);
        let (y0, fy) = border_sample(y, self.height);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let top = self.at(y0, x0) + (self.at(y0, x1) - self.at(y0, x0)) * fx;
        let bottom = self.at(y1, x0) + (self.at(y1, x1) - self.at(y1, x0)) * fx;
        top + (bottom - top) * fy
    }

    /// 横方向の作業バッファを新たに作ってぼかす。
    pub(crate) fn gaussian_blur_path(&self, sigma: f32, path: Simd) -> Self {
        let mut scratch = Vec::new();
        self.gaussian_blur_with_scratch(sigma, path, &mut scratch)
    }

    /// ガウスぼかし。端の反射が要らない範囲には指定した経路を使う。
    ///
    /// `scratch` には横方向にぼかした結果を書き込む。層をまたいで再利用できる。
    pub(crate) fn gaussian_blur_with_scratch(
        &self,
        sigma: f32,
        path: Simd,
        scratch: &mut Vec<f32>,
    ) -> Self {
        let kernel = gaussian_kernel(sigma);
        let radius = kernel.len() / 2;
        let (width, height) = (self.width, self.height);
        if scratch.len() < self.data.len() {
            scratch.resize(self.data.len(), 0.0);
        }
        let horizontal = &mut scratch[..self.data.len()];
        for row in 0..height {
            let offset = row * width;
            let source = &self.data[offset..offset + width];
            let target = &mut horizontal[offset..offset + width];
            blur_row(source, target, &kernel, radius, path);
        }
        let mut out = vec![0.0f32; self.data.len()];
        for row in 0..height {
            let target = &mut out[row * width..(row + 1) * width];
            blur_column(
                horizontal, target, width, height, row, &kernel, radius, path,
            );
        }
        Self {
            width,
            height,
            data: out,
        }
    }
}

/// 1行を横方向にぼかす。端は `BORDER_REFLECT_101`。
fn blur_row(source: &[f32], target: &mut [f32], kernel: &[f32], radius: usize, path: Simd) {
    let width = source.len();
    let tap = |col: usize| -> f32 {
        let mut sum = 0.0f32;
        for (k, &weight) in kernel.iter().enumerate() {
            sum += source[reflect101(col as isize + k as isize - radius as isize, width)] * weight;
        }
        sum
    };
    if width <= 2 * radius {
        for (col, value) in target.iter_mut().enumerate() {
            *value = tap(col);
        }
        return;
    }
    for col in 0..radius {
        target[col] = tap(col);
    }
    blur_row_interior(source, &mut target[radius..width - radius], kernel, path);
    for col in width - radius..width {
        target[col] = tap(col);
    }
}

/// 行の内側（端の反射が要らない列）をぼかす。
#[cfg_attr(
    not(target_arch = "x86_64"),
    expect(unused_variables, reason = "x86_64以外では経路を選ばない")
)]
#[cfg_attr(
    target_arch = "x86_64",
    expect(
        unsafe_code,
        reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
    )
)]
fn blur_row_interior(source: &[f32], target: &mut [f32], kernel: &[f32], path: Simd) {
    let mut col = 0;
    #[cfg(target_arch = "x86_64")]
    match path {
        Simd::None => {}
        Simd::Sse2 => col = blur_row_interior_sse2(source, target, kernel),
        Simd::Avx2 => {
            // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
            col = unsafe { blur_row_interior_avx2(source, target, kernel) };
            // 端数は素の経路で足す。AVX2の後ろにSSE2を続けると、経路の切り替えの分だけ遅くなる。
        }
    }
    for col in col..target.len() {
        let mut sum = 0.0f32;
        for (k, &weight) in kernel.iter().enumerate() {
            sum += source[col + k] * weight;
        }
        target[col] = sum;
    }
}

/// [`blur_row_interior`] のAVX2の経路。処理した列の数を返す。
///
/// unsafe はAVX2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn blur_row_interior_avx2(source: &[f32], target: &mut [f32], kernel: &[f32]) -> usize {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps, _mm256_setzero_ps,
        _mm256_storeu_ps,
    };
    let mut col = 0;
    while col + 8 <= target.len() {
        // SAFETY: `col + 8 <= target.len()` で、`source` は内側の列の後ろに `kernel.len() - 1` 画素を持つ。
        // 読み書きする8要素はどちらのスライスの中にある。
        unsafe {
            let mut sum = _mm256_setzero_ps();
            for (k, &weight) in kernel.iter().enumerate() {
                let value = _mm256_loadu_ps(source.as_ptr().add(col + k));
                sum = _mm256_add_ps(sum, _mm256_mul_ps(value, _mm256_set1_ps(weight)));
            }
            _mm256_storeu_ps(target.as_mut_ptr().add(col), sum);
        }
        col += 8;
    }
    col
}

/// [`blur_row_interior`] のSSE2の経路。処理した列の数を返す。
///
/// unsafe はSSE2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[cfg_attr(
    target_arch = "x86_64",
    expect(
        unsafe_code,
        reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
    )
)]
fn blur_row_interior_sse2(source: &[f32], target: &mut [f32], kernel: &[f32]) -> usize {
    use std::arch::x86_64::{
        _mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set1_ps, _mm_setzero_ps, _mm_storeu_ps,
    };
    let mut col = 0;
    while col + 4 <= target.len() {
        // SAFETY: `col + 4 <= target.len()` で、`source` は内側の列の後ろに `kernel.len() - 1` 画素を持つ。
        // 読み書きする4要素はどちらのスライスの中にある。
        unsafe {
            let mut sum = _mm_setzero_ps();
            for (k, &weight) in kernel.iter().enumerate() {
                let value = _mm_loadu_ps(source.as_ptr().add(col + k));
                sum = _mm_add_ps(sum, _mm_mul_ps(value, _mm_set1_ps(weight)));
            }
            _mm_storeu_ps(target.as_mut_ptr().add(col), sum);
        }
        col += 4;
    }
    col
}

/// 出力の1行を縦方向にぼかす。端は `BORDER_REFLECT_101`。
fn blur_column(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    height: usize,
    row: usize,
    kernel: &[f32],
    radius: usize,
    path: Simd,
) {
    let tap = |col: usize| -> f32 {
        let mut sum = 0.0f32;
        for (k, &weight) in kernel.iter().enumerate() {
            let source_row = reflect101(row as isize + k as isize - radius as isize, height);
            sum += source[source_row * width + col] * weight;
        }
        sum
    };
    if height <= 2 * radius || row < radius || row >= height - radius {
        for (col, value) in target.iter_mut().enumerate() {
            *value = tap(col);
        }
        return;
    }
    blur_column_interior(source, target, width, row - radius, kernel, path);
}

/// 端の反射が要らない行を縦方向にぼかす。`first` は最初に読む行。
#[cfg_attr(
    not(target_arch = "x86_64"),
    expect(unused_variables, reason = "x86_64以外では経路を選ばない")
)]
#[cfg_attr(
    target_arch = "x86_64",
    expect(
        unsafe_code,
        reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
    )
)]
fn blur_column_interior(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    first: usize,
    kernel: &[f32],
    path: Simd,
) {
    let mut col = 0;
    #[cfg(target_arch = "x86_64")]
    match path {
        Simd::None => {}
        Simd::Sse2 => col = blur_column_interior_sse2(source, target, width, first, kernel),
        Simd::Avx2 => {
            // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
            col = unsafe { blur_column_interior_avx2(source, target, width, first, kernel) };
            // 端数は素の経路で足す。AVX2の後ろにSSE2を続けると、経路の切り替えの分だけ遅くなる。
        }
    }
    for col in col..target.len() {
        let mut sum = 0.0f32;
        for (k, &weight) in kernel.iter().enumerate() {
            sum += source[(first + k) * width + col] * weight;
        }
        target[col] = sum;
    }
}

/// [`blur_column_interior`] のAVX2の経路。次に読む列を返す。
///
/// unsafe はAVX2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn blur_column_interior_avx2(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    first: usize,
    kernel: &[f32],
) -> usize {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps, _mm256_setzero_ps,
        _mm256_storeu_ps,
    };
    let mut col = 0;
    while col + 8 <= target.len() {
        // SAFETY: `col + 8 <= target.len() <= width` で、読む8要素は `first + k` 行の列 `col` から並ぶ。
        // 行は `source` の中にあり、書き込む8要素は `target` の中にある。
        unsafe {
            let mut sum = _mm256_setzero_ps();
            for (k, &weight) in kernel.iter().enumerate() {
                let value = _mm256_loadu_ps(source.as_ptr().add((first + k) * width + col));
                sum = _mm256_add_ps(sum, _mm256_mul_ps(value, _mm256_set1_ps(weight)));
            }
            _mm256_storeu_ps(target.as_mut_ptr().add(col), sum);
        }
        col += 8;
    }
    col
}

/// [`blur_column_interior`] のSSE2の経路。次に読む列を返す。
///
/// unsafe はSSE2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[cfg_attr(
    target_arch = "x86_64",
    expect(
        unsafe_code,
        reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
    )
)]
fn blur_column_interior_sse2(
    source: &[f32],
    target: &mut [f32],
    width: usize,
    first: usize,
    kernel: &[f32],
) -> usize {
    use std::arch::x86_64::{
        _mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set1_ps, _mm_setzero_ps, _mm_storeu_ps,
    };
    let mut col = 0;
    while col + 4 <= target.len() {
        // SAFETY: `col + 4 <= target.len() <= width` で、読む4要素は `first + k` 行の列 `col` から並ぶ。
        // 行は `source` の中にあり、書き込む4要素は `target` の中にある。
        unsafe {
            let mut sum = _mm_setzero_ps();
            for (k, &weight) in kernel.iter().enumerate() {
                let value = _mm_loadu_ps(source.as_ptr().add((first + k) * width + col));
                sum = _mm_add_ps(sum, _mm_mul_ps(value, _mm_set1_ps(weight)));
            }
            _mm_storeu_ps(target.as_mut_ptr().add(col), sum);
        }
        col += 4;
    }
    col
}

/// OpenCVの `GaussianBlur` が `sigma` から選ぶカーネル（大きさは `cvRound(sigma*8 + 1) | 1`）。
fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let size = (((sigma * 8.0 + 1.0).round() as usize).max(1)) | 1;
    let radius = (size / 2) as isize;
    let mut kernel = Vec::with_capacity(size);
    let mut sum = 0.0f32;
    for i in -radius..=radius {
        let x = i as f32;
        let value = (-0.5 * x * x / (sigma * sigma)).exp();
        kernel.push(value);
        sum += value;
    }
    if sum > 0.0 {
        for weight in &mut kernel {
            *weight /= sum;
        }
    }
    kernel
}

/// 双線形の読む位置を、端を複製する添字と端数に分ける（OpenCVの `resize` と同じ）。
fn border_sample(value: f32, length: usize) -> (usize, f32) {
    let mut index = value.floor() as isize;
    let mut fraction = value - index as f32;
    if index < 0 {
        index = 0;
        fraction = 0.0;
    }
    if index >= length as isize - 1 {
        index = length as isize - 1;
        fraction = 0.0;
    }
    (index as usize, fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_double_upscale_reads_half_the_position_minus_a_quarter() {
        let plane = Plane {
            width: 2,
            height: 1,
            data: vec![0.0, 100.0],
        };
        let doubled = plane.double_bilinear();
        assert_eq!(doubled.width, 4);
        assert_eq!(doubled.height, 2);
        assert_eq!(&doubled.data[..4], &[0.0, 25.0, 75.0, 100.0]);
    }

    #[test]
    fn a_flat_image_stays_flat_under_the_blur() {
        let plane = Plane {
            width: 9,
            height: 9,
            data: vec![7.0; 81],
        };
        let blurred = plane.gaussian_blur_path(1.2, Simd::available());
        assert!(blurred.data.iter().all(|&v| (v - 7.0).abs() < 1e-4));
    }

    #[test]
    fn the_sse2_blur_matches_the_scalar_blur() {
        for (width, height) in [(37, 29), (5, 7), (128, 3)] {
            let data: Vec<f32> = (0..width * height)
                .map(|index| ((index * 37) % 101) as f32 * 0.7 - 20.0)
                .collect();
            let plane = Plane {
                width,
                height,
                data,
            };
            for sigma in [0.8f32, 1.6, 3.2] {
                let without = plane.gaussian_blur_path(sigma, Simd::None);
                for path in [Simd::Sse2, Simd::Avx2] {
                    if !path.supported() {
                        continue;
                    }
                    let with_simd = plane.gaussian_blur_path(sigma, path);
                    assert_eq!(
                        with_simd.data, without.data,
                        "{width}x{height} sigma {sigma} {path:?}"
                    );
                }
            }
        }
    }
}
