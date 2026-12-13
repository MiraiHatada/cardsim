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
// Copyright (C) 2000-2008, Intel Corporation, all rights reserved.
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

use super::{Image8, Image8Buf};

/// 座標の固定小数点のビット数（`INTER_BITS`）と、その倍率（`1 << INTER_BITS`）。
const INTER_BITS: i32 = 5;
const INTER_TAB_SIZE: i32 = 1 << INTER_BITS;
/// 変換の係数を固定小数点で持つビット数（`MAX(10, INTER_BITS)`）と、その倍率。
const AB_BITS: i32 = 10;
const AB_SCALE: f64 = (1 << AB_BITS) as f64;
/// 重みのスケール（`INTER_REMAP_COEF_SCALE`）と、右へずらすビット数（`INTER_REMAP_COEF_BITS`）。
const COEF_SCALE: i64 = 1 << 15;
const COEF_BITS: i32 = 15;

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

    let elements = width * channels;
    for y in 0..height {
        let x0 = saturate_int((inverse[1] * y as f64 + inverse[2]) * AB_SCALE) + round_delta;
        let y0 = saturate_int((inverse[4] * y as f64 + inverse[5]) * AB_SCALE) + round_delta;
        let row = &mut out.data_mut()[y * elements..(y + 1) * elements];
        for (x, target) in row.chunks_exact_mut(channels).enumerate() {
            // OpenCVは座標を `int` で足すが、値の大きい行列でもあふれてパニックしないよう `i64` で足す。
            // OpenCVは `(X0 + adelta) >> (AB_BITS - INTER_BITS)` で1/32画素の位置にする。
            let sx_fixed = (i64::from(x0) + i64::from(a_delta[x])) >> (AB_BITS - INTER_BITS);
            let sy_fixed = (i64::from(y0) + i64::from(b_delta[x])) >> (AB_BITS - INTER_BITS);
            let sx = sx_fixed >> INTER_BITS;
            let sy = sy_fixed >> INTER_BITS;
            let fx = (sx_fixed & i64::from(INTER_TAB_SIZE - 1)) as i32;
            let fy = (sy_fixed & i64::from(INTER_TAB_SIZE - 1)) as i32;
            if sx >= source_width as i64 || sx + 1 < 0 || sy >= source_height as i64 || sy + 1 < 0 {
                continue;
            }
            let (wx0, wx1) = (INTER_TAB_SIZE - fx, fx);
            let (wy0, wy1) = (INTER_TAB_SIZE - fy, fy);
            let weights = [
                wy0 * wx0 * 32,
                wy0 * wx1 * 32,
                wy1 * wx0 * 32,
                wy1 * wx1 * 32,
            ];
            for (channel, target) in target.iter_mut().enumerate() {
                let mut sum = 0i64;
                for (tap, weight) in weights.iter().enumerate() {
                    let (tx, ty) = (sx + (tap & 1) as i64, sy + (tap >> 1) as i64);
                    if tx < 0 || ty < 0 || tx >= source_width as i64 || ty >= source_height as i64 {
                        continue;
                    }
                    let value =
                        source[(ty as usize * source_width + tx as usize) * channels + channel];
                    sum += i64::from(value) * i64::from(*weight);
                }
                let value = (sum + COEF_SCALE / 2) >> COEF_BITS;
                *target = value.clamp(0, 255) as u8;
            }
        }
    }
    Some(out)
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
