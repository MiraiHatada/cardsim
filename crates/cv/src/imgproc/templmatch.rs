// OpenCV 4.14.0の `modules/imgproc/src/templmatch.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
//                        Intel License Agreement
//                For Open Source Computer Vision Library
//
// Copyright (C) 2000, Intel Corporation, all rights reserved.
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
//   * The name of Intel Corporation may not be used to endorse or promote products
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
//! 見本の照合（OpenCVの `matchTemplate` の `TM_CCOEFF_NORMED`）。
//!
//! 8ビットと `f32` の1チャンネル画像を扱う。相関は直接の和か、OpenCVの `crossCorr` と同じ2次元DFTで求める。
//! 直接の和では照合窓の数と見本の画素数の積だけ積和が要る。
//! 8ビット入力の積和は整数で求める。`f32` 入力の積和は平均の補正で桁落ちの影響を抑えるため `f64` で求める。
//! 経路は実測時間ではなく算術命令数の見積もりで選ぶ。
//! 平均と分散の補正と、分母が小さいときやスコアが±1を超えるときの扱いはOpenCVのとおり。

use crate::OutputBuffer;
use crate::checked_allocation;
use crate::core::dxt::{Dft2d, DftScalar, mul_spectrums, optimal_dft_size};
use crate::route::MatchRoute;
use crate::simd::Simd;
use crate::{Image8, ImageF32, ImageF32Buf};

/// 照合の入力型。直接の和で数える命令とDFTのレーン数を決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputDepth {
    EightBit,
    Float,
}

/// 1軸分の区画の長さ、DFT長、区画数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AxisPlan {
    block: usize,
    dft: usize,
    tiles: usize,
}

/// 照合の区画、DFTの寸法、演算数の見積もりと選んだ経路。
#[derive(Clone, Debug, PartialEq)]
struct MatchPlan {
    out_width: usize,
    out_height: usize,
    template_width: usize,
    template_height: usize,
    direct: f64,
    block_width: usize,
    block_height: usize,
    tiles_x: usize,
    tiles_y: usize,
    dft_width: usize,
    dft_height: usize,
    dft: Option<f64>,
    route: MatchRoute,
}

/// 見本と出力の長さから1軸分の区画とDFT長を求める。
///
/// `cvRound` に合わせ、整数のちょうど中間なら偶数側に丸める。見本の長さKが257を超えると `256 - K + 1` は負になる。
fn plan_axis(template: usize, output: usize, minimum_two: bool) -> Option<AxisPlan> {
    let k = i128::try_from(template).ok()?;
    let o = i128::try_from(output).ok()?;
    if k <= 0 || o <= 0 {
        return None;
    }
    let scaled = (4.5 * k as f64).round_ties_even() as i128;
    let floor = 256i128 - k + 1;
    let block0 = scaled.max(floor).min(o);
    let block0 = usize::try_from(block0).ok()?;
    let sum = block0.checked_add(template)?.checked_sub(1)?;
    let mut dft = optimal_dft_size(sum)?;
    if minimum_two && dft < 2 {
        dft = 2;
    }
    let block = dft.checked_sub(template)?.checked_add(1)?.min(output);
    if block == 0 {
        return None;
    }
    Some(AxisPlan {
        block,
        dft,
        tiles: output.div_ceil(block),
    })
}

/// 直接の和とDFTの見積もりを比べて経路を選ぶ。等しければ直接の和。
fn choose_route(direct: f64, dft: Option<f64>) -> MatchRoute {
    match dft {
        Some(dft) if dft < direct => MatchRoute::Dft,
        _ => MatchRoute::Direct,
    }
}

/// 区画の寸法を求め、算術命令数の見積もりだけで経路を選ぶ。
///
/// 直接の和は8ビット入力なら `_mm256_madd_epi16`、`f32` 入力なら `f64` のFMAを数える。
/// DFTの面積をAとし、変換1回を `2.5 * A * log2(A)` と見積もる。
/// 見本では順変換1回、画像では区画ごとに順変換・スペクトルの積・逆変換を数える。
/// 整数の積で桁があふれないよう、寸法は掛ける前に `f64` に変換する。
/// 8ビット入力でDFTを選ぶと厳密な整数の相関は得られないが、大きい見本で演算を減らすためOpenCVと同じ `f32` のDFTを使う。
fn plan_match(
    image_width: usize,
    image_height: usize,
    template_width: usize,
    template_height: usize,
    depth: InputDepth,
) -> MatchPlan {
    let out_width = image_width - template_width + 1;
    let out_height = image_height - template_height + 1;
    let n = out_width as f64 * out_height as f64;
    let direct = match depth {
        InputDepth::EightBit => n * template_width.div_ceil(16) as f64 * template_height as f64,
        InputDepth::Float => n * template_width as f64 * template_height as f64 / 4.0,
    };
    let axes = plan_axis(template_width, out_width, true).zip(plan_axis(
        template_height,
        out_height,
        false,
    ));
    if let Some((x, y)) = axes {
        let dft_area = x.dft as f64 * y.dft as f64;
        let tiles = x.tiles as f64 * y.tiles as f64;
        let fft = 2.5 * dft_area * dft_area.log2();
        let lanes = match depth {
            InputDepth::EightBit => 8.0,
            InputDepth::Float => 4.0,
        };
        let dft = (fft + tiles * (2.0 * fft + 3.0 * dft_area)) / lanes;
        let route = choose_route(direct, Some(dft));
        return MatchPlan {
            out_width,
            out_height,
            template_width,
            template_height,
            direct,
            block_width: x.block,
            block_height: y.block,
            tiles_x: x.tiles,
            tiles_y: y.tiles,
            dft_width: x.dft,
            dft_height: y.dft,
            dft: Some(dft),
            route,
        };
    }
    MatchPlan {
        out_width,
        out_height,
        template_width,
        template_height,
        direct,
        block_width: out_width,
        block_height: out_height,
        tiles_x: 1,
        tiles_y: 1,
        dft_width: 0,
        dft_height: 0,
        dft: None,
        route: MatchRoute::Direct,
    }
}

/// `crossCorr`（OpenCVの `modules/imgproc/src/templmatch.cpp`）と同じく、DFTで相関を求める。
fn cross_corr<T: DftScalar, S: Copy>(
    image: &[S],
    image_width: usize,
    template: &[S],
    template_width: usize,
    template_height: usize,
    plan: &MatchPlan,
    to_dft: impl Fn(S) -> T + Copy,
    use_avx2: bool,
) -> Option<Vec<f32>> {
    cross_corr_converted::<T, S, f32>(
        image,
        image_width,
        template,
        template_width,
        template_height,
        plan,
        to_dft,
        use_avx2,
        |value| value.to_f64() as f32,
    )
}

