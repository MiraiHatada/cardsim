// OpenCV 4.14.0の `modules/imgproc/src/resize.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
//! 拡大縮小（OpenCVの `resize`）。
//!
//! - [`Interpolation::Area`]（`INTER_AREA`）：どちらの軸も拡大しないときは、画素を覆う面積の重み（`f32`）で平均する。
//!   どちらかの軸を拡大するときは、OpenCVと同じく `INTER_LINEAR` の係数を求める経路（`area_mode`）で双線形に読む。
//! - [`Interpolation::Cubic`]（`INTER_CUBIC`）：4つの画素の3次畳み込み。
//!
//! 端の画素を複製する（`BORDER_REPLICATE`）のは、`INTER_CUBIC` と、どちらかの軸を拡大する `INTER_AREA`。
//! どちらの軸も拡大しない `INTER_AREA` は端を複製せず、画像に収まる範囲の面積の重みで平均する。
//! 双線形と3次畳み込みの `u8` の重みは、OpenCVの固定小数点（`INTER_RESIZE_COEF_SCALE` の11ビット）で持つ。

use super::{Image8, Image8Buf};

/// 拡大縮小の補間の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    /// 画素を足し合わせて平均する（`INTER_AREA`）。拡大では双線形になる。
    Area,
    /// 4つの画素の3次畳み込み（`INTER_CUBIC`）。
    Cubic,
}

/// 固定小数点の重みのスケール（`INTER_RESIZE_COEF_SCALE`）。
const COEF_SCALE: f32 = (1 << 11) as f32;
/// 縦方向の足し算の後に右へずらすビット数（`INTER_RESIZE_COEF_BITS * 2`）。
const VERTICAL_BITS: i64 = 22;
/// 縦方向の丸めのために足す値（`1 << (VERTICAL_BITS - 1)`）。
const VERTICAL_DELTA: i64 = 1 << (VERTICAL_BITS - 1);

