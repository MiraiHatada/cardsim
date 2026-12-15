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
// Copyright (C) 2000-2008, 2017, Intel Corporation, all rights reserved.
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
//! アフィン変換（OpenCVの `warpAffine` の `INTER_LINEAR`）。
//!
//! 端は `BORDER_CONSTANT` の0。OpenCVの固定小数点の `remap` の手順（`INTER_BITS` の5ビット）を
//! 移した。`matrix` はOpenCVの `warpAffine` と同じく順方向の変換（元の点を出力の点へ写す）で、
//! この関数の中で逆行列を求める。
//! 座標は行ごとに16画素ずつAVX2で求め、双線形の重みは2つずつに分けて16ビットの積和で計算する。

use crate::simd::Simd;
use crate::{Image8, Image8Buf};

/// 座標の固定小数点のビット数（`INTER_BITS`）と、その倍率（`1 << INTER_BITS`）。
const INTER_BITS: i32 = 5;
const INTER_TAB_SIZE: i32 = 1 << INTER_BITS;
/// 変換の係数を固定小数点で持つビット数（`MAX(10, INTER_BITS)`）と、その倍率。
const AB_BITS: i32 = 10;
const AB_SCALE: f64 = (1 << AB_BITS) as f64;

/// `matrix`（2行3列）で写した先の `width` × `height` の画像を作る。
///
/// 画像の外を読む所は0として扱う（`BORDER_CONSTANT`）。`matrix` の値が有限でない、
/// または幅・高さが0なら `None`。
pub fn warp_affine(
    image: Image8<'_>,
    matrix: &[f64; 6],
    width: usize,
    height: usize,
) -> Option<Image8Buf> {
    warp_affine_path(image, matrix, width, height, Simd::available())
}