/// DFTで相関を求め、指定の出力型に変換する。テストでは `f32` に丸める前の相関を比較する。
fn cross_corr_converted<T: DftScalar, S: Copy, O: DftScalar>(
    image: &[S],
    image_width: usize,
    template: &[S],
    template_width: usize,
    template_height: usize,
    plan: &MatchPlan,
    to_dft: impl Fn(S) -> T + Copy,
    use_avx2: bool,
    to_output: impl Fn(T) -> O,
) -> Option<Vec<O>> {
    let dft_width = plan.dft_width;
    let dft_height = plan.dft_height;
    let area = dft_width.checked_mul(dft_height)?;
    checked_allocation::<T>(area)?;
    let out_area = plan.out_width.checked_mul(plan.out_height)?;
    checked_allocation::<O>(out_area)?;
    let dft_plan = Dft2d::<T>::with_avx2(dft_width, dft_height, use_avx2)?;
    let mut scratch = dft_plan.scratch();
    let mut template_spectrum = vec![T::ZERO; area];
    for y in 0..template_height {
        let template_row = y.checked_mul(template_width)?;
        let spectrum_row = y.checked_mul(dft_width)?;
        let src = &template[template_row..template_row + template_width];
        let dst = &mut template_spectrum[spectrum_row..spectrum_row + template_width];
        for (dst, &value) in dst.iter_mut().zip(src) {
            *dst = to_dft(value);
        }
    }
    dft_plan.real_to_ccs_in_place(&mut template_spectrum, template_height, &mut scratch)?;
    let mut image_buf = vec![T::ZERO; area];
    let mut output = vec![O::ZERO; out_area];
    for tile_y in 0..plan.tiles_y {
        for tile_x in 0..plan.tiles_x {
            let x = tile_x.checked_mul(plan.block_width)?;
            let y = tile_y.checked_mul(plan.block_height)?;
            let bsz_width = plan.block_width.min(plan.out_width - x);
            let bsz_height = plan.block_height.min(plan.out_height - y);
            let dsz_width = bsz_width.checked_add(template_width)?.checked_sub(1)?;
            let dsz_height = bsz_height.checked_add(template_height)?.checked_sub(1)?;
            for row in 0..dsz_height {
                let src_start = (y + row).checked_mul(image_width)?.checked_add(x)?;
                let src_end = src_start.checked_add(dsz_width)?;
                let src = &image[src_start..src_end];
                let dst_start = row.checked_mul(dft_width)?;
                let dst_end = dst_start.checked_add(dsz_width)?;
                let dst = &mut image_buf[dst_start..dst_end];
                for (dst, &value) in dst.iter_mut().zip(src) {
                    *dst = to_dft(value);
                }
                image_buf[dst_end..dst_start + dft_width].fill(T::ZERO);
            }
            dft_plan.real_to_ccs_in_place(&mut image_buf, dsz_height, &mut scratch)?;
            mul_spectrums::<T>(
                &mut image_buf,
                &template_spectrum,
                dft_height,
                dft_width,
                true,
            )?;
            dft_plan.ccs_to_real_in_place(&mut image_buf, bsz_height, &mut scratch)?;
            for row in 0..bsz_height {
                let output_row = (y + row).checked_mul(plan.out_width)?.checked_add(x)?;
                let spectrum_row = row.checked_mul(dft_width)?;
                for column in 0..bsz_width {
                    output[output_row + column] = to_output(image_buf[spectrum_row + column]);
                }
            }
        }
    }
    Some(output)
}

/// 見本が画像に収まるすべての位置について、`TM_CCOEFF_NORMED` のスコアを返す。
///
/// 画像と見本はどちらも1チャンネル。そうでないか、見本の幅か高さが画像を超えるなら `None`。
pub fn match_template(image: Image8<'_>, template: Image8<'_>) -> Option<ImageF32Buf> {
    match_template_path(image, template, Simd::available())
}

