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
//! 8ビットの画像の型と、OpenCV 4.14.0の `imgproc` の関数。
//!
//! - 灰色の画像（[`GrayImage`]）と、SIFTが使うぼかし（`GaussianBlur`）。
//! - [`resize`]：拡大縮小（`resize` の `INTER_AREA` と `INTER_CUBIC`）。
//! - [`color`]：RGBから灰色とHSVへの変換（`cvtColor`）。
//! - [`templmatch`]：見本の照合（`matchTemplate` の `TM_CCOEFF_NORMED`）。
//! - [`warp`]：アフィン変換（`warpAffine` の `INTER_LINEAR`）。
//!
//! 端の扱いはOpenCVの既定。ぼかしは `BORDER_REFLECT_101`。
//! `INTER_CUBIC` と双線形の拡大（どちらかの軸を拡大する `INTER_AREA` を含む）は端の画素の複製。
//! どちらの軸も拡大しない `INTER_AREA` は画像に収まる範囲の面積の重み、`warpAffine` は0。色の変換は画素ごとで、端を扱わない。

pub mod color;
pub mod resize;
pub mod templmatch;
pub mod warp;

pub use color::{gray_from_rgb8, rgb_to_gray8, rgb_to_hsv8};
pub use resize::{Interpolation, resize};
pub use templmatch::{MatchScores, match_template};
pub use warp::warp_affine;

/// 8ビットの画像のチャンネル数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    /// 1チャンネル（灰色）。
    One,
    /// 3チャンネル（RGBの並び）。
    Three,
}

impl Channels {
    /// 1画素の値の数（チャンネル数）。
    pub fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Three => 3,
        }
    }
}

/// 8ビットの画像への参照。行優先で詰まっている。
#[derive(Clone, Copy, Debug)]
pub struct Image8<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    channels: Channels,
}

impl<'a> Image8<'a> {
    /// 画素の並びから作る。長さが `width * height * channels` でなければ `None`。
    pub fn new(data: &'a [u8], width: usize, height: usize, channels: Channels) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 || data.len() != pixels.checked_mul(channels.count())? {
            return None;
        }
        Some(Self {
            data,
            width,
            height,
            channels,
        })
    }

    /// 1チャンネルの画像として作る。
    pub fn gray(data: &'a [u8], width: usize, height: usize) -> Option<Self> {
        Self::new(data, width, height, Channels::One)
    }

    /// 3チャンネル（RGBの並び）の画像として作る。
    pub fn rgb(data: &'a [u8], width: usize, height: usize) -> Option<Self> {
        Self::new(data, width, height, Channels::Three)
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn channels(&self) -> Channels {
        self.channels
    }

    /// 1画素の値の数（チャンネル数）。
    pub fn channels_count(&self) -> usize {
        self.channels.count()
    }
}

/// 画素を所有する8ビットの画像。関数が作った画像を返すのに使う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image8Buf {
    data: Vec<u8>,
    width: usize,
    height: usize,
    channels: Channels,
}

impl Image8Buf {
    /// `width * height * channels` 個の0の画素から作る。大きさが0なら `None`。
    pub fn zeroed(width: usize, height: usize, channels: Channels) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 {
            return None;
        }
        Some(Self {
            data: vec![0; pixels.checked_mul(channels.count())?],
            width,
            height,
            channels,
        })
    }

    /// 画素の並びから作る。長さが `width * height * channels` でなければ `None`。
    pub fn from_vec(
        data: Vec<u8>,
        width: usize,
        height: usize,
        channels: Channels,
    ) -> Option<Self> {
        let pixels = width.checked_mul(height)?;
        if pixels == 0 || data.len() != pixels.checked_mul(channels.count())? {
            return None;
        }
        Some(Self {
            data,
            width,
            height,
            channels,
        })
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn channels(&self) -> Channels {
        self.channels
    }

    /// 1画素の値の数（チャンネル数）。
    pub fn channels_count(&self) -> usize {
        self.channels.count()
    }
}