/// 経路を指定してアフィン変換する。
pub(crate) fn warp_affine_path(
    image: Image8<'_>,
    matrix: &[f64; 6],
    width: usize,
    height: usize,
    path: Simd,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let pixels = width.checked_mul(height)?;
    crate::checked_allocation::<u8>(pixels.checked_mul(channels)?)?;
    crate::checked_allocation::<i32>(width)?;
    crate::checked_allocation::<i16>(width.checked_mul(2)?)?;
    crate::checked_allocation::<u16>(width)?;
    warp_affine_path_inner(image, matrix, width, height, path)
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn warp_affine_path_inner(
    image: Image8<'_>,
    matrix: &[f64; 6],
    width: usize,
    height: usize,
    path: Simd,
) -> Option<Image8Buf> {
    if width == 0 || height == 0 || matrix.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let inverse = invert_affine(matrix);
    let channels = image.channels_count();
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let round_delta = (1 << AB_BITS) / INTER_TAB_SIZE / 2;

    let mut a_delta = vec![0i32; width];
    let mut b_delta = vec![0i32; width];
    for (x, (a, b)) in a_delta.iter_mut().zip(b_delta.iter_mut()).enumerate() {
        *a = saturate_int(inverse[0] * x as f64 * AB_SCALE);
        *b = saturate_int(inverse[3] * x as f64 * AB_SCALE);
    }

    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2
        && channels <= 3
        && i16::try_from(source_width).is_ok()
        && i16::try_from(source_height).is_ok()
    {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        unsafe {
            warp_affine_avx2(
                source,
                source_width,
                source_height,
                channels,
                width,
                height,
                &inverse,
                &a_delta,
                &b_delta,
                round_delta,
                &mut out,
            );
        }
        return Some(out);
    }
    let _ = path;
    warp_affine_scalar(
        source,
        source_width,
        source_height,
        channels,
        width,
        height,
        &inverse,
        &a_delta,
        &b_delta,
        round_delta,
        &mut out,
    );
    Some(out)
}

/// 座標の表を1画素ずつ作る。AVX2の経路の残りに使う。
fn fill_row_scalar(
    x0: i32,
    y0: i32,
    a_delta: &[i32],
    b_delta: &[i32],
    xy: &mut [i16],
    fxy: &mut [u16],
) {
    let shift = AB_BITS - INTER_BITS;
    let mask = i64::from(INTER_TAB_SIZE - 1);
    for x in 0..fxy.len() {
        // OpenCV（`int`）やAVX2の経路と同じく、座標の加算は `i32` で巻き戻す。
        let tx = i64::from(x0.wrapping_add(a_delta[x]) >> shift);
        let ty = i64::from(y0.wrapping_add(b_delta[x]) >> shift);
        xy[x * 2] = saturate_i16(tx >> INTER_BITS);
        xy[x * 2 + 1] = saturate_i16(ty >> INTER_BITS);
        fxy[x] = (((ty & mask) << INTER_BITS) | (tx & mask)) as u16;
    }
}

/// 双線形補間で出力画素を求める。`sx`・`sy` は元画像の座標の整数部、`fxy` は両軸の小数部を詰めた値。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
fn remap_pixel_scalar(
    source: &[u8],
    source_width: usize,
    source_height: usize,
    channels: usize,
    sx: i64,
    sy: i64,
    fxy: u16,
    target: &mut [u8],
) {
    let (width, height) = (source_width as i64, source_height as i64);
    if sx >= width || sx < -1 || sy >= height || sy < -1 {
        target.fill(0);
        return;
    }
    let fx = i32::from(fxy & (INTER_TAB_SIZE as u16 - 1));
    let fy = i32::from(fxy >> INTER_BITS);
    let wx0 = INTER_TAB_SIZE - fx;
    let wx1 = fx;
    let wy0 = INTER_TAB_SIZE - fy;
    let wy1 = fy;
    // 重みの分母は `32 * 32`。積和を求めてから10ビット右にずらす。
    let weights = [wx0 * wy0, wx1 * wy0, wx0 * wy1, wx1 * wy1];
    let corners = [(sx, sy), (sx + 1, sy), (sx, sy + 1), (sx + 1, sy + 1)];
    for channel in 0..channels {
        let mut sum = 0i32;
        for (tap, &(tx, ty)) in corners.iter().enumerate() {
            if tx < 0 || ty < 0 || tx >= width || ty >= height {
                continue;
            }
            let value = source[(ty as usize * source_width + tx as usize) * channels + channel];
            sum += i32::from(value) * weights[tap];
        }
        let value = (sum + 512) >> 10;
        target[channel] = value.clamp(0, 255) as u8;
    }
}

/// 座標の表から1行分の双線形の値を素の経路で求める。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
fn remap_row_scalar(
    source: &[u8],
    source_width: usize,
    source_height: usize,
    channels: usize,
    width: usize,
    xy: &[i16],
    fxy: &[u16],
    row: &mut [u8],
) {
    for x in 0..width {
        let sx = i64::from(xy[x * 2]);
        let sy = i64::from(xy[x * 2 + 1]);
        remap_pixel_scalar(
            source,
            source_width,
            source_height,
            channels,
            sx,
            sy,
            fxy[x],
            &mut row[x * channels..(x + 1) * channels],
        );
    }
}

/// アフィン変換を素の経路で求める。
/// 座標の加算は `i32` で巻き戻し、その後の整数部と小数部は `i64` で扱う。
/// `i16` の表に詰めないので、32768以上の寸法の画像でも座標を保つ。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
fn warp_affine_scalar(
    source: &[u8],
    source_width: usize,
    source_height: usize,
    channels: usize,
    width: usize,
    height: usize,
    inverse: &[f64; 6],
    a_delta: &[i32],
    b_delta: &[i32],
    round_delta: i32,
    out: &mut Image8Buf,
) {
    let elements = width * channels;
    let shift = AB_BITS - INTER_BITS;
    let mask = i64::from(INTER_TAB_SIZE - 1);
    for y in 0..height {
        let x0 =
            saturate_int((inverse[1] * y as f64 + inverse[2]) * AB_SCALE).wrapping_add(round_delta);
        let y0 =
            saturate_int((inverse[4] * y as f64 + inverse[5]) * AB_SCALE).wrapping_add(round_delta);
        let row = &mut out.data_mut()[y * elements..(y + 1) * elements];
        for x in 0..width {
            let sx_fixed = i64::from(x0.wrapping_add(a_delta[x]) >> shift);
            let sy_fixed = i64::from(y0.wrapping_add(b_delta[x]) >> shift);
            let sx = sx_fixed >> INTER_BITS;
            let sy = sy_fixed >> INTER_BITS;
            let fx = (sx_fixed & mask) as u16;
            let fy = (sy_fixed & mask) as u16;
            let fxy = (fy << INTER_BITS) | fx;
            remap_pixel_scalar(
                source,
                source_width,
                source_height,
                channels,
                sx,
                sy,
                fxy,
                &mut row[x * channels..(x + 1) * channels],
            );
        }
    }
}

/// 1行分の座標をAVX2で求める（OpenCVの `warpAffineBlockline` と同じ形）。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fill_row_avx2(
    x0: i32,
    y0: i32,
    a_delta: &[i32],
    b_delta: &[i32],
    xy: &mut [i16],
    fxy: &mut [u16],
) {
    use std::arch::x86_64::{
        _mm256_add_epi32, _mm256_adds_epi16, _mm256_and_si256, _mm256_loadu_si256,
        _mm256_packs_epi32, _mm256_permute4x64_epi64, _mm256_set1_epi32, _mm256_slli_epi16,
        _mm256_srai_epi32, _mm256_storeu_si256, _mm256_unpackhi_epi16, _mm256_unpacklo_epi16,
    };
    let width = fxy.len();
    const SHIFT: i32 = AB_BITS - INTER_BITS;
    let mask = _mm256_set1_epi32(INTER_TAB_SIZE - 1);
    let vx0 = _mm256_set1_epi32(x0);
    let vy0 = _mm256_set1_epi32(y0);
    let mut x = 0;
    while x + 16 <= width {
        // SAFETY: `x + 16 <= width` なので、入力の `a_delta`・`b_delta` と出力の `xy`・`fxy` は範囲内。
        unsafe {
            let ax0 = _mm256_loadu_si256(a_delta.as_ptr().add(x).cast());
            let ax1 = _mm256_loadu_si256(a_delta.as_ptr().add(x + 8).cast());
            let by0 = _mm256_loadu_si256(b_delta.as_ptr().add(x).cast());
            let by1 = _mm256_loadu_si256(b_delta.as_ptr().add(x + 8).cast());
            let tx0 = _mm256_srai_epi32(_mm256_add_epi32(vx0, ax0), SHIFT);
            let tx1 = _mm256_srai_epi32(_mm256_add_epi32(vx0, ax1), SHIFT);
            let ty0 = _mm256_srai_epi32(_mm256_add_epi32(vy0, by0), SHIFT);
            let ty1 = _mm256_srai_epi32(_mm256_add_epi32(vy0, by1), SHIFT);
            let fx = _mm256_packs_epi32(_mm256_and_si256(tx0, mask), _mm256_and_si256(tx1, mask));
            let fy = _mm256_packs_epi32(_mm256_and_si256(ty0, mask), _mm256_and_si256(ty1, mask));
            let sx = _mm256_packs_epi32(
                _mm256_srai_epi32(tx0, INTER_BITS),
                _mm256_srai_epi32(tx1, INTER_BITS),
            );
            let sy = _mm256_packs_epi32(
                _mm256_srai_epi32(ty0, INTER_BITS),
                _mm256_srai_epi32(ty1, INTER_BITS),
            );
            let fxy_vec = _mm256_permute4x64_epi64(
                _mm256_adds_epi16(fx, _mm256_slli_epi16(fy, INTER_BITS)),
                0xd8,
            );
            _mm256_storeu_si256(
                xy.as_mut_ptr().add(x * 2).cast(),
                _mm256_unpacklo_epi16(sx, sy),
            );
            _mm256_storeu_si256(
                xy.as_mut_ptr().add(x * 2 + 16).cast(),
                _mm256_unpackhi_epi16(sx, sy),
            );
            _mm256_storeu_si256(fxy.as_mut_ptr().add(x).cast(), fxy_vec);
        }
        x += 16;
    }
    if x < width {
        // 残りは素の経路と同じ式で求める。
        let tail_xy = &mut xy[x * 2..];
        let tail_fxy = &mut fxy[x..];
        fill_row_scalar(x0, y0, &a_delta[x..], &b_delta[x..], tail_xy, tail_fxy);
    }
}