/// 経路を指定して8ビットの見本を照合する。
pub(crate) fn match_template_path(
    image: Image8<'_>,
    template: Image8<'_>,
    path: Simd,
) -> Option<ImageF32Buf> {
    match_template_path_inner(image, template, path, None)
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
pub(crate) fn match_template_path_inner(
    image: Image8<'_>,
    template: Image8<'_>,
    path: Simd,
    route: Option<MatchRoute>,
) -> Option<ImageF32Buf> {
    if image.channels_count() != 1 || template.channels_count() != 1 {
        return None;
    }
    let (image_width, image_height) = (image.width(), image.height());
    let (template_width, template_height) = (template.width(), template.height());
    if template_width > image_width || template_height > image_height {
        return None;
    }
    let (source, template) = (image.data(), template.data());
    let width = image_width - template_width + 1;
    let height = image_height - template_height + 1;
    let output_len = width.checked_mul(height)?;
    checked_allocation::<f32>(output_len)?;
    let integral_width = image_width.checked_add(1)?;
    let integral_height = image_height.checked_add(1)?;
    checked_allocation::<f64>(integral_width.checked_mul(integral_height)?)?;

    let count = template_width as f64 * template_height as f64;
    let inv_area = 1.0 / count;
    let mut template_sum = 0.0;
    let mut template_sum2 = 0.0;
    for &value in template {
        let value = f64::from(value);
        template_sum += value;
        template_sum2 += value * value;
    }
    let template_mean = template_sum * inv_area;
    let template_sdv2 = (template_sum2 * inv_area - template_mean * template_mean).max(0.0);
    if template_sdv2 < f64::EPSILON {
        return ImageF32Buf::from_vec(vec![1.0; output_len], width, height);
    }
    let template_norm = template_sdv2.sqrt() / inv_area.sqrt();

    let (sum, square) =
        integral_images(image_width, image_height, |index| f64::from(source[index]));

    let plan = plan_match(
        image_width,
        image_height,
        template_width,
        template_height,
        InputDepth::EightBit,
    );
    let use_dft = match route {
        Some(value) => value == MatchRoute::Dft,
        None => plan.route == MatchRoute::Dft,
    };
    let mut dft_scores = None;
    if use_dft {
        if plan.dft.is_some() {
            if let Some(scores) = cross_corr::<f32, _>(
                source,
                image_width,
                template,
                template_width,
                template_height,
                &plan,
                f32::from,
                path == Simd::Avx2,
            ) {
                dft_scores = Some(scores);
            } else if route == Some(MatchRoute::Dft) {
                return None;
            }
        } else if route == Some(MatchRoute::Dft) {
            return None;
        }
    }
    let mut scores = if let Some(scores) = dft_scores {
        scores
    } else {
        // 8ビットの直接の和はSIMD経路によらず積和を整数で厳密に求める。
        #[cfg(target_arch = "x86_64")]
        let use_avx2 =
            path == Simd::Avx2 && i32::try_from(eight_bit_per_row_lane(template_width)).is_ok();
        #[cfg(target_arch = "x86_64")]
        if use_avx2 {
            let padded_width = template_width.div_ceil(16) * 16;
            checked_allocation::<i16>(padded_width.checked_mul(template_height)?)?;
            // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
            unsafe {
                correlations_8bit_avx2(
                    source,
                    image_width,
                    template,
                    template_width,
                    template_height,
                    width,
                    height,
                )
            }
        } else {
            correlations_8bit_scalar(
                source,
                image_width,
                template,
                template_width,
                template_height,
                width,
                height,
            )
        }
        #[cfg(not(target_arch = "x86_64"))]
        correlations_8bit_scalar(
            source,
            image_width,
            template,
            template_width,
            template_height,
            width,
            height,
        )
    };
    let _ = path;

    normalize_scores(
        &mut scores,
        width,
        height,
        &sum,
        &square,
        image_width + 1,
        template_width,
        template_height,
        inv_area,
        template_mean,
        template_norm,
        path,
    );
    ImageF32Buf::from_vec(scores, width, height)
}

/// `f32` の見本が画像に収まるすべての位置について、`TM_CCOEFF_NORMED` のスコアを返す。
///
/// 画像と見本はどちらも1チャンネル。見本の幅か高さが画像を超えるなら `None`。
pub fn match_template_f32(image: ImageF32<'_>, template: ImageF32<'_>) -> Option<ImageF32Buf> {
    match_template_f32_path(image, template, Simd::available())
}

/// 経路を指定して `f32` の見本を照合する。
pub(crate) fn match_template_f32_path(
    image: ImageF32<'_>,
    template: ImageF32<'_>,
    path: Simd,
) -> Option<ImageF32Buf> {
    match_template_f32_path_inner(image, template, path, None)
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
pub(crate) fn match_template_f32_path_inner(
    image: ImageF32<'_>,
    template: ImageF32<'_>,
    path: Simd,
    route: Option<MatchRoute>,
) -> Option<ImageF32Buf> {
    let (image_width, image_height) = (image.width(), image.height());
    let (template_width, template_height) = (template.width(), template.height());
    if template_width > image_width || template_height > image_height {
        return None;
    }
    let (source, template) = (image.data(), template.data());
    let width = image_width - template_width + 1;
    let height = image_height - template_height + 1;
    let output_len = width.checked_mul(height)?;
    checked_allocation::<f32>(output_len)?;
    let integral_width = image_width.checked_add(1)?;
    let integral_height = image_height.checked_add(1)?;
    checked_allocation::<f64>(integral_width.checked_mul(integral_height)?)?;
    checked_allocation::<f64>(image_width.checked_mul(image_height)?)?;

    let count = template_width as f64 * template_height as f64;
    let inv_area = 1.0 / count;
    let mut template_sum = 0.0;
    let mut template_sum2 = 0.0;
    for &value in template {
        let value = f64::from(value);
        template_sum += value;
        template_sum2 += value * value;
    }
    let template_mean = template_sum * inv_area;
    let template_sdv2 = (template_sum2 * inv_area - template_mean * template_mean).max(0.0);
    if template_sdv2 < f64::EPSILON {
        return ImageF32Buf::from_vec(vec![1.0; output_len], width, height);
    }
    let template_norm = template_sdv2.sqrt() / inv_area.sqrt();

    let (sum, square) =
        integral_images(image_width, image_height, |index| f64::from(source[index]));

    let plan = plan_match(
        image_width,
        image_height,
        template_width,
        template_height,
        InputDepth::Float,
    );
    let use_dft = match route {
        Some(value) => value == MatchRoute::Dft,
        None => plan.route == MatchRoute::Dft,
    };
    let mut dft_scores = None;
    if use_dft {
        if plan.dft.is_some() {
            if let Some(scores) = cross_corr::<f64, _>(
                source,
                image_width,
                template,
                template_width,
                template_height,
                &plan,
                f64::from,
                path == Simd::Avx2,
            ) {
                dft_scores = Some(scores);
            } else if route == Some(MatchRoute::Dft) {
                return None;
            }
        } else if route == Some(MatchRoute::Dft) {
            return None;
        }
    }
    let mut scores = if let Some(scores) = dft_scores {
        scores
    } else {
        #[cfg(target_arch = "x86_64")]
        if path == Simd::Avx2 {
            // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
            unsafe {
                correlations_f32_avx2(
                    source,
                    image_width,
                    template,
                    template_width,
                    template_height,
                    width,
                    height,
                )
            }
        } else {
            correlations_f32_scalar(
                source,
                image_width,
                template,
                template_width,
                template_height,
                width,
                height,
            )
        }
        #[cfg(not(target_arch = "x86_64"))]
        correlations_f32_scalar(
            source,
            image_width,
            template,
            template_width,
            template_height,
            width,
            height,
        )
    };
    let _ = path;

    normalize_scores(
        &mut scores,
        width,
        height,
        &sum,
        &square,
        image_width + 1,
        template_width,
        template_height,
        inv_area,
        template_mean,
        template_norm,
        path,
    );
    ImageF32Buf::from_vec(scores, width, height)
}

/// 窓の和と2乗和の積分画像（1行は `width + 1` 要素）。
fn integral_images(
    width: usize,
    height: usize,
    value: impl Fn(usize) -> f64,
) -> (Vec<f64>, Vec<f64>) {
    let integral_width = width + 1;
    let mut sum = vec![0.0f64; integral_width * (height + 1)];
    let mut square = vec![0.0f64; integral_width * (height + 1)];
    for y in 0..height {
        let mut row_sum = 0.0;
        let mut row_square = 0.0;
        for x in 0..width {
            let value = value(y * width + x);
            row_sum += value;
            row_square += value * value;
            sum[(y + 1) * integral_width + x + 1] = sum[y * integral_width + x + 1] + row_sum;
            square[(y + 1) * integral_width + x + 1] =
                square[y * integral_width + x + 1] + row_square;
        }
    }
    (sum, square)
}

/// 相関（積の総和、`f32`）を窓の平均と分散で補正し、正規化したスコアにする。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
fn normalize_scores(
    scores: &mut [f32],
    width: usize,
    height: usize,
    sum: &[f64],
    square: &[f64],
    integral_width: usize,
    template_width: usize,
    template_height: usize,
    inv_area: f64,
    template_mean: f64,
    template_norm: f64,
    path: Simd,
) {
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        unsafe {
            normalize_scores_avx2(
                scores,
                width,
                height,
                sum,
                square,
                integral_width,
                template_width,
                template_height,
                inv_area,
                template_mean,
                template_norm,
            );
        }
        return;
    }
    let _ = path;
    let window_sum = |integral: &[f64], x: usize, y: usize| {
        let at = |x: usize, y: usize| integral[y * integral_width + x];
        at(x, y) - at(x + template_width, y) - at(x, y + template_height)
            + at(x + template_width, y + template_height)
    };
    for y in 0..height {
        for x in 0..width {
            let num = f64::from(scores[y * width + x]);
            let t = window_sum(sum, x, y);
            let wnd_sum2 = window_sum(square, x, y);
            scores[y * width + x] =
                normalized_score(num, t, wnd_sum2, inv_area, template_mean, template_norm);
        }
    }
}

/// 窓のスコアを正規化する。`num` は窓と見本の内積、`t` は窓の画素値の和、`wnd_sum2` は画素値の2乗和。
fn normalized_score(
    num: f64,
    t: f64,
    wnd_sum2: f64,
    inv_area: f64,
    template_mean: f64,
    template_norm: f64,
) -> f32 {
    let mut num = num;
    let wnd_mean2 = t * t * inv_area;
    num -= t * template_mean;
    let diff2 = (wnd_sum2 - wnd_mean2).max(0.0);
    let norm = if diff2 <= (0.5f64).min(10.0 * f64::from(f32::EPSILON) * wnd_sum2) {
        0.0
    } else {
        diff2.sqrt() * template_norm
    };
    let value = if num.abs() < norm {
        num / norm
    } else if num.abs() < norm * 1.125 {
        if num > 0.0 { 1.0 } else { -1.0 }
    } else {
        0.0
    };
    value as f32
}

/// [`normalize_scores`] のAVX2経路。`normalized_score` の式で4窓分のスコアをまとめて求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
#[expect(clippy::too_many_arguments, reason = "OpenCVの手順の値をそのまま渡す")]
unsafe fn normalize_scores_avx2(
    scores: &mut [f32],
    width: usize,
    height: usize,
    sum: &[f64],
    square: &[f64],
    integral_width: usize,
    template_width: usize,
    template_height: usize,
    inv_area: f64,
    template_mean: f64,
    template_norm: f64,
) {
    use std::arch::x86_64::{
        _CMP_GT_OQ, _CMP_LE_OQ, _CMP_LT_OQ, _mm_loadu_ps, _mm_storeu_ps, _mm256_add_pd,
        _mm256_and_pd, _mm256_blendv_pd, _mm256_castsi256_pd, _mm256_cmp_pd, _mm256_cvtpd_ps,
        _mm256_cvtps_pd, _mm256_div_pd, _mm256_loadu_pd, _mm256_max_pd, _mm256_min_pd,
        _mm256_mul_pd, _mm256_set1_epi64x, _mm256_set1_pd, _mm256_setzero_pd, _mm256_sqrt_pd,
        _mm256_sub_pd,
    };
    let inv_area_v = _mm256_set1_pd(inv_area);
    let template_mean_v = _mm256_set1_pd(template_mean);
    let template_norm_v = _mm256_set1_pd(template_norm);
    let half = _mm256_set1_pd(0.5);
    let eps = _mm256_set1_pd(10.0 * f64::from(f32::EPSILON));
    let zero = _mm256_setzero_pd();
    let one = _mm256_set1_pd(1.0);
    let minus_one = _mm256_set1_pd(-1.0);
    let factor = _mm256_set1_pd(1.125);
    let abs_mask = _mm256_castsi256_pd(_mm256_set1_epi64x(0x7fff_ffff_ffff_ffff));
    for y in 0..height {
        let mut x = 0;
        while x + 4 <= width {
            // SAFETY: `x + 4 <= width` なので、4要素の読み書きは行と積分画像の範囲内。
            unsafe {
                let top = sum.as_ptr().add(y * integral_width + x);
                let bottom = sum.as_ptr().add((y + template_height) * integral_width + x);
                let t = _mm256_add_pd(
                    _mm256_sub_pd(
                        _mm256_sub_pd(
                            _mm256_loadu_pd(top),
                            _mm256_loadu_pd(top.add(template_width)),
                        ),
                        _mm256_loadu_pd(bottom),
                    ),
                    _mm256_loadu_pd(bottom.add(template_width)),
                );
                let top = square.as_ptr().add(y * integral_width + x);
                let bottom = square
                    .as_ptr()
                    .add((y + template_height) * integral_width + x);
                let wnd_sum2 = _mm256_add_pd(
                    _mm256_sub_pd(
                        _mm256_sub_pd(
                            _mm256_loadu_pd(top),
                            _mm256_loadu_pd(top.add(template_width)),
                        ),
                        _mm256_loadu_pd(bottom),
                    ),
                    _mm256_loadu_pd(bottom.add(template_width)),
                );
                let num = _mm256_cvtps_pd(_mm_loadu_ps(scores.as_ptr().add(y * width + x)));
                let num = _mm256_sub_pd(num, _mm256_mul_pd(t, template_mean_v));
                let wnd_mean2 = _mm256_mul_pd(_mm256_mul_pd(t, t), inv_area_v);
                let diff2 = _mm256_max_pd(_mm256_sub_pd(wnd_sum2, wnd_mean2), zero);
                let limit = _mm256_min_pd(half, _mm256_mul_pd(eps, wnd_sum2));
                let small = _mm256_cmp_pd(diff2, limit, _CMP_LE_OQ);
                let norm = _mm256_blendv_pd(
                    _mm256_mul_pd(_mm256_sqrt_pd(diff2), template_norm_v),
                    zero,
                    small,
                );
                let absolute = _mm256_and_pd(num, abs_mask);
                let inside = _mm256_cmp_pd(absolute, norm, _CMP_LT_OQ);
                let clamped = _mm256_cmp_pd(absolute, _mm256_mul_pd(norm, factor), _CMP_LT_OQ);
                let positive = _mm256_cmp_pd(num, zero, _CMP_GT_OQ);
                let sign = _mm256_blendv_pd(minus_one, one, positive);
                let value = _mm256_blendv_pd(zero, sign, clamped);
                let value = _mm256_blendv_pd(value, _mm256_div_pd(num, norm), inside);
                _mm_storeu_ps(
                    scores.as_mut_ptr().add(y * width + x),
                    _mm256_cvtpd_ps(value),
                );
            }
            x += 4;
        }
        while x < width {
            let at = |x: usize, yy: usize| sum[yy * integral_width + x];
            let t = at(x, y) - at(x + template_width, y) - at(x, y + template_height)
                + at(x + template_width, y + template_height);
            let at2 = |x: usize, yy: usize| square[yy * integral_width + x];
            let wnd_sum2 = at2(x, y) - at2(x + template_width, y) - at2(x, y + template_height)
                + at2(x + template_width, y + template_height);
            scores[y * width + x] = normalized_score(
                f64::from(scores[y * width + x]),
                t,
                wnd_sum2,
                inv_area,
                template_mean,
                template_norm,
            );
            x += 1;
        }
    }
}

/// 8ビットの相関を素の経路で求める。
fn correlations_8bit_scalar(
    source: &[u8],
    image_width: usize,
    template: &[u8],
    template_width: usize,
    template_height: usize,
    width: usize,
    height: usize,
) -> Vec<f32> {
    let mut scores = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0i64;
            for ty in 0..template_height {
                let row = (y + ty) * image_width + x;
                let template_row = ty * template_width;
                for tx in 0..template_width {
                    sum += i64::from(source[row + tx]) * i64::from(template[template_row + tx]);
                }
            }
            scores.push(sum as f32);
        }
    }
    scores
}