/// 画素の並び。`u8` か `f32` のどちらでも受け取る。
#[derive(Clone, Copy, Debug)]
pub enum Gray<'a> {
    /// 8ビットの灰色（0〜255）。
    U8(&'a [u8]),
    /// 32ビットの灰色（SIFTの計算にそのまま使う）。
    F32(&'a [f32]),
}

/// 灰色の画像。幅・高さは画素の数で、`data` は行優先で詰まっている。
#[derive(Clone, Copy, Debug)]
pub struct GrayImage<'a> {
    data: Gray<'a>,
    width: usize,
    height: usize,
}

impl<'a> GrayImage<'a> {
    /// 8ビットの画素から作る。長さが `width * height` でなければ `None`。
    pub fn new_u8(data: &'a [u8], width: usize, height: usize) -> Option<Self> {
        (width > 0 && height > 0 && data.len() == width.checked_mul(height)?).then_some(Self {
            data: Gray::U8(data),
            width,
            height,
        })
    }

    /// 32ビットの画素から作る。長さが `width * height` でなければ `None`。
    pub fn new_f32(data: &'a [f32], width: usize, height: usize) -> Option<Self> {
        (width > 0 && height > 0 && data.len() == width.checked_mul(height)?).then_some(Self {
            data: Gray::F32(data),
            width,
            height,
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub(crate) fn to_plane(self) -> Plane {
        match self.data {
            Gray::U8(data) => Plane {
                width: self.width,
                height: self.height,
                data: data.iter().map(|&v| f32::from(v)).collect(),
            },
            Gray::F32(data) => Plane {
                width: self.width,
                height: self.height,
                data: data.to_vec(),
            },
        }
    }
}

/// crateの中で使う、詰まった `f32` の画像。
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

    /// 高さと幅を半分にし、画素を飛ばして取る（OpenCVの `INTER_NEAREST` と同じ）。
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

    /// 幅・高さを2倍にし、双線形で埋める（OpenCVの `resize(INTER_LINEAR)` と同じ座標の取り方）。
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

    /// 双線形で読む。画素の外は端の画素を複製する（OpenCVの `resize` と同じ）。
    fn sample_bilinear(&self, x: f32, y: f32) -> f32 {
        let (x0, fx) = border_sample(x, self.width);
        let (y0, fy) = border_sample(y, self.height);
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let top = self.at(y0, x0) + (self.at(y0, x1) - self.at(y0, x0)) * fx;
        let bottom = self.at(y1, x0) + (self.at(y1, x1) - self.at(y1, x0)) * fx;
        top + (bottom - top) * fy
    }

    /// 指定した経路でぼかす。経路の比べに使う。
    pub(crate) fn gaussian_blur_path(&self, sigma: f32, path: Simd) -> Self {
        let mut scratch = Vec::new();
        self.gaussian_blur_with_scratch(sigma, path, &mut scratch)
    }

    /// ガウスのぼかし。内側の画素は `path` の経路で処理する。
    ///
    /// `scratch` は横方向の結果を置く作業用で、層ごとに使い回す。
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

/// ぼかしと極値の探索に使う命令の経路。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Simd {
    /// 素の経路だけ。
    None,
    /// SSE2（x86_64は前提にしてよい）。
    Sse2,
    /// AVX2（実行時に検出する）。
    Avx2,
}

impl Simd {
    /// この機械で使える最も広い経路。
    pub(crate) fn available() -> Self {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            return Self::Avx2;
        }
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("sse2") {
            return Self::Sse2;
        }
        Self::None
    }

    /// この機械でその経路を使えるか。
    #[cfg(test)]
    pub(crate) fn supported(self) -> bool {
        match self {
            Self::None => true,
            #[cfg(target_arch = "x86_64")]
            Self::Sse2 => std::arch::is_x86_feature_detected!("sse2"),
            #[cfg(target_arch = "x86_64")]
            Self::Avx2 => std::arch::is_x86_feature_detected!("avx2"),
            #[cfg(not(target_arch = "x86_64"))]
            Self::Sse2 | Self::Avx2 => false,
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

/// `BORDER_REFLECT_101`（`gfedcb|abcdefgh|gfedcba`）で、画素の外の添字を画像の中へ折り返す。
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reflected_index_stays_inside() {
        assert_eq!(reflect101(-1, 5), 1);
        assert_eq!(reflect101(-2, 5), 2);
        assert_eq!(reflect101(5, 5), 3);
        assert_eq!(reflect101(6, 5), 2);
    }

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