/// アフィン変換をAVX2で求める。
///
/// 座標の表は `WarpAffineInvoker` と同じく1行ずつ作る。
/// 補間に必要な画素が画像内に収まる区間では `RemapVec_8u` の形で双線形補間をベクトル化する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
unsafe fn warp_affine_avx2(
    source: &[u8],
    source_width: usize,
    source_height: usize,
    channels: usize,
    width: usize,
    height: usize,
    inverse: &[f64; 6],
    a_delta: &[i32],
    b_delta: &[i32],
    round_delta: i32,
    out: &mut Image8Buf,
) {
    let mut xy = vec![0i16; width * 2];
    let mut fxy = vec![0u16; width];
    let elements = width * channels;
    let (width1, height1) = if channels == 1 {
        (source_width as i32 - 1, source_height as i32 - 1)
    } else {
        (source_width as i32 - 2, source_height as i32 - 1)
    };
    for y in 0..height {
        let x0 =
            saturate_int((inverse[1] * y as f64 + inverse[2]) * AB_SCALE).wrapping_add(round_delta);
        let y0 =
            saturate_int((inverse[4] * y as f64 + inverse[5]) * AB_SCALE).wrapping_add(round_delta);
        // SAFETY: `fill_row_avx2` はAVX2を検出した関数から呼ぶ。
        unsafe { fill_row_avx2(x0, y0, a_delta, b_delta, &mut xy, &mut fxy) };
        let row = &mut out.data_mut()[y * elements..(y + 1) * elements];
        if channels == 1 {
            let mut x = 0;
            while x + 8 <= width {
                let mut all_inside = true;
                for k in 0..8 {
                    let sx = i32::from(xy[(x + k) * 2]);
                    let sy = i32::from(xy[(x + k) * 2 + 1]);
                    if sx < 0 || sy < 0 || sx >= width1 || sy >= height1 {
                        all_inside = false;
                        break;
                    }
                }
                if all_inside {
                    // SAFETY: 8画素とも内側で、読み書きの範囲は行の中にある。
                    unsafe {
                        warp_8_cn1_avx2(
                            source,
                            source_width,
                            &xy,
                            &fxy,
                            x,
                            row.as_mut_ptr().add(x),
                        );
                    }
                    x += 8;
                } else {
                    for k in 0..8 {
                        let index = x + k;
                        let sx = i32::from(xy[index * 2]);
                        let sy = i32::from(xy[index * 2 + 1]);
                        remap_pixel_scalar(
                            source,
                            source_width,
                            source_height,
                            1,
                            i64::from(sx),
                            i64::from(sy),
                            fxy[index],
                            &mut row[index..index + 1],
                        );
                    }
                    x += 8;
                }
            }
            for index in x..width {
                let sx = i32::from(xy[index * 2]);
                let sy = i32::from(xy[index * 2 + 1]);
                remap_pixel_scalar(
                    source,
                    source_width,
                    source_height,
                    1,
                    i64::from(sx),
                    i64::from(sy),
                    fxy[index],
                    &mut row[index..index + 1],
                );
            }
        } else if channels == 3 {
            let mut x = 0;
            while x + 2 <= width {
                let inside0 = {
                    let sx = i32::from(xy[x * 2]);
                    let sy = i32::from(xy[x * 2 + 1]);
                    sx >= 0 && sy >= 0 && sx < width1 && sy < height1
                };
                let inside1 = {
                    let sx = i32::from(xy[(x + 1) * 2]);
                    let sy = i32::from(xy[(x + 1) * 2 + 1]);
                    sx >= 0 && sy >= 0 && sx < width1 && sy < height1
                };
                if inside0 && inside1 {
                    // SAFETY: 2画素とも内側で、読み書きの範囲は行の中にある。
                    unsafe {
                        warp_2_cn3_avx2(
                            source,
                            source_width,
                            &xy,
                            &fxy,
                            x,
                            row.as_mut_ptr().add(x * 3),
                        );
                    }
                    x += 2;
                } else {
                    for k in 0..2 {
                        let index = x + k;
                        let sx = i32::from(xy[index * 2]);
                        let sy = i32::from(xy[index * 2 + 1]);
                        remap_pixel_scalar(
                            source,
                            source_width,
                            source_height,
                            3,
                            i64::from(sx),
                            i64::from(sy),
                            fxy[index],
                            &mut row[index * 3..index * 3 + 3],
                        );
                    }
                    x += 2;
                }
            }
            for index in x..width {
                let sx = i32::from(xy[index * 2]);
                let sy = i32::from(xy[index * 2 + 1]);
                remap_pixel_scalar(
                    source,
                    source_width,
                    source_height,
                    3,
                    i64::from(sx),
                    i64::from(sy),
                    fxy[index],
                    &mut row[index * 3..index * 3 + 3],
                );
            }
        } else {
            remap_row_scalar(
                source,
                source_width,
                source_height,
                channels,
                width,
                &xy,
                &fxy,
                row,
            );
        }
    }
}