/// 8ビットのAVX2経路で、見本の1行が1レーンに足す積和の最大値。
fn eight_bit_per_row_lane(template_width: usize) -> usize {
    let chunks = template_width / 16;
    let has_tail8 = template_width % 16 >= 8;
    (chunks + usize::from(has_tail8)) * 2 * 255 * 255
}

/// [`correlations_8bit_scalar`] のAVX2経路。積和は整数のまま計算する。
///
/// 出力を4つずつまとめ、見本の行を16要素ずつ `_mm256_madd_epi16` で畳む。
/// レーンの `i32` があふれうる大きさの見本では、行の帯ごとに `i64` へ足す。
/// 1行だけでレーンがあふれる幅の見本は、AVX2を使わず素の経路で求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
#[expect(
    clippy::cast_ptr_alignment,
    reason = "`u8` の並びを `_mm_loadu_si128` で読む"
)]
unsafe fn correlations_8bit_avx2(
    source: &[u8],
    image_width: usize,
    template: &[u8],
    template_width: usize,
    template_height: usize,
    width: usize,
    height: usize,
) -> Vec<f32> {
    if i32::try_from(eight_bit_per_row_lane(template_width)).is_err() {
        return correlations_8bit_scalar(
            source,
            image_width,
            template,
            template_width,
            template_height,
            width,
            height,
        );
    }
    use std::arch::x86_64::{
        __m128i, _mm_add_epi32, _mm_cvtepu8_epi16, _mm_loadl_epi64, _mm_loadu_si128,
        _mm_madd_epi16, _mm_setzero_si128, _mm256_add_epi32, _mm256_cvtepu8_epi16,
        _mm256_loadu_si256, _mm256_madd_epi16, _mm256_setzero_si256,
    };
    debug_assert!(image_width >= template_width && height > 0 && width > 0);
    // 見本を `i16` に展開しておく。行は16の倍数まで0で埋める。
    let padded_width = template_width.div_ceil(16) * 16;
    let mut expanded = vec![0i16; padded_width * template_height];
    for ty in 0..template_height {
        for tx in 0..template_width {
            expanded[ty * padded_width + tx] = i16::from(template[ty * template_width + tx]);
        }
    }
    let full_width = (template_width / 16) * 16;
    let has_tail8 = template_width - full_width >= 8;
    let tail_start = if has_tail8 {
        full_width + 8
    } else {
        full_width
    };
    // `eight_bit_per_row_lane` は1行で1レーンに足す積和の最大値。`i32` に収まる行数を帯の高さにする。
    let per_row_lane = eight_bit_per_row_lane(template_width);
    let rows_per_band = (i32::MAX as usize)
        .checked_div(per_row_lane)
        .unwrap_or(i32::MAX as usize)
        .max(1);

    let mut out = OutputBuffer::<f32>::new(width * height);
    let output = out.as_mut_ptr();
    let mut y = 0;
    while y < height {
        let mut x = 0;
        while x + 4 <= width {
            let mut totals = [0i64; 4];
            for band_start in (0..template_height).step_by(rows_per_band) {
                let band_end = (band_start + rows_per_band).min(template_height);
                let mut a0 = _mm256_setzero_si256();
                let mut a1 = _mm256_setzero_si256();
                let mut a2 = _mm256_setzero_si256();
                let mut a3 = _mm256_setzero_si256();
                let mut b0 = _mm_setzero_si128();
                let mut b1 = _mm_setzero_si128();
                let mut b2 = _mm_setzero_si128();
                let mut b3 = _mm_setzero_si128();
                let mut scalar = [0i64; 4];
                for ty in band_start..band_end {
                    let mut tx = 0;
                    // SAFETY: `x + 4 <= width` なので、どの出力の16バイトの読みも画像の行の中にある。
                    // 見本の行は `expanded` の中にある。
                    unsafe {
                        let template_row = expanded.as_ptr().add(ty * padded_width);
                        let image_row = source.as_ptr().add((y + ty) * image_width + x);
                        while tx < full_width {
                            let tv = _mm256_loadu_si256(template_row.add(tx).cast());
                            let img = image_row.add(tx);
                            let v0 = _mm256_cvtepu8_epi16(_mm_loadu_si128(img.cast::<__m128i>()));
                            a0 = _mm256_add_epi32(a0, _mm256_madd_epi16(v0, tv));
                            let v1 =
                                _mm256_cvtepu8_epi16(_mm_loadu_si128(img.add(1).cast::<__m128i>()));
                            a1 = _mm256_add_epi32(a1, _mm256_madd_epi16(v1, tv));
                            let v2 =
                                _mm256_cvtepu8_epi16(_mm_loadu_si128(img.add(2).cast::<__m128i>()));
                            a2 = _mm256_add_epi32(a2, _mm256_madd_epi16(v2, tv));
                            let v3 =
                                _mm256_cvtepu8_epi16(_mm_loadu_si128(img.add(3).cast::<__m128i>()));
                            a3 = _mm256_add_epi32(a3, _mm256_madd_epi16(v3, tv));
                            tx += 16;
                        }
                        if has_tail8 {
                            let tv = _mm_loadu_si128(template_row.add(full_width).cast());
                            let img = image_row.add(full_width);
                            let v0 = _mm_cvtepu8_epi16(_mm_loadl_epi64(img.cast()));
                            b0 = _mm_add_epi32(b0, _mm_madd_epi16(v0, tv));
                            let v1 = _mm_cvtepu8_epi16(_mm_loadl_epi64(img.add(1).cast()));
                            b1 = _mm_add_epi32(b1, _mm_madd_epi16(v1, tv));
                            let v2 = _mm_cvtepu8_epi16(_mm_loadl_epi64(img.add(2).cast()));
                            b2 = _mm_add_epi32(b2, _mm_madd_epi16(v2, tv));
                            let v3 = _mm_cvtepu8_epi16(_mm_loadl_epi64(img.add(3).cast()));
                            b3 = _mm_add_epi32(b3, _mm_madd_epi16(v3, tv));
                        }
                    }
                    for k in tail_start..template_width {
                        let value = i32::from(template[ty * template_width + k]);
                        for j in 0..4 {
                            // SAFETY: `x + j + k` は画像の行の中にある。
                            scalar[j] += i64::from(unsafe {
                                *source.as_ptr().add((y + ty) * image_width + x + j + k)
                            }) * i64::from(value);
                        }
                    }
                }
                // SAFETY: AVX2の組み込み関数を呼ぶ。どちらのベクトルの値も初期化済み。
                unsafe {
                    totals[0] += horizontal_sum_epi32x8(a0) + horizontal_sum_epi32x4(b0);
                    totals[1] += horizontal_sum_epi32x8(a1) + horizontal_sum_epi32x4(b1);
                    totals[2] += horizontal_sum_epi32x8(a2) + horizontal_sum_epi32x4(b2);
                    totals[3] += horizontal_sum_epi32x8(a3) + horizontal_sum_epi32x4(b3);
                }
                for j in 0..4 {
                    totals[j] += scalar[j];
                }
            }
            // SAFETY: `x..x + 4` はこの行の `width` の中にあり、`OutputBuffer` の全要素を書いていく。
            unsafe {
                for j in 0..4 {
                    output.add(y * width + x + j).write(totals[j] as f32);
                }
            }
            x += 4;
        }
        for x in x..width {
            let mut sum = 0i64;
            for ty in 0..template_height {
                let row = (y + ty) * image_width + x;
                let template_row = ty * template_width;
                for tx in 0..template_width {
                    sum += i64::from(source[row + tx]) * i64::from(template[template_row + tx]);
                }
            }
            // SAFETY: `y * width + x` は `OutputBuffer` の範囲にある。
            unsafe { output.add(y * width + x).write(sum as f32) };
        }
        y += 1;
    }
    // SAFETY: 全要素を書いた後で長さを設定する。
    unsafe { out.into_vec() }
}