/// 画像を `width` × `height` に拡大縮小する。
///
/// `width` か `height` が0なら `None`。`Interpolation::Area` は縮小にも拡大にも使える。
pub fn resize(
    image: Image8<'_>,
    width: usize,
    height: usize,
    interpolation: Interpolation,
) -> Option<Image8Buf> {
    let (source_width, source_height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    // OpenCVは大きさが同じなら中身を写すだけ（`resize` の `dsize == ssize`）。
    if width == source_width && height == source_height {
        return Image8Buf::from_vec(image.data().to_vec(), width, height, image.channels());
    }
    let inv_scale_x = width as f64 / source_width as f64;
    let inv_scale_y = height as f64 / source_height as f64;
    let scale_x = 1.0 / inv_scale_x;
    let scale_y = 1.0 / inv_scale_y;
    let area_mode = interpolation == Interpolation::Area;
    if area_mode && scale_x >= 1.0 && scale_y >= 1.0 {
        let iscale_x = saturate_int(scale_x);
        let iscale_y = saturate_int(scale_y);
        let is_integer_x = (scale_x - f64::from(iscale_x)).abs() < f64::EPSILON;
        let is_integer_y = (scale_y - f64::from(iscale_y)).abs() < f64::EPSILON;
        if is_integer_x && is_integer_y {
            return resize_area_fast(image, width, height, iscale_x as usize, iscale_y as usize);
        }
        return resize_area(image, width, height, scale_x, scale_y);
    }
    let ksize = if interpolation == Interpolation::Cubic {
        4
    } else {
        2
    };
    resize_generic(
        image,
        width,
        height,
        scale_x,
        scale_y,
        inv_scale_x,
        inv_scale_y,
        area_mode,
        ksize,
    )
}

/// 整数倍の縮小（`resizeAreaFast_`）。画素を足し合わせて面積で割る。
fn resize_area_fast(
    image: Image8<'_>,
    width: usize,
    height: usize,
    scale_x: usize,
    scale_y: usize,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let elements = width * channels;
    let area = scale_x * scale_y;
    let scale = 1.0f32 / area as f32;
    for dy in 0..height {
        let sy0 = dy * scale_y;
        if sy0 >= source_height {
            continue;
        }
        let row = &mut out.data_mut()[dy * elements..(dy + 1) * elements];
        if sy0 + scale_y <= source_height {
            if scale_x == 2 && scale_y == 2 {
                // OpenCVの2×2の速い経路は、4つの和に2を足して2ビット右へずらす（丸めが違う）。
                for dx in 0..elements {
                    let x0 = (dx / channels) * 2;
                    let channel = dx % channels;
                    let at = |x: usize, y: usize| {
                        i32::from(source[(y * source_width + x) * channels + channel])
                    };
                    let sum = at(x0, sy0) + at(x0 + 1, sy0) + at(x0, sy0 + 1) + at(x0 + 1, sy0 + 1);
                    row[dx] = ((sum + 2) >> 2) as u8;
                }
                continue;
            }
            for dx in 0..elements {
                let x0 = (dx / channels) * scale_x;
                let channel = dx % channels;
                let mut sum = 0i32;
                for sy in 0..scale_y {
                    for sx in 0..scale_x {
                        sum += i32::from(
                            source[((sy0 + sy) * source_width + x0 + sx) * channels + channel],
                        );
                    }
                }
                row[dx] = saturate_uchar_f32(sum as f32 * scale);
            }
        } else {
            // 下端で画素が足りない行は、ある画素だけで平均する。
            for dx in 0..elements {
                let x0 = (dx / channels) * scale_x;
                let channel = dx % channels;
                let mut sum = 0i32;
                let mut count = 0i32;
                for sy in 0..scale_y {
                    if sy0 + sy >= source_height {
                        break;
                    }
                    for sx in 0..scale_x {
                        if x0 + sx >= source_width {
                            break;
                        }
                        sum += i32::from(
                            source[((sy0 + sy) * source_width + x0 + sx) * channels + channel],
                        );
                        count += 1;
                    }
                }
                row[dx] = if count == 0 {
                    0
                } else {
                    saturate_uchar_f32(sum as f32 / count as f32)
                };
            }
        }
    }
    Some(out)
}

/// 出力の画素が読む元の位置と重み（`DecimateAlpha`）。
struct Tap {
    di: usize,
    si: usize,
    alpha: f32,
}

/// 縮小の重みの表を作る（`computeResizeAreaTab`）。
fn area_taps(source: usize, destination: usize, channels: usize, scale: f64) -> Vec<Tap> {
    let mut taps = Vec::with_capacity(source * 2);
    for dx in 0..destination {
        let fsx1 = dx as f64 * scale;
        let fsx2 = fsx1 + scale;
        let cell_width = scale.min(source as f64 - fsx1);
        let mut sx1 = fsx1.ceil() as i64;
        let mut sx2 = fsx2.floor() as i64;
        sx2 = sx2.min(source as i64 - 1);
        sx1 = sx1.min(sx2);
        if sx1 as f64 - fsx1 > 1e-3 {
            taps.push(Tap {
                di: dx * channels,
                si: (sx1 as usize - 1) * channels,
                alpha: ((sx1 as f64 - fsx1) / cell_width) as f32,
            });
        }
        for sx in sx1..sx2 {
            taps.push(Tap {
                di: dx * channels,
                si: sx as usize * channels,
                alpha: (1.0 / cell_width) as f32,
            });
        }
        if fsx2 - sx2 as f64 > 1e-3 {
            taps.push(Tap {
                di: dx * channels,
                si: sx2 as usize * channels,
                alpha: ((fsx2 - sx2 as f64).min(1.0).min(cell_width) / cell_width) as f32,
            });
        }
    }
    taps
}

/// 整数倍でない縮小（`resizeArea_`）。横と縦の重みの表を掛ける。
fn resize_area(
    image: Image8<'_>,
    width: usize,
    height: usize,
    scale_x: f64,
    scale_y: f64,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let x_taps = area_taps(source_width, width, channels, scale_x);
    let y_taps = area_taps(source_height, height, 1, scale_y);
    let elements = width * channels;
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let mut sum = vec![0.0f32; elements];
    let mut buffer = vec![0.0f32; elements];
    let mut next = 0;
    for dy in 0..height {
        sum.fill(0.0);
        while next < y_taps.len() && y_taps[next].di == dy {
            let beta = y_taps[next].alpha;
            let source_row = y_taps[next].si * source_width * channels;
            buffer.fill(0.0);
            for tap in &x_taps {
                for channel in 0..channels {
                    buffer[tap.di + channel] +=
                        f32::from(source[source_row + tap.si + channel]) * tap.alpha;
                }
            }
            for (total, value) in sum.iter_mut().zip(&buffer) {
                *total += beta * value;
            }
            next += 1;
        }
        let row = &mut out.data_mut()[dy * elements..(dy + 1) * elements];
        for (target, &value) in row.iter_mut().zip(&sum) {
            *target = saturate_uchar_f32(value);
        }
    }
    Some(out)
}

/// 双線形と3次畳み込みの共通の手順（`resize` の一般の経路と `resizeGeneric_Invoker`）。
///
/// 横方向を先に整数で求め、その結果を縦方向に足してから固定小数点の桁を戻す。分けて求めるのはOpenCVと同じ。
/// 双線形は途中で切り捨てるので、2次元の積を1回で足すと丸めが変わる。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
fn resize_generic(
    image: Image8<'_>,
    width: usize,
    height: usize,
    scale_x: f64,
    scale_y: f64,
    inv_scale_x: f64,
    inv_scale_y: f64,
    area_mode: bool,
    ksize: usize,
) -> Option<Image8Buf> {
    let channels = image.channels_count();
    let (source_width, source_height) = (image.width(), image.height());
    let source = image.data();
    let ksize2 = ksize / 2;
    let mut xofs = vec![0i64; width];
    let mut alpha = vec![0i16; width * ksize];
    for dx in 0..width {
        let (mut sx, mut fx) = source_position(dx, scale_x, inv_scale_x, area_mode);
        if ksize == 2 {
            // 双線形は画素の外を読まないよう、位置と端数を端の画素に寄せる（OpenCVの `resize`）。
            if sx < 0 {
                fx = 0.0;
                sx = 0;
            }
            if sx >= source_width as i64 - 1 {
                fx = 0.0;
                sx = source_width as i64 - 1;
            }
        }
        xofs[dx] = sx;
        let coefficients = coefficients(fx, ksize);
        for k in 0..ksize {
            alpha[dx * ksize + k] = fixed_coefficient(coefficients[k]);
        }
    }
    let mut yofs = vec![0i64; height];
    let mut beta = vec![0i16; height * ksize];
    for dy in 0..height {
        let (sy, fy) = source_position(dy, scale_y, inv_scale_y, area_mode);
        yofs[dy] = sy;
        let coefficients = coefficients(fy, ksize);
        for k in 0..ksize {
            beta[dy * ksize + k] = fixed_coefficient(coefficients[k]);
        }
    }

    let elements = width * channels;
    let mut out = Image8Buf::zeroed(width, height, image.channels())?;
    let mut rows = vec![vec![0i32; elements]; ksize];
    let mut row_source = vec![usize::MAX; ksize];
    for dy in 0..height {
        let sy0 = yofs[dy];
        for k in 0..ksize {
            let sy =
                (sy0 - ksize2 as i64 + 1 + k as i64).clamp(0, source_height as i64 - 1) as usize;
            // 直前に求めた行を使い回す（OpenCVの `prev_sy` と同じ）。
            // 探すのは `k` 以降の枠だけで、見つけた行は `k` の枠へ写す。
            match (k..ksize).find(|&slot| row_source[slot] == sy) {
                Some(slot) => {
                    if slot > k {
                        let (before, after) = rows.split_at_mut(slot);
                        before[k].copy_from_slice(&after[0]);
                    }
                }
                None => horizontal_row(
                    &mut rows[k],
                    source,
                    source_width,
                    channels,
                    sy,
                    &xofs,
                    &alpha,
                    ksize,
                ),
            }
            row_source[k] = sy;
        }
        let row = &mut out.data_mut()[dy * elements..(dy + 1) * elements];
        for (element, target) in row.iter_mut().enumerate() {
            if ksize == 2 {
                // OpenCVの双線形の8ビットの縦は、16ビットに縮めてから掛け、4ビット戻す（丸めが別）。
                let first = (rows[0][element] >> 4) * i32::from(beta[dy * 2]);
                let second = (rows[1][element] >> 4) * i32::from(beta[dy * 2 + 1]);
                let sum = (first >> 16) + (second >> 16);
                *target = ((sum + 2) >> 2).clamp(0, 255) as u8;
            } else {
                let mut sum = 0i64;
                for k in 0..ksize {
                    sum += i64::from(rows[k][element]) * i64::from(beta[dy * ksize + k]);
                }
                *target = saturate_uchar_i64((sum + VERTICAL_DELTA) >> VERTICAL_BITS);
            }
        }
    }
    Some(out)
}

/// 出力の `index` が読む元の位置と、その端数。OpenCVの `resize` の座標の取り方。
fn source_position(index: usize, scale: f64, inv_scale: f64, area_mode: bool) -> (i64, f32) {
    if !area_mode {
        let fx = ((index as f64 + 0.5) * scale - 0.5) as f32;
        let sx = fx.floor() as i64;
        (sx, fx - sx as f32)
    } else {
        let sx = (index as f64 * scale).floor() as i64;
        let fx = ((index + 1) as f64 - (sx + 1) as f64 * inv_scale) as f32;
        let fx = if fx <= 0.0 { 0.0 } else { fx - fx.floor() };
        (sx, fx)
    }
}

/// 補間の係数（`interpolateCubic` と `interpolateLinear`）。
fn coefficients(x: f32, ksize: usize) -> [f32; 4] {
    let mut coefficients = [0.0f32; 4];
    if ksize == 4 {
        const A: f32 = -0.75;
        coefficients[0] = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
        coefficients[1] = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
        coefficients[2] = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
        coefficients[3] = 1.0 - coefficients[0] - coefficients[1] - coefficients[2];
    } else {
        coefficients[0] = 1.0 - x;
        coefficients[1] = x;
    }
    coefficients
}

/// 係数を固定小数点の `short` にする（`saturate_cast<short>(c * INTER_RESIZE_COEF_SCALE)`）。
fn fixed_coefficient(value: f32) -> i16 {
    let scaled = (value * COEF_SCALE).round_ties_even();
    scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// 元の1行を横方向に補間して `row` に書き込む（`HResizeCubic`・`HResizeLinear`）。
///
/// 端の外を読む所は、端の画素を複製する（OpenCVが添字を画像の中へ寄せるのと同じ）。
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
fn horizontal_row(
    row: &mut [i32],
    source: &[u8],
    source_width: usize,
    channels: usize,
    sy: usize,
    xofs: &[i64],
    alpha: &[i16],
    ksize: usize,
) {
    let ksize2 = ksize / 2;
    let base = sy * source_width * channels;
    for (dx, &sx) in xofs.iter().enumerate() {
        for channel in 0..channels {
            let mut sum = 0i32;
            for k in 0..ksize {
                let column =
                    (sx + k as i64 - ksize2 as i64 + 1).clamp(0, source_width as i64 - 1) as usize;
                let value = i32::from(source[base + column * channels + channel]);
                sum += value * i32::from(alpha[dx * ksize + k]);
            }
            row[dx * channels + channel] = sum;
        }
    }
}

/// `f32` を `u8` にする（`saturate_cast<uchar>(float)`）。ちょうどの `.5` は偶数に丸める。
fn saturate_uchar_f32(value: f32) -> u8 {
    let rounded = value.round_ties_even();
    if rounded <= 0.0 {
        0
    } else if rounded >= 255.0 {
        255
    } else {
        rounded as u8
    }
}

/// `i64` を `u8` にする（`saturate_cast<uchar>(int)`）。
fn saturate_uchar_i64(value: i64) -> u8 {
    value.clamp(0, 255) as u8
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