/// 1チャンネル画像の双線形補間。AVX2で8画素分を書き込む。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn warp_8_cn1_avx2(
    source: &[u8],
    source_width: usize,
    xy: &[i16],
    fxy: &[u16],
    x: usize,
    target: *mut u8,
) {
    use std::arch::x86_64::{
        _mm_loadu_si128, _mm_packus_epi16, _mm_packus_epi32, _mm_storel_epi64, _mm256_add_epi32,
        _mm256_and_si256, _mm256_castsi256_si128, _mm256_cvtepu8_epi16, _mm256_cvtepu16_epi32,
        _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_mullo_epi32,
        _mm256_or_si256, _mm256_set1_epi32, _mm256_slli_epi32, _mm256_srai_epi32,
        _mm256_srli_epi32, _mm256_storeu_si256, _mm256_sub_epi32,
    };
    // SAFETY: `x..x + 8` は内側の範囲にある。入力の `xy` の16要素は範囲内にある。
    unsafe {
        let xy_vec = _mm256_loadu_si256(xy.as_ptr().add(x * 2).cast());
        let stride = _mm256_set1_epi32(1 | (i32::from(source_width as i16) << 16));
        let offsets_vec = _mm256_madd_epi16(xy_vec, stride);
        let mut offsets = [0i32; 8];
        _mm256_storeu_si256(offsets.as_mut_ptr().cast(), offsets_vec);
        let mut top = [0u16; 8];
        let mut bottom = [0u16; 8];
        for k in 0..8 {
            let offset = offsets[k] as usize;
            top[k] = source.as_ptr().add(offset).cast::<u16>().read_unaligned();
            bottom[k] = source
                .as_ptr()
                .add(offset + source_width)
                .cast::<u16>()
                .read_unaligned();
        }
        let top_bytes = _mm_loadu_si128(top.as_ptr().cast());
        let bottom_bytes = _mm_loadu_si128(bottom.as_ptr().cast());
        let top16 = _mm256_cvtepu8_epi16(top_bytes);
        let bottom16 = _mm256_cvtepu8_epi16(bottom_bytes);

        let fxy_vec = _mm256_cvtepu16_epi32(_mm_loadu_si128(fxy.as_ptr().add(x).cast()));
        let mask = _mm256_set1_epi32(INTER_TAB_SIZE - 1);
        let thirty_two = _mm256_set1_epi32(INTER_TAB_SIZE);
        let fx = _mm256_and_si256(fxy_vec, mask);
        let fy = _mm256_srli_epi32(fxy_vec, INTER_BITS);
        let wx0 = _mm256_sub_epi32(thirty_two, fx);
        let wy0 = _mm256_sub_epi32(thirty_two, fy);
        let w0 = _mm256_mullo_epi32(wx0, wy0);
        let w1 = _mm256_mullo_epi32(fx, wy0);
        let w2 = _mm256_mullo_epi32(wx0, fy);
        let w3 = _mm256_mullo_epi32(fx, fy);
        let pair01 = _mm256_or_si256(w0, _mm256_slli_epi32(w1, 16));
        let pair23 = _mm256_or_si256(w2, _mm256_slli_epi32(w3, 16));
        let sum = _mm256_add_epi32(
            _mm256_madd_epi16(top16, pair01),
            _mm256_madd_epi16(bottom16, pair23),
        );
        let rounded = _mm256_srai_epi32(_mm256_add_epi32(sum, _mm256_set1_epi32(512)), 10);
        let packed16 = _mm_packus_epi32(
            _mm256_castsi256_si128(rounded),
            _mm256_extracti128_si256(rounded, 1),
        );
        let packed8 = _mm_packus_epi16(packed16, packed16);
        _mm_storel_epi64(target.cast(), packed8);
    }
}