/// 8個の `i32` レーンを `i64` で足す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn horizontal_sum_epi32x8(value: std::arch::x86_64::__m256i) -> i64 {
    use std::arch::x86_64::{
        _mm_add_epi64, _mm_cvtsi128_si64, _mm_extract_epi64, _mm256_add_epi64,
        _mm256_castsi256_si128, _mm256_cvtepi32_epi64, _mm256_extracti128_si256,
    };
    let low = _mm256_cvtepi32_epi64(_mm256_castsi256_si128(value));
    let high = _mm256_cvtepi32_epi64(_mm256_extracti128_si256(value, 1));
    let sum = _mm256_add_epi64(low, high);
    let pair = _mm_add_epi64(
        _mm256_castsi256_si128(sum),
        _mm256_extracti128_si256(sum, 1),
    );
    _mm_cvtsi128_si64(pair) + _mm_extract_epi64(pair, 1)
}

/// 4個の `i32` レーンを `i64` で足す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn horizontal_sum_epi32x4(value: std::arch::x86_64::__m128i) -> i64 {
    use std::arch::x86_64::{
        _mm_add_epi64, _mm_cvtsi128_si64, _mm_extract_epi64, _mm256_castsi256_si128,
        _mm256_cvtepi32_epi64, _mm256_extracti128_si256,
    };
    let wide = _mm256_cvtepi32_epi64(value);
    let pair = _mm_add_epi64(
        _mm256_castsi256_si128(wide),
        _mm256_extracti128_si256(wide, 1),
    );
    _mm_cvtsi128_si64(pair) + _mm_extract_epi64(pair, 1)
}

/// `f32` の相関を素の経路で求める。
fn correlations_f32_scalar(
    source: &[f32],
    image_width: usize,
    template: &[f32],
    template_width: usize,
    template_height: usize,
    width: usize,
    height: usize,
) -> Vec<f32> {
    let mut scores = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let mut correlation = 0.0f64;
            for ty in 0..template_height {
                let row = (y + ty) * image_width + x;
                for tx in 0..template_width {
                    correlation +=
                        f64::from(source[row + tx]) * f64::from(template[ty * template_width + tx]);
                }
            }
            scores.push(correlation as f32);
        }
    }
    scores
}