/// 3チャンネル画像の双線形補間。AVX2で2画素分（6バイト）を書き込む。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn warp_2_cn3_avx2(
    source: &[u8],
    source_width: usize,
    xy: &[i16],
    fxy: &[u16],
    x: usize,
    target: *mut u8,
) {
    use std::arch::x86_64::{
        _mm_cvtsi128_si32, _mm_extract_epi16, _mm_loadl_epi64, _mm_packus_epi16, _mm_packus_epi32,
        _mm_set1_epi32, _mm_setr_epi8, _mm_shuffle_epi8, _mm_unpacklo_epi64, _mm256_add_epi32,
        _mm256_castsi256_si128, _mm256_cvtepu8_epi16, _mm256_extracti128_si256, _mm256_madd_epi16,
        _mm256_set_m128i, _mm256_set1_epi32, _mm256_srai_epi32,
    };
    let shuffle_mask = _mm_setr_epi8(0, 3, 1, 4, 2, 5, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1);
    let compact_mask = _mm_setr_epi8(0, 1, 2, 4, 5, 6, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1);
    // SAFETY: 2画素とも内側で、各行から8バイト読む範囲は行の中にある。
    unsafe {
        let sx0 = i32::from(xy[x * 2]);
        let sy0 = i32::from(xy[x * 2 + 1]);
        let sx1 = i32::from(xy[(x + 1) * 2]);
        let sy1 = i32::from(xy[(x + 1) * 2 + 1]);
        let offset0 = (sy0 as usize * source_width + sx0 as usize) * 3;
        let offset1 = (sy1 as usize * source_width + sx1 as usize) * 3;
        let bottom_step = source_width * 3;
        let top0 = _mm_loadl_epi64(source.as_ptr().add(offset0).cast());
        let top1 = _mm_loadl_epi64(source.as_ptr().add(offset1).cast());
        let bottom0 = _mm_loadl_epi64(source.as_ptr().add(offset0 + bottom_step).cast());
        let bottom1 = _mm_loadl_epi64(source.as_ptr().add(offset1 + bottom_step).cast());
        let top_bytes = _mm_unpacklo_epi64(
            _mm_shuffle_epi8(top0, shuffle_mask),
            _mm_shuffle_epi8(top1, shuffle_mask),
        );
        let bottom_bytes = _mm_unpacklo_epi64(
            _mm_shuffle_epi8(bottom0, shuffle_mask),
            _mm_shuffle_epi8(bottom1, shuffle_mask),
        );
        let top16 = _mm256_cvtepu8_epi16(top_bytes);
        let bottom16 = _mm256_cvtepu8_epi16(bottom_bytes);

        let weights = |index: usize| -> (i32, i32) {
            let value = fxy[index];
            let fx = i32::from(value & 31);
            let fy = i32::from(value >> INTER_BITS);
            let wx0 = INTER_TAB_SIZE - fx;
            let wy0 = INTER_TAB_SIZE - fy;
            (
                (wx0 * wy0) | ((fx * wy0) << 16),
                (wx0 * fy) | ((fx * fy) << 16),
            )
        };
        let (pair01_0, pair23_0) = weights(x);
        let (pair01_1, pair23_1) = weights(x + 1);
        let p01 = _mm256_set_m128i(_mm_set1_epi32(pair01_1), _mm_set1_epi32(pair01_0));
        let p23 = _mm256_set_m128i(_mm_set1_epi32(pair23_1), _mm_set1_epi32(pair23_0));
        let sum = _mm256_add_epi32(
            _mm256_madd_epi16(top16, p01),
            _mm256_madd_epi16(bottom16, p23),
        );
        let rounded = _mm256_srai_epi32(_mm256_add_epi32(sum, _mm256_set1_epi32(512)), 10);
        let packed16 = _mm_packus_epi32(
            _mm256_castsi256_si128(rounded),
            _mm256_extracti128_si256(rounded, 1),
        );
        let packed8 = _mm_packus_epi16(packed16, packed16);
        let compact = _mm_shuffle_epi8(packed8, compact_mask);
        let low = _mm_cvtsi128_si32(compact);
        target.cast::<i32>().write_unaligned(low);
        let high = _mm_extract_epi16(compact, 2) as u16;
        target.add(4).cast::<u16>().write_unaligned(high);
    }
}

/// アフィン変換の逆行列（OpenCVの `warpAffine` と同じ式）。
fn invert_affine(matrix: &[f64; 6]) -> [f64; 6] {
    let determinant = matrix[0] * matrix[4] - matrix[1] * matrix[3];
    let determinant = if determinant != 0.0 {
        1.0 / determinant
    } else {
        0.0
    };
    let a11 = matrix[4] * determinant;
    let a22 = matrix[0] * determinant;
    let a12 = -matrix[1] * determinant;
    let a21 = -matrix[3] * determinant;
    let b1 = -a11 * matrix[2] - a12 * matrix[5];
    let b2 = -a21 * matrix[2] - a22 * matrix[5];
    [a11, a12, b1, a21, a22, b2]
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

/// `i16` の範囲に収めてから変換する（`saturate_cast<short>`）。
fn saturate_i16(value: i64) -> i16 {
    value.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    fn rotation(degrees: f64, scale: f64, dx: f64, dy: f64) -> [f64; 6] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [scale * cos, -scale * sin, dx, scale * sin, scale * cos, dy]
    }

    #[test]
    fn a_wide_or_tall_image_keeps_its_coordinates() {
        let long = 32_770usize;
        let matrix = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let row: Vec<u8> = (0..long).map(|x| (x % 251) as u8).collect();
        let column: Vec<u8> = (0..long).map(|y| (y % 241) as u8).collect();
        let images = [
            (
                Image8::new(&row, long, 1, Channels::One).expect("a valid image"),
                long,
                1,
                &row[..],
            ),
            (
                Image8::new(&column, 1, long, Channels::One).expect("a valid image"),
                1,
                long,
                &column[..],
            ),
        ];
        for (image, width, height, expected) in images {
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual =
                    warp_affine_path(image, &matrix, width, height, path).expect("cv warps");
                assert_eq!(actual.data(), expected, "{width}x{height} {path:?}");
            }
        }
    }

    #[test]
    fn a_wrapping_coordinate_matches_across_the_paths() {
        let image = Image8::new(&[1u8; 16], 16, 1, Channels::One).expect("a valid image");
        let matrix = [-1.0 / 2097152.0, 0.0, -1.0, 0.0, 1.0, 0.0];
        let expected = warp_affine_path(image, &matrix, 16, 1, Simd::None).expect("cv warps");
        for path in PATHS {
            if !path.supported() {
                continue;
            }
            let actual = warp_affine_path(image, &matrix, 16, 1, path).expect("cv warps");
            assert_eq!(actual.data(), expected.data(), "{path:?}");
        }
    }

    #[test]
    fn the_warp_paths_agree() {
        let matrices = [
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            [1.0, 0.0, 1.5, 0.0, 1.0, -2.25],
            rotation(15.0, 1.0, 0.0, 0.0),
            rotation(-40.0, 1.0, 3.0, 4.0),
            rotation(0.0, 0.8, 0.0, 0.0),
            rotation(10.0, 1.2, -1.0, 0.5),
            [1.0, 0.3, 0.0, 0.1, 1.0, 0.0],
            [0.5, 0.0, 0.25, 0.0, 0.5, 0.25],
        ];
        for &(source_width, source_height, width, height) in &[
            (40usize, 30usize, 40usize, 30usize),
            (37, 29, 24, 18),
            (16, 16, 33, 31),
            (5, 7, 5, 7),
            (64, 48, 96, 72),
        ] {
            for channels in [Channels::One, Channels::Three] {
                let count = source_width * source_height * channels.count();
                let mut seed = source_width as u64 * 31 + source_height as u64;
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
                for matrix in matrices {
                    let expected = warp_affine_path(image, &matrix, width, height, Simd::None)
                        .expect("cv warps");
                    for path in PATHS {
                        if !path.supported() {
                            continue;
                        }
                        let actual = warp_affine_path(image, &matrix, width, height, path)
                            .expect("cv warps");
                        assert_eq!(
                            actual.data(),
                            expected.data(),
                            "{source_width}x{source_height} -> {width}x{height} x{} {matrix:?} {path:?}",
                            channels.count()
                        );
                    }
                }
            }
        }
    }
}