/// [`correlations_f32_scalar`] のAVX2・FMA経路。
///
/// 画像を先に `f64` にし、出力32要素を並行して求める。見本の画素値を全レーンに複製し、
/// 画像の画素値と `f64` のFMAで積和を求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn correlations_f32_avx2(
    source: &[f32],
    image_width: usize,
    template: &[f32],
    template_width: usize,
    template_height: usize,
    width: usize,
    height: usize,
) -> Vec<f32> {
    use std::arch::x86_64::{
        _mm_storeu_ps, _mm256_cvtpd_ps, _mm256_fmadd_pd, _mm256_loadu_pd, _mm256_set1_pd,
        _mm256_setzero_pd,
    };
    let source64: Vec<f64> = source.iter().map(|&value| f64::from(value)).collect();
    let mut out = OutputBuffer::<f32>::new(width * height);
    let output = out.as_mut_ptr();
    for y in 0..height {
        let mut x = 0;
        while x + 32 <= width {
            let mut a0 = _mm256_setzero_pd();
            let mut a1 = _mm256_setzero_pd();
            let mut a2 = _mm256_setzero_pd();
            let mut a3 = _mm256_setzero_pd();
            let mut a4 = _mm256_setzero_pd();
            let mut a5 = _mm256_setzero_pd();
            let mut a6 = _mm256_setzero_pd();
            let mut a7 = _mm256_setzero_pd();
            for ty in 0..template_height {
                // SAFETY: `x + 32 <= width` なので、読み込む4要素の組は画像の行の中にある。
                // 見本の行は `template` の中にある。
                unsafe {
                    let image_row = source64.as_ptr().add((y + ty) * image_width + x);
                    let template_row = template.as_ptr().add(ty * template_width);
                    for tx in 0..template_width {
                        let b = _mm256_set1_pd(f64::from(*template_row.add(tx)));
                        a0 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx)), b, a0);
                        a1 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 4)), b, a1);
                        a2 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 8)), b, a2);
                        a3 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 12)), b, a3);
                        a4 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 16)), b, a4);
                        a5 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 20)), b, a5);
                        a6 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 24)), b, a6);
                        a7 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 28)), b, a7);
                    }
                }
            }
            // SAFETY: 出力の `x..x + 32` はこの行の `width` の中にある。
            unsafe {
                let base = output.add(y * width + x);
                _mm_storeu_ps(base, _mm256_cvtpd_ps(a0));
                _mm_storeu_ps(base.add(4), _mm256_cvtpd_ps(a1));
                _mm_storeu_ps(base.add(8), _mm256_cvtpd_ps(a2));
                _mm_storeu_ps(base.add(12), _mm256_cvtpd_ps(a3));
                _mm_storeu_ps(base.add(16), _mm256_cvtpd_ps(a4));
                _mm_storeu_ps(base.add(20), _mm256_cvtpd_ps(a5));
                _mm_storeu_ps(base.add(24), _mm256_cvtpd_ps(a6));
                _mm_storeu_ps(base.add(28), _mm256_cvtpd_ps(a7));
            }
            x += 32;
        }
        while x + 8 <= width {
            let mut a0 = _mm256_setzero_pd();
            let mut a1 = _mm256_setzero_pd();
            for ty in 0..template_height {
                // SAFETY: `x + 8 <= width` なので、読み込む4要素の組は画像の行の中にある。
                // 見本の行は `template` の中にある。
                unsafe {
                    let image_row = source64.as_ptr().add((y + ty) * image_width + x);
                    let template_row = template.as_ptr().add(ty * template_width);
                    for tx in 0..template_width {
                        let b = _mm256_set1_pd(f64::from(*template_row.add(tx)));
                        a0 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx)), b, a0);
                        a1 = _mm256_fmadd_pd(_mm256_loadu_pd(image_row.add(tx + 4)), b, a1);
                    }
                }
            }
            // SAFETY: 出力の `x..x + 8` はこの行の `width` の中にある。
            unsafe {
                let base = output.add(y * width + x);
                _mm_storeu_ps(base, _mm256_cvtpd_ps(a0));
                _mm_storeu_ps(base.add(4), _mm256_cvtpd_ps(a1));
            }
            x += 8;
        }
        for x in x..width {
            let mut correlation = 0.0f64;
            for ty in 0..template_height {
                let row = (y + ty) * image_width + x;
                for tx in 0..template_width {
                    correlation +=
                        f64::from(source[row + tx]) * f64::from(template[ty * template_width + tx]);
                }
            }
            // SAFETY: `y * width + x` は `OutputBuffer` の範囲にある。
            unsafe { output.add(y * width + x).write(correlation as f32) };
        }
    }
    // SAFETY: 全要素を書いた後で長さを設定する。
    unsafe { out.into_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    fn noise_u8(seed: &mut u64, length: usize) -> Vec<u8> {
        (0..length)
            .map(|_| {
                *seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (*seed >> 33) as u8
            })
            .collect()
    }

    #[test]
    fn the_eight_bit_match_paths_agree() {
        for &(image_width, image_height, template_width, template_height) in &[
            (40usize, 30usize, 7usize, 5usize),
            (40, 30, 1, 1),
            (40, 30, 40, 30),
            (64, 48, 16, 12),
            (31, 17, 5, 3),
            (100, 80, 24, 18),
            (24, 24, 23, 24),
            (32, 16, 17, 9),
            (16, 16, 9, 3),
        ] {
            let mut seed = image_width as u64 * 37 + template_height as u64;
            let image = noise_u8(&mut seed, image_width * image_height);
            let template = noise_u8(&mut seed, template_width * template_height);
            let image = Image8::new(&image, image_width, image_height, crate::Channels::One)
                .expect("a valid image");
            let template = Image8::new(
                &template,
                template_width,
                template_height,
                crate::Channels::One,
            )
            .expect("a valid template");
            let expected =
                match_template_path_inner(image, template, Simd::None, Some(MatchRoute::Direct))
                    .expect("cv matches");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual =
                    match_template_path_inner(image, template, path, Some(MatchRoute::Direct))
                        .expect("cv matches");
                assert_eq!(
                    actual.data(),
                    expected.data(),
                    "{image_width}x{image_height} with {template_width}x{template_height} {path:?}"
                );
            }
        }
    }

    /// 1024×300の見本で見本と画像の画素値をすべて250以上にすると、帯を分けない場合に `i32` のレーンがあふれる。
    /// 帯ごとに `i64` で合算した結果を、最初から `i64` で求めた積和と比べる。
    #[test]
    #[cfg(target_arch = "x86_64")]
    #[expect(unsafe_code, reason = "AVX2の経路を検出してから呼ぶ")]
    fn a_tall_bright_template_sums_its_bands_exactly() {
        if !Simd::Avx2.supported() {
            return;
        }
        let (template_width, template_height) = (1024usize, 300usize);
        let (image_width, image_height) = (template_width + 3, template_height);
        let template: Vec<u8> = (0..template_width * template_height)
            .map(|i| 250 + (i % 6) as u8)
            .collect();
        let image: Vec<u8> = (0..image_width * image_height)
            .map(|i| 250 + (i * 7 % 6) as u8)
            .collect();
        let expected = correlations_8bit_scalar(
            &image,
            image_width,
            &template,
            template_width,
            template_height,
            4,
            1,
        );
        // SAFETY: `Simd::Avx2.supported()` で命令の対応を確認済み。
        let actual = unsafe {
            correlations_8bit_avx2(
                &image,
                image_width,
                &template,
                template_width,
                template_height,
                4,
                1,
            )
        };
        assert_eq!(actual, expected);
    }

    #[test]
    #[cfg(target_arch = "x86_64")]
    #[expect(unsafe_code, reason = "AVX2の経路を検出してから呼ぶ")]
    fn a_wide_template_keeps_the_plain_match_result() {
        if !Simd::Avx2.supported() {
            return;
        }
        let template_width = 264_208usize;
        let image_width = template_width + 3;
        let template = vec![255u8; template_width];
        let image = vec![255u8; image_width];
        let expected =
            correlations_8bit_scalar(&image, image_width, &template, template_width, 1, 4, 1);
        // SAFETY: `Simd::Avx2.supported()` で命令の対応を確認済み。
        let actual = unsafe {
            correlations_8bit_avx2(&image, image_width, &template, template_width, 1, 4, 1)
        };
        assert_eq!(actual, expected);
    }

    #[test]
    fn a_wide_template_matches_through_the_plain_path() {
        let template_width = 264_208usize;
        let image_width = template_width + 3;
        let template: Vec<u8> = (0..template_width)
            .map(|index| if index % 2 == 0 { 254 } else { 255 })
            .collect();
        let image: Vec<u8> = (0..image_width)
            .map(|index| if index % 2 == 0 { 255 } else { 254 })
            .collect();
        let template = Image8::new(&template, template_width, 1, crate::Channels::One)
            .expect("a valid template");
        let image =
            Image8::new(&image, image_width, 1, crate::Channels::One).expect("a valid image");
        let expected = match_template_path(image, template, Simd::None).expect("cv matches");
        for path in PATHS {
            if !path.supported() {
                continue;
            }
            let actual = match_template_path(image, template, path).expect("cv matches");
            assert_eq!(actual.data(), expected.data(), "{path:?}");
        }
    }

    #[test]
    fn a_float_match_keeps_the_f64_sum_precision() {
        let image: Vec<f32> = (0..31)
            .map(|index| if index % 2 == 0 { 999.0 } else { 1001.0 })
            .collect();
        let template: Vec<f32> = (0..24)
            .map(|index| if index % 2 == 0 { 999.0 } else { 1001.0 })
            .collect();
        let image = ImageF32::new(&image, 31, 1).expect("a valid image");
        let template = ImageF32::new(&template, 24, 1).expect("a valid template");
        let expected = match_template_f32_path(image, template, Simd::None).expect("cv matches");
        for path in PATHS {
            if !path.supported() {
                continue;
            }
            let actual = match_template_f32_path(image, template, path).expect("cv matches");
            for (&actual, &expected) in actual.data().iter().zip(expected.data()) {
                assert!(
                    (actual - expected).abs() <= 1e-4,
                    "{path:?}: {actual} vs {expected}"
                );
            }
            assert!(
                (actual.data()[0] - 1.0).abs() <= 1e-4,
                "{path:?}: {}",
                actual.data()[0]
            );
        }
    }

    #[test]
    fn the_float_match_paths_agree() {
        for &(image_width, image_height, template_width, template_height) in &[
            (40usize, 30usize, 7usize, 5usize),
            (64, 48, 16, 12),
            (100, 80, 24, 18),
            (40, 30, 40, 30),
        ] {
            let mut seed = image_width as u64 * 79 + template_height as u64;
            let image: Vec<f32> = noise_u8(&mut seed, image_width * image_height)
                .into_iter()
                .map(|value| f32::from(value) / 100.0)
                .collect();
            let template: Vec<f32> = noise_u8(&mut seed, template_width * template_height)
                .into_iter()
                .map(|value| f32::from(value) / 100.0)
                .collect();
            let image = ImageF32::new(&image, image_width, image_height).expect("a valid image");
            let template = ImageF32::new(&template, template_width, template_height)
                .expect("a valid template");
            let expected = match_template_f32_path_inner(
                image,
                template,
                Simd::None,
                Some(MatchRoute::Direct),
            )
            .expect("cv matches");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual =
                    match_template_f32_path_inner(image, template, path, Some(MatchRoute::Direct))
                        .expect("cv matches");
                for (&actual, &expected) in actual.data().iter().zip(expected.data()) {
                    assert!(
                        (actual - expected).abs() <= 1e-4,
                        "{image_width}x{image_height} with {template_width}x{template_height} {path:?}: {actual} vs {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_plan_matches_the_estimated_operation_table() {
        let rows = [
            (
                InputDepth::EightBit,
                240usize,
                72usize,
                24usize,
                18usize,
                (217usize, 55usize),
                (240usize, 72usize),
                1usize,
                429660u64,
                234524u64,
                MatchRoute::Dft,
            ),
            (
                InputDepth::EightBit,
                240,
                72,
                48,
                48,
                (193, 25),
                (240, 72),
                1,
                694800,
                234524,
                MatchRoute::Dft,
            ),
            (
                InputDepth::Float,
                1920,
                1080,
                24,
                18,
                (233, 239),
                (256, 256),
                45,
                217783188,
                61849600,
                MatchRoute::Dft,
            ),
            (
                InputDepth::Float,
                480,
                270,
                24,
                18,
                (233, 239),
                (256, 256),
                4,
                12487068,
                6094848,
                MatchRoute::Dft,
            ),
            (
                InputDepth::Float,
                480,
                270,
                64,
                64,
                (297, 207),
                (360, 270),
                2,
                88390656,
                5178533,
                MatchRoute::Dft,
            ),
            (
                InputDepth::EightBit,
                30,
                20,
                24,
                18,
                (7, 3),
                (30, 20),
                1,
                756,
                5416,
                MatchRoute::Direct,
            ),
        ];
        for (depth, iw, ih, tw, th, block, dft, tiles, direct, dft_est, route) in rows {
            let plan = plan_match(iw, ih, tw, th, depth);
            assert_eq!(
                (plan.block_width, plan.block_height),
                block,
                "block {iw}x{ih} {tw}x{th}"
            );
            assert_eq!(
                (plan.dft_width, plan.dft_height),
                dft,
                "dft {iw}x{ih} {tw}x{th}"
            );
            assert_eq!(
                plan.tiles_x * plan.tiles_y,
                tiles,
                "tiles {iw}x{ih} {tw}x{th}"
            );
            assert_eq!(
                plan.direct.round_ties_even() as u64,
                direct,
                "direct {iw}x{ih} {tw}x{th}"
            );
            assert_eq!(
                plan.dft.expect("a DFT plan").round_ties_even() as u64,
                dft_est,
                "dft {iw}x{ih} {tw}x{th}"
            );
            assert_eq!(plan.route, route, "route {iw}x{ih} {tw}x{th}");
        }
    }

    #[test]
    fn equal_estimates_choose_the_direct_sum() {
        assert_eq!(choose_route(10.0, Some(10.0)), MatchRoute::Direct);
        assert_eq!(choose_route(10.0, Some(9.9)), MatchRoute::Dft);
        assert_eq!(choose_route(10.0, Some(10.1)), MatchRoute::Direct);
        assert_eq!(choose_route(10.0, None), MatchRoute::Direct);
    }

    #[test]
    fn the_axis_plan_handles_rounding_edges_and_the_dft_limit() {
        let wide = plan_axis(73, 400, true).expect("a smooth size");
        assert_eq!(
            wide,
            AxisPlan {
                block: 328,
                dft: 400,
                tiles: 2
            }
        );
        let narrow = plan_axis(24, 1, true).expect("a smooth size");
        assert_eq!(
            narrow,
            AxisPlan {
                block: 1,
                dft: 24,
                tiles: 1
            }
        );
        let narrow_height = plan_axis(18, 1, false).expect("a smooth size");
        assert_eq!(
            narrow_height,
            AxisPlan {
                block: 1,
                dft: 18,
                tiles: 1
            }
        );
        let one_by_one = plan_axis(1, 1, true).expect("a smooth size");
        assert_eq!(
            one_by_one,
            AxisPlan {
                block: 1,
                dft: 2,
                tiles: 1
            }
        );
        let tall = plan_axis(300, 500, true).expect("a smooth size");
        assert_eq!(
            tall,
            AxisPlan {
                block: 500,
                dft: 800,
                tiles: 1
            }
        );
        let before = plan_axis(400_000_000, 1_725_764_000, true).expect("below the limit");
        assert_eq!(before.block, 1_725_764_000);
        assert_eq!(before.dft, 2_125_764_000);
        assert_eq!(before.tiles, 1);
        assert!(plan_axis(400_000_000, 1_725_764_001, true).is_none());
    }

    #[test]
    fn dft_and_direct_agree_within_the_opencv_tolerance() {
        for &(image_width, image_height, template_width, template_height) in &[
            (240usize, 72usize, 24usize, 18usize),
            (240, 72, 48, 48),
            (480, 270, 64, 64),
            (480, 270, 24, 18),
            (30, 20, 24, 18),
        ] {
            let mut seed = image_width as u64 * 37 + template_height as u64;
            let image = noise_u8(&mut seed, image_width * image_height);
            let template = noise_u8(&mut seed, template_width * template_height);
            let image = Image8::new(&image, image_width, image_height, crate::Channels::One)
                .expect("a valid image");
            let template = Image8::new(
                &template,
                template_width,
                template_height,
                crate::Channels::One,
            )
            .expect("a valid template");
            let direct =
                match_template_path_inner(image, template, Simd::None, Some(MatchRoute::Direct))
                    .expect("cv matches");
            let dft = match_template_path_inner(image, template, Simd::None, Some(MatchRoute::Dft))
                .expect("cv matches");
            for (&actual, &expected) in dft.data().iter().zip(direct.data()) {
                assert!(
                    (actual - expected).abs() <= 1e-4,
                    "8bit {image_width}x{image_height} {template_width}x{template_height}: {actual} vs {expected}"
                );
            }
        }
        for &(image_width, image_height, template_width, template_height) in
            &[(480usize, 270usize, 24usize, 18usize), (480, 270, 64, 64)]
        {
            let mut seed = image_width as u64 * 79 + template_height as u64;
            let image: Vec<f32> = noise_u8(&mut seed, image_width * image_height)
                .into_iter()
                .map(|value| f32::from(value) / 100.0)
                .collect();
            let template: Vec<f32> = noise_u8(&mut seed, template_width * template_height)
                .into_iter()
                .map(|value| f32::from(value) / 100.0)
                .collect();
            let image = ImageF32::new(&image, image_width, image_height).expect("a valid image");
            let template = ImageF32::new(&template, template_width, template_height)
                .expect("a valid template");
            let direct = match_template_f32_path_inner(
                image,
                template,
                Simd::None,
                Some(MatchRoute::Direct),
            )
            .expect("cv matches");
            let dft =
                match_template_f32_path_inner(image, template, Simd::None, Some(MatchRoute::Dft))
                    .expect("cv matches");
            for (&actual, &expected) in dft.data().iter().zip(direct.data()) {
                assert!(
                    (actual - expected).abs() <= 1e-4,
                    "f32 {image_width}x{image_height} {template_width}x{template_height}: {actual} vs {expected}"
                );
            }
        }
    }

    fn naive_correlation<I: Copy + Into<f64>>(
        image: &[I],
        image_width: usize,
        template: &[I],
        template_width: usize,
        out_width: usize,
        out_height: usize,
    ) -> Vec<f64> {
        let template_height = template.len() / template_width;
        let mut output = Vec::with_capacity(out_width * out_height);
        for y in 0..out_height {
            for x in 0..out_width {
                let mut sum = 0.0f64;
                for ty in 0..template_height {
                    for tx in 0..template_width {
                        let image_value: f64 = image[(y + ty) * image_width + x + tx].into();
                        let template_value: f64 = template[ty * template_width + tx].into();
                        sum += image_value * template_value;
                    }
                }
                output.push(sum);
            }
        }
        output
    }

    fn assert_relative_difference_within<A: Copy + Into<f64>>(
        name: &str,
        actual: &[A],
        expected: &[f64],
        tolerance: f64,
    ) {
        assert_eq!(actual.len(), expected.len(), "{name}: lengths differ");
        let mut max_expected = 0.0f64;
        for &value in expected {
            assert!(
                value.is_finite(),
                "{name}: non-finite naive correlation {value}"
            );
            let magnitude = value.abs();
            if magnitude > max_expected {
                max_expected = magnitude;
            }
        }
        assert!(max_expected > 0.0, "{name}: naive correlation is all zero");
        let mut max_difference = 0.0f64;
        for (&actual, &expected) in actual.iter().zip(expected) {
            let actual: f64 = actual.into();
            let difference = (actual - expected).abs();
            assert!(
                difference.is_finite(),
                "{name}: non-finite difference {difference} at correlation {actual} vs {expected}"
            );
            if difference > max_difference {
                max_difference = difference;
            }
        }
        let relative = max_difference / max_expected;
        assert!(
            relative.is_finite() && relative <= tolerance,
            "{name}: relative difference {relative} exceeds {tolerance}"
        );
    }

    #[test]
    fn the_cross_correlation_matches_the_naive_sums_across_tiles() {
        let (image_width, image_height) = (260usize, 260usize);
        let (template_width, template_height) = (24usize, 18usize);
        let plan = plan_match(
            image_width,
            image_height,
            template_width,
            template_height,
            InputDepth::EightBit,
        );
        assert!(
            plan.tiles_x >= 2 && plan.tiles_y >= 2,
            "the test needs edge tiles"
        );
        let last_width = plan.out_width - (plan.tiles_x - 1) * plan.block_width;
        let last_height = plan.out_height - (plan.tiles_y - 1) * plan.block_height;
        assert!(
            last_width < plan.block_width && last_height < plan.block_height,
            "the right and bottom tiles must be smaller than a full tile"
        );

        let mut seed = 17u64;
        let image8 = noise_u8(&mut seed, image_width * image_height);
        let template8 = noise_u8(&mut seed, template_width * template_height);
        let expected8 = naive_correlation(
            &image8,
            image_width,
            &template8,
            template_width,
            plan.out_width,
            plan.out_height,
        );
        let image_f32: Vec<f32> = noise_u8(&mut seed, image_width * image_height)
            .into_iter()
            .map(|value| f32::from(value) / 16.0)
            .collect();
        let template_f32: Vec<f32> = noise_u8(&mut seed, template_width * template_height)
            .into_iter()
            .map(|value| f32::from(value) / 16.0)
            .collect();
        let expected_f32 = naive_correlation(
            &image_f32,
            image_width,
            &template_f32,
            template_width,
            plan.out_width,
            plan.out_height,
        );

        for use_avx2 in [false, true] {
            let actual8 = cross_corr::<f32, _>(
                &image8,
                image_width,
                &template8,
                template_width,
                template_height,
                &plan,
                f32::from,
                use_avx2,
            )
            .expect("the 8-bit DFT path is allocated");
            assert_relative_difference_within(
                &format!("8-bit DFT avx2={use_avx2}"),
                &actual8,
                &expected8,
                1e-5,
            );

            let actual_f32 = cross_corr_converted::<f64, _, f64>(
                &image_f32,
                image_width,
                &template_f32,
                template_width,
                template_height,
                &plan,
                f64::from,
                use_avx2,
                |value| value,
            )
            .expect("the f32 DFT path is allocated");
            assert_relative_difference_within(
                &format!("f32 DFT avx2={use_avx2}"),
                &actual_f32,
                &expected_f32,
                1e-12,
            );
        }
    }
}
