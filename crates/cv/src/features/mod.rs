// OpenCV 4.14.0の `modules/features2d/src/sift.dispatch.cpp` と `sift.simd.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// 元の著作権の表示：
//
// Copyright (c) 2006-2010, Rob Hess <hess@eecs.oregonstate.edu>
// Copyright (C) 2009, Willow Garage Inc., all rights reserved.
// Copyright (C) 2020, Intel Corporation, all rights reserved.
//
// /**********************************************************************************************\
//  Implementation of SIFT is based on the code from http://blogs.oregonstate.edu/hess/code/sift/
//  Below is the original copyright.
//  Patent US6711293 expired in March 2020.
//
//    Copyright (c) 2006-2010, Rob Hess <hess@eecs.oregonstate.edu>
//    All rights reserved.
//
//    The following patent has been issued for methods embodied in this
//    software: "Method and apparatus for identifying scale invariant features
//    in an image and use of same for locating an object in an image," David
//    G. Lowe, US Patent 6,711,293 (March 23, 2004). Provisional application
//    filed March 8, 1999. Assignee: The University of British Columbia. For
//    further details, contact David Lowe (lowe@cs.ubc.ca) or the
//    University-Industry Liaison Office of the University of British
//    Columbia.
//
//    Note that restrictions imposed by this patent (and possibly others)
//    exist independently of and may be in conflict with the freedoms granted
//    in this license, which refers to copyright of the program, not patents
//    for any methods that it implements.  Both copyright and patent law must
//    be obeyed to legally use and redistribute this program and it is not the
//    purpose of this license to induce you to infringe any patents or other
//    property right claims or to contest validity of any such claims.  If you
//    redistribute or use the program, then this license merely protects you
//    from committing copyright infringement.  It does not protect you from
//    committing patent infringement.  So, before you do anything with this
//    program, make sure that you have permission to do so not merely in terms
//    of copyright, but also in terms of patent law.
//
//    Please note that this license is not to be understood as a guarantee
//    either.  If you use the program according to this license, but in
//    conflict with patent law, it does not mean that the licensor will refund
//    you for any losses that you incur if you are sued for your patent
//    infringement.
//
//    Redistribution and use in source and binary forms, with or without
//    modification, are permitted provided that the following conditions are
//    met:
//        * Redistributions of source code must retain the above copyright and
//          patent notices, this list of conditions and the following
//          disclaimer.
//        * Redistributions in binary form must reproduce the above copyright
//          notice, this list of conditions and the following disclaimer in
//          the documentation and/or other materials provided with the
//          distribution.
//        * Neither the name of Oregon State University nor the names of its
//          contributors may be used to endorse or promote products derived
//          from this software without specific prior written permission.
//
//    THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
//    IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
//    TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
//    PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
//    HOLDER BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
//    EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
//    PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
//    PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
//    LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
//    NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
//    SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
// \**********************************************************************************************/
//! SIFTの特徴。
//!
//! OpenCV 4.14.0の `modules/features2d/src/sift.dispatch.cpp` と `sift.simd.hpp` を移植した。
//! 処理の順と定数はそのまま。
//! 浮動小数点の演算の順はOpenCVと同じではない。
//!
//! ガウスの尺度空間 → DoG → 極値の検出と補間 → 主方向 → 128次元の記述子。

mod plane;

use crate::simd::Simd;
use crate::{Channels, Image8};
use plane::Plane;

/// 記述子の次元（SIFTは128）。
pub const DESCRIPTOR_DIM: usize = 128;

/// 記述子の1辺のヒストグラムの数（OpenCVの `SIFT_DESCR_WIDTH`）。
const DESCR_WIDTH: usize = 4;
/// セルごとの方位のビンの数（OpenCVの `SIFT_DESCR_HIST_BINS`）。
const DESCR_BINS: usize = 8;
/// 入力の画像がすでに持つと仮定するぼかし（OpenCVの `SIFT_INIT_SIGMA`）。
const INIT_SIGMA: f32 = 0.5;
/// キーポイントを探さない画像の縁の幅（OpenCVの `SIFT_IMG_BORDER`）。
const IMG_BORDER: usize = 5;
/// 極値の補間の最大の回数（OpenCVの `SIFT_MAX_INTERP_STEPS`）。
const MAX_INTERP_STEPS: usize = 5;
/// 主方向のヒストグラムのビンの数（OpenCVの `SIFT_ORI_HIST_BINS`）。
const ORI_BINS: usize = 36;
/// 主方向のガウスの広がり（OpenCVの `SIFT_ORI_SIG_FCTR`）。
const ORI_SIG_FCTR: f32 = 1.5;
/// 主方向のヒストグラムを読む半径（OpenCVの `SIFT_ORI_RADIUS`）。
const ORI_RADIUS: f32 = 4.5;
/// 別の主方向を作る、最大に対する割合（OpenCVの `SIFT_ORI_PEAK_RATIO`）。
const ORI_PEAK_RATIO: f32 = 0.8;
/// 記述子の各セルの幅の係数（OpenCVの `SIFT_DESCR_SCL_FCTR`）。
const DESCR_SCL_FCTR: f32 = 3.0;
/// 記述子の要素の上限（OpenCVの `SIFT_DESCR_MAG_THR`）。
const DESCR_MAG_THR: f32 = 0.2;
/// 記述子を整数の目盛りに直す係数（OpenCVの `SIFT_INT_DESCR_FCTR`）。
const INT_DESCR_FCTR: f32 = 512.0;

/// SIFTの設定。既定はOpenCVのSIFTと同じ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// 残す特徴の数の上限（応答の大きい順）。0なら上限なし。
    pub features: usize,
    /// 1オクターブあたりの層の数（OpenCVの `nOctaveLayers`）。
    pub octave_layers: usize,
    /// 低いコントラストの極値を捨てる閾値（OpenCVの `contrastThreshold`）。
    pub contrast_threshold: f32,
    /// 縁に近い極値を捨てる閾値（OpenCVの `edgeThreshold`）。
    pub edge_threshold: f32,
    /// はじめの層のガウスの広がり（OpenCVの `sigma`）。
    pub sigma: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            features: 0,
            octave_layers: 3,
            contrast_threshold: 0.04,
            edge_threshold: 10.0,
            sigma: 1.6,
        }
    }
}

/// 特徴1つ。座標と大きさは入力の画像の画素で、`angle` はOpenCVの `KeyPoint` と同じ向き。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyPoint {
    /// 入力の画像のx。
    pub x: f32,
    /// 入力の画像のy。
    pub y: f32,
    /// 入力の画像でのキーポイントの大きさ。
    pub size: f32,
    /// 主方向（度）。OpenCVの `KeyPoint::angle` と同じ向き。
    pub angle: f32,
    /// DoGの応答（コントラストの絶対値）。
    pub response: f32,
    /// オクターブ。はじめに2倍へ広げた画像を0とする（OpenCVの数え方では入力の画像が0で、はじめは -1）。
    pub octave: i32,
    /// オクターブの中の層。
    pub layer: i32,
}

/// 1枚の画像の特徴。記述子は `keypoints.len() * 128` 個の `f32`（行優先）。
#[derive(Clone, Debug, Default)]
pub struct Features {
    pub keypoints: Vec<KeyPoint>,
    pub descriptors: Vec<f32>,
}

impl Features {
    /// 特徴の数。
    pub fn len(&self) -> usize {
        self.keypoints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keypoints.is_empty()
    }

    /// キーポイントの座標（x, y）。
    pub fn points(&self) -> Vec<[f32; 2]> {
        self.keypoints.iter().map(|k| [k.x, k.y]).collect()
    }
}

/// SIFTの段。`extract_with_stages` が各段の始まりで呼ぶ。
///
/// 段の時間を測るための通知で、[`extract`] は通知しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 入力の画像を2倍へ広げる。
    Upscale,
    /// 2倍に広げた画像を、はじめのガウスの広がりまでぼかす。
    InitialBlur,
    /// ガウスの尺度空間。
    GaussianPyramid,
    /// 隣り合う層の差。
    DogPyramid,
    /// 極値の検出と補間。
    Extrema,
    /// 主方向。
    Orientation,
    /// 同じ位置・大きさ・向きの特徴を1つにする。
    Deduplicate,
    /// 応答の大きい順に並べ、上限で切る。
    RetainBest,
    /// 記述子。
    Descriptor,
}

/// 8ビットのグレースケール画像からSIFTの特徴を抽出する。
///
/// 1チャンネルでない画像、無効な設定、寸法や設定に応じた確保サイズが上限を超える入力は `None`。
/// `octave_layers` は1以上、`sigma` は有限かつ正、`contrast_threshold` と `edge_threshold` は有限でなければならない。
pub fn extract(image: Image8<'_>, config: Config) -> Option<Features> {
    extract_with_stages(image, config, |_| {})
}

/// [`extract`] と同じ抽出を行い、各処理段階の開始時に `on_stage` を呼ぶ。
///
/// 通知から次の通知までの経過時間は、先に通知した段階の処理時間に含める。`None` を返すときは通知しない。
pub fn extract_with_stages(
    image: Image8<'_>,
    config: Config,
    on_stage: impl FnMut(Stage),
) -> Option<Features> {
    extract_pipeline(image, config, on_stage, Simd::available())
}

/// ぼかしの核のバイト数が上限に収まるか。
fn gaussian_kernel_fits(sigma: f32) -> bool {
    if !sigma.is_finite() {
        return false;
    }
    let scaled = sigma * 8.0 + 1.0;
    if !scaled.is_finite() {
        return false;
    }
    let size = ((scaled.round() as usize).max(1)) | 1;
    crate::checked_allocation::<f32>(size).is_some()
}

/// 画像と設定がSIFTの前提を満たし、寸法と設定から決まる大きさが上限に収まるか。
fn shape_and_config_are_valid(image: Image8<'_>, config: Config) -> bool {
    if image.channels() != Channels::One {
        return false;
    }
    if config.octave_layers == 0
        || !config.sigma.is_finite()
        || config.sigma <= 0.0
        || !config.contrast_threshold.is_finite()
        || !config.edge_threshold.is_finite()
    {
        return false;
    }
    let Some(pixels) = image.width().checked_mul(image.height()) else {
        return false;
    };
    if crate::checked_allocation::<f32>(pixels).is_none() {
        return false;
    }
    let Some(double_width) = image.width().checked_mul(2) else {
        return false;
    };
    let Some(double_height) = image.height().checked_mul(2) else {
        return false;
    };
    let Some(double_pixels) = double_width.checked_mul(double_height) else {
        return false;
    };
    if crate::checked_allocation::<f32>(double_pixels).is_none() {
        return false;
    }
    let difference = (config.sigma * config.sigma - INIT_SIGMA * INIT_SIGMA * 4.0).max(0.01);
    if !gaussian_kernel_fits(difference.sqrt()) {
        return false;
    }
    let Some(layers) = config.octave_layers.checked_add(3) else {
        return false;
    };
    if crate::checked_allocation::<f32>(layers).is_none()
        || crate::checked_allocation::<Plane>(layers).is_none()
    {
        return false;
    }
    let k = 2.0f32.powf(1.0 / config.octave_layers as f32);
    let last = layers - 1;
    let previous = k.powf(last as f32 - 1.0) * config.sigma;
    let total = previous * k;
    let sigma = (total * total - previous * previous).sqrt();
    if !gaussian_kernel_fits(sigma) {
        return false;
    }
    let shortest = double_width.min(double_height);
    if shortest >= 16 {
        let octaves = (shortest as f32).log2().round_ties_even() as i64 - 2 + 1;
        let octaves = usize::try_from(octaves).unwrap_or(0);
        if crate::checked_allocation::<Vec<Plane>>(octaves).is_none() {
            return false;
        }
        let Some(pyramid_planes) = octaves.checked_mul(layers) else {
            return false;
        };
        let Some(pyramid_pixels) = pyramid_planes.checked_mul(double_pixels) else {
            return false;
        };
        if crate::checked_allocation::<f32>(pyramid_pixels).is_none() {
            return false;
        }
        let Some(dog_layers) = config.octave_layers.checked_add(2) else {
            return false;
        };
        let Some(dog_planes) = octaves.checked_mul(dog_layers) else {
            return false;
        };
        let Some(dog_pixels) = dog_planes.checked_mul(double_pixels) else {
            return false;
        };
        if crate::checked_allocation::<f32>(dog_pixels).is_none() {
            return false;
        }
        let Some(total_planes) = pyramid_planes.checked_add(dog_planes) else {
            return false;
        };
        let Some(total_pixels) = total_planes.checked_mul(double_pixels) else {
            return false;
        };
        if crate::checked_allocation::<f32>(total_pixels).is_none() {
            return false;
        }
    }
    true
}

/// ぼかしと極値の探索の経路を選んで特徴を取る。
fn extract_pipeline(
    image: Image8<'_>,
    config: Config,
    mut on_stage: impl FnMut(Stage),
    path: Simd,
) -> Option<Features> {
    if !shape_and_config_are_valid(image, config) {
        return None;
    }
    on_stage(Stage::Upscale);
    let plane = Plane {
        width: image.width(),
        height: image.height(),
        data: image.data().iter().map(|&value| f32::from(value)).collect(),
    };
    let doubled = plane.double_bilinear();
    on_stage(Stage::InitialBlur);
    // 2倍に広げた画像は2 * INIT_SIGMAのぼかしを持つとみなす。
    let difference = (config.sigma * config.sigma - INIT_SIGMA * INIT_SIGMA * 4.0).max(0.01);
    let base = doubled.gaussian_blur_path(difference.sqrt(), path);
    let shortest = base.width.min(base.height);
    if shortest < 16 {
        return Some(Features::default());
    }
    // OpenCVの `nOctaves = cvRound(log2(min(base)) - 2) - firstOctave`（firstOctaveは -1）。
    let octaves = (shortest as f32).log2().round_ties_even() as i64 - 2 + 1;
    let octaves = usize::try_from(octaves).unwrap_or(0);
    if octaves == 0 {
        return Some(Features::default());
    }
    on_stage(Stage::GaussianPyramid);
    let pyramid = build_gaussian_pyramid(&base, octaves, &config, path);
    on_stage(Stage::DogPyramid);
    let dogs = build_dog_pyramid(&pyramid, config.octave_layers);
    on_stage(Stage::Extrema);
    let extrema = find_extrema(&dogs, &config, path != Simd::None);
    on_stage(Stage::Orientation);
    let mut detected = add_orientations(&pyramid, &extrema, &config);
    on_stage(Stage::Deduplicate);
    remove_duplicates(&mut detected);
    on_stage(Stage::RetainBest);
    // 応答の大きい順。同じ応答は検出の順（`sort_by` は安定）。
    detected.sort_by(|a, b| b.response.total_cmp(&a.response));
    // OpenCVの `KeyPointsFilter::retainBest` と同じく、上限の位置の応答と同じ応答の特徴は残す。
    if config.features > 0 && detected.len() > config.features {
        let ambiguous = detected[config.features - 1].response;
        let keep = detected.partition_point(|key| key.response >= ambiguous);
        detected.truncate(keep);
    }
    on_stage(Stage::Descriptor);

    let mut features = Features {
        keypoints: Vec::with_capacity(detected.len()),
        descriptors: Vec::with_capacity(detected.len() * DESCRIPTOR_DIM),
    };
    let mut weights = Vec::new();
    for key in &detected {
        features.keypoints.push(KeyPoint {
            x: key.x,
            y: key.y,
            size: key.size,
            angle: key.angle,
            response: key.response,
            octave: key.octave as i32,
            layer: key.layer as i32,
        });
        let ori = descriptor_angle(key.angle);
        let descriptor = calc_descriptor(
            &pyramid[key.octave][key.layer],
            key.cx,
            key.cy,
            ori,
            key.scale_octave,
            &mut weights,
        );
        features.descriptors.extend_from_slice(&descriptor);
    }
    Some(features)
}

/// ガウスの尺度空間（OpenCVの `buildGaussianPyramid`）。
fn build_gaussian_pyramid(
    base: &Plane,
    octaves: usize,
    config: &Config,
    path: Simd,
) -> Vec<Vec<Plane>> {
    let layers = config.octave_layers + 3;
    let k = 2.0f32.powf(1.0 / config.octave_layers as f32);
    let mut sigmas = vec![0.0f32; layers];
    sigmas[0] = config.sigma;
    for i in 1..layers {
        let previous = k.powf(i as f32 - 1.0) * config.sigma;
        let total = previous * k;
        sigmas[i] = (total * total - previous * previous).sqrt();
    }
    let mut scratch = Vec::new();
    let mut pyramid: Vec<Vec<Plane>> = Vec::with_capacity(octaves);
    for octave in 0..octaves {
        let mut planes: Vec<Plane> = Vec::with_capacity(layers);
        for i in 0..layers {
            let plane = if octave == 0 && i == 0 {
                base.clone()
            } else if i == 0 {
                pyramid[octave - 1][config.octave_layers].half_nearest()
            } else {
                planes[i - 1].gaussian_blur_with_scratch(sigmas[i], path, &mut scratch)
            };
            planes.push(plane);
        }
        pyramid.push(planes);
    }
    pyramid
}

/// 隣り合う層の差（DoG）。
fn build_dog_pyramid(pyramid: &[Vec<Plane>], octave_layers: usize) -> Vec<Vec<Plane>> {
    let mut dogs = Vec::with_capacity(pyramid.len());
    for planes in pyramid {
        let mut octave = Vec::with_capacity(octave_layers + 2);
        for i in 0..octave_layers + 2 {
            let next = &planes[i + 1];
            let current = &planes[i];
            let data = next
                .data
                .iter()
                .zip(&current.data)
                .map(|(a, b)| a - b)
                .collect();
            octave.push(Plane {
                width: next.width,
                height: next.height,
                data,
            });
        }
        dogs.push(octave);
    }
    dogs
}

/// 補間したキーポイントの、記述子を取るのに要る値。
struct Detected {
    x: f32,
    y: f32,
    size: f32,
    angle: f32,
    response: f32,
    octave: usize,
    layer: usize,
    /// オクターブの画像での補間した座標。
    cx: f32,
    cy: f32,
    /// オクターブの画像でのキーポイントの広がり。
    scale_octave: f32,
}

/// DoGの極値を探し、補間する。
fn find_extrema(dogs: &[Vec<Plane>], config: &Config, simd: bool) -> Vec<Adjusted> {
    let threshold = (0.5 * config.contrast_threshold / config.octave_layers as f32 * 255.0).floor();
    let mut found = Vec::new();
    for octave in 0..dogs.len() {
        for layer in 1..=config.octave_layers {
            scan_layer(dogs, octave, layer, config, threshold, simd, &mut found);
        }
    }
    found
}

/// 層の画素を走査し、極値を補間して `found` へ足す。
fn scan_layer(
    dogs: &[Vec<Plane>],
    octave: usize,
    layer: usize,
    config: &Config,
    threshold: f32,
    simd: bool,
    found: &mut Vec<Adjusted>,
) {
    let previous = &dogs[octave][layer - 1];
    let current = &dogs[octave][layer];
    let next = &dogs[octave][layer + 1];
    let (rows, cols) = (current.height, current.width);
    if rows <= 2 * IMG_BORDER || cols <= 2 * IMG_BORDER {
        return;
    }
    let mut candidates = Vec::new();
    for row in IMG_BORDER..rows - IMG_BORDER {
        let offset = row * cols;
        candidates.clear();
        let mut first = IMG_BORDER;
        #[cfg(target_arch = "x86_64")]
        if simd {
            first = scan_row_sse2(current, offset, cols, threshold, &mut candidates);
        }
        let mut check = |col: usize| {
            let index = offset + col;
            let value = current.data[index];
            if value.abs() > threshold
                && is_extremum(previous, current, next, index, cols, value)
                && let Some(adjusted) = adjust_local_extreme(dogs, octave, layer, row, col, config)
            {
                found.push(adjusted);
            }
        };
        for candidate in candidates.drain(..) {
            check(candidate);
        }
        for col in first..cols - IMG_BORDER {
            check(col);
        }
    }
}

/// 中心の層の8近傍だけで極値の候補を探し、その列を `candidates` へ足す。次に読む列を返す。
///
/// 上下の層は候補になった列だけ、呼び出し側が `is_extremum` で見る。
///
/// unsafe はSSE2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[expect(
    unsafe_code,
    reason = "SSE2の組み込み関数の呼び出しだけに unsafe を使う"
)]
fn scan_row_sse2(
    current: &Plane,
    offset: usize,
    cols: usize,
    threshold: f32,
    candidates: &mut Vec<usize>,
) -> usize {
    use std::arch::x86_64::{
        _mm_and_ps, _mm_andnot_ps, _mm_cmpge_ps, _mm_cmpgt_ps, _mm_cmple_ps, _mm_cmplt_ps,
        _mm_loadu_ps, _mm_max_ps, _mm_min_ps, _mm_movemask_ps, _mm_or_ps, _mm_set1_ps,
        _mm_setzero_ps,
    };
    let width = cols;
    let stop = cols - IMG_BORDER;
    let mut col = IMG_BORDER;
    while col + 4 <= stop {
        // SAFETY: 4列ぶんの読みは、行の内側（`IMG_BORDER` 以上、`cols - IMG_BORDER` 未満）と、その上下の行の同じ列に収まる。
        // `offset` はその行の先頭。
        unsafe {
            let base = offset + col;
            let value = _mm_loadu_ps(current.data.as_ptr().add(base));
            let magnitude = _mm_andnot_ps(_mm_set1_ps(-0.0), value);
            let above = _mm_cmpgt_ps(magnitude, _mm_set1_ps(threshold));
            if _mm_movemask_ps(above) == 0 {
                col += 4;
                continue;
            }
            let data = current.data.as_ptr();
            let n00 = _mm_loadu_ps(data.add(base - width - 1));
            let n01 = _mm_loadu_ps(data.add(base - width));
            let n02 = _mm_loadu_ps(data.add(base - width + 1));
            let n10 = _mm_loadu_ps(data.add(base - 1));
            let n12 = _mm_loadu_ps(data.add(base + 1));
            let n20 = _mm_loadu_ps(data.add(base + width - 1));
            let n21 = _mm_loadu_ps(data.add(base + width));
            let n22 = _mm_loadu_ps(data.add(base + width + 1));
            let maximum = _mm_max_ps(
                _mm_max_ps(_mm_max_ps(n00, n01), _mm_max_ps(n02, n10)),
                _mm_max_ps(_mm_max_ps(n12, n20), _mm_max_ps(n21, n22)),
            );
            let minimum = _mm_min_ps(
                _mm_min_ps(_mm_min_ps(n00, n01), _mm_min_ps(n02, n10)),
                _mm_min_ps(_mm_min_ps(n12, n20), _mm_min_ps(n21, n22)),
            );
            let zero = _mm_setzero_ps();
            let positive = _mm_and_ps(_mm_cmpgt_ps(value, zero), _mm_cmpge_ps(value, maximum));
            let negative = _mm_and_ps(_mm_cmplt_ps(value, zero), _mm_cmple_ps(value, minimum));
            let pass = _mm_and_ps(above, _mm_or_ps(positive, negative));
            let mask = _mm_movemask_ps(pass);
            for lane in 0..4 {
                if mask & (1 << lane) != 0 {
                    candidates.push(col + lane);
                }
            }
        }
        col += 4;
    }
    col
}

/// 極値1つに主方向を付け、主方向の数だけの特徴にする。
fn add_orientations(
    pyramid: &[Vec<Plane>],
    extrema: &[Adjusted],
    config: &Config,
) -> Vec<Detected> {
    let mut found = Vec::new();
    let mut weights = Vec::new();
    for adjusted in extrema {
        let scale_octave = config.sigma
            * 2.0f32.powf((adjusted.layer as f32 + adjusted.xi) / config.octave_layers as f32);
        let radius = (ORI_RADIUS * scale_octave).round_ties_even() as isize;
        let (histogram, maximum) = orientation_histogram(
            &pyramid[adjusted.octave][adjusted.layer],
            adjusted.row as isize,
            adjusted.col as isize,
            radius,
            ORI_SIG_FCTR * scale_octave,
            &mut weights,
        );
        if maximum <= 0.0 {
            continue;
        }
        let peak = maximum * ORI_PEAK_RATIO;
        for bin in 0..ORI_BINS {
            let left = if bin > 0 { bin - 1 } else { ORI_BINS - 1 };
            let right = if bin + 1 < ORI_BINS { bin + 1 } else { 0 };
            if histogram[bin] <= histogram[left]
                || histogram[bin] <= histogram[right]
                || histogram[bin] < peak
            {
                continue;
            }
            let denominator = histogram[left] - 2.0 * histogram[bin] + histogram[right];
            let offset = if denominator == 0.0 {
                0.0
            } else {
                0.5 * (histogram[left] - histogram[right]) / denominator
            };
            let mut position = bin as f32 + offset;
            if position < 0.0 {
                position += ORI_BINS as f32;
            } else if position >= ORI_BINS as f32 {
                position -= ORI_BINS as f32;
            }
            let orientation = (360.0 / ORI_BINS as f32) * position;
            let angle = normalize_keypoint_angle(360.0 - orientation);
            let octave_scale = 2.0f32.powi(adjusted.octave as i32);
            found.push(Detected {
                x: adjusted.cx * octave_scale * 0.5,
                y: adjusted.cy * octave_scale * 0.5,
                size: scale_octave * octave_scale,
                angle,
                response: adjusted.response,
                octave: adjusted.octave,
                layer: adjusted.layer,
                cx: adjusted.cx,
                cy: adjusted.cy,
                scale_octave,
            });
        }
    }
    found
}

/// 26近傍のどれよりも大きい（または小さい）か。等しいものは極値として通す（OpenCVと同じ）。
#[inline]
fn is_extremum(
    previous: &Plane,
    current: &Plane,
    next: &Plane,
    index: usize,
    width: usize,
    value: f32,
) -> bool {
    let positive = value > 0.0;
    // 中心の層の8近傍、その上下の層の9近傍の順に見る。外れたらすぐ戻る。
    !(beyond(&current.data, index, width, value, positive, false)
        || beyond(&previous.data, index, width, value, positive, true)
        || beyond(&next.data, index, width, value, positive, true))
}

/// 中心の画素の周り（`center` が真なら中心も）に、`value` より大きい（`positive` が偽なら小さい）画素があるか。
#[inline]
fn beyond(
    data: &[f32],
    index: usize,
    width: usize,
    value: f32,
    positive: bool,
    center: bool,
) -> bool {
    let test = |other: f32| {
        if positive {
            other > value
        } else {
            other < value
        }
    };
    test(data[index - width - 1])
        || test(data[index - width])
        || test(data[index - width + 1])
        || test(data[index - 1])
        || test(data[index + 1])
        || test(data[index + width - 1])
        || test(data[index + width])
        || test(data[index + width + 1])
        || (center && test(data[index]))
}

/// 補間した極値。
struct Adjusted {
    octave: usize,
    layer: usize,
    row: usize,
    col: usize,
    cx: f32,
    cy: f32,
    xi: f32,
    response: f32,
}

/// 尺度空間の極値の位置と層を、サブピクセルまで補間する（OpenCVの `adjustLocalExtrema`）。
fn adjust_local_extreme(
    dogs: &[Vec<Plane>],
    octave: usize,
    mut layer: usize,
    mut row: usize,
    mut col: usize,
    config: &Config,
) -> Option<Adjusted> {
    let image_scale = 1.0 / 255.0;
    let derivative_scale = image_scale * 0.5;
    let second_derivative_scale = image_scale;
    let cross_derivative_scale = image_scale * 0.25;

    let mut xi = 0.0f32;
    let mut xr = 0.0f32;
    let mut xc = 0.0f32;
    let mut step = 0;
    while step < MAX_INTERP_STEPS {
        let current = &dogs[octave][layer];
        let previous = &dogs[octave][layer - 1];
        let next = &dogs[octave][layer + 1];
        let value = current.at(row, col);
        let derivative = [
            (current.at(row, col + 1) - current.at(row, col - 1)) * derivative_scale,
            (current.at(row + 1, col) - current.at(row - 1, col)) * derivative_scale,
            (next.at(row, col) - previous.at(row, col)) * derivative_scale,
        ];
        let twice = 2.0 * value;
        let dxx =
            (current.at(row, col + 1) + current.at(row, col - 1) - twice) * second_derivative_scale;
        let dyy =
            (current.at(row + 1, col) + current.at(row - 1, col) - twice) * second_derivative_scale;
        let dss = (next.at(row, col) + previous.at(row, col) - twice) * second_derivative_scale;
        let dxy = (current.at(row + 1, col + 1)
            - current.at(row + 1, col - 1)
            - current.at(row - 1, col + 1)
            + current.at(row - 1, col - 1))
            * cross_derivative_scale;
        let dxs = (next.at(row, col + 1) - next.at(row, col - 1) - previous.at(row, col + 1)
            + previous.at(row, col - 1))
            * cross_derivative_scale;
        let dys = (next.at(row + 1, col) - next.at(row - 1, col) - previous.at(row + 1, col)
            + previous.at(row - 1, col))
            * cross_derivative_scale;
        let hessian = [[dxx, dxy, dxs], [dxy, dyy, dys], [dxs, dys, dss]];
        let solution = solve3(hessian, derivative)?;
        xi = -solution[2];
        xr = -solution[1];
        xc = -solution[0];
        if xi.abs() < 0.5 && xr.abs() < 0.5 && xc.abs() < 0.5 {
            break;
        }
        let limit = i32::MAX as f32 / 3.0;
        if xi.abs() > limit || xr.abs() > limit || xc.abs() > limit {
            return None;
        }
        col = (col as f32 + xc.round_ties_even()) as usize;
        row = (row as f32 + xr.round_ties_even()) as usize;
        layer = (layer as f32 + xi.round_ties_even()) as usize;
        if layer < 1 || layer > config.octave_layers {
            return None;
        }
        let current = &dogs[octave][layer];
        if col < IMG_BORDER
            || col >= current.width - IMG_BORDER
            || row < IMG_BORDER
            || row >= current.height - IMG_BORDER
        {
            return None;
        }
        step += 1;
    }
    if step >= MAX_INTERP_STEPS {
        return None;
    }

    let current = &dogs[octave][layer];
    let previous = &dogs[octave][layer - 1];
    let next = &dogs[octave][layer + 1];
    let derivative = [
        (current.at(row, col + 1) - current.at(row, col - 1)) * derivative_scale,
        (current.at(row + 1, col) - current.at(row - 1, col)) * derivative_scale,
        (next.at(row, col) - previous.at(row, col)) * derivative_scale,
    ];
    let contrast = current.at(row, col) * image_scale
        + 0.5 * (derivative[0] * xc + derivative[1] * xr + derivative[2] * xi);
    if contrast.abs() * (config.octave_layers as f32) < config.contrast_threshold {
        return None;
    }

    let twice = 2.0 * current.at(row, col);
    let dxx =
        (current.at(row, col + 1) + current.at(row, col - 1) - twice) * second_derivative_scale;
    let dyy =
        (current.at(row + 1, col) + current.at(row - 1, col) - twice) * second_derivative_scale;
    let dxy = (current.at(row + 1, col + 1)
        - current.at(row + 1, col - 1)
        - current.at(row - 1, col + 1)
        + current.at(row - 1, col - 1))
        * cross_derivative_scale;
    let trace = dxx + dyy;
    let determinant = dxx * dyy - dxy * dxy;
    if determinant <= 0.0
        || trace * trace * config.edge_threshold
            >= (config.edge_threshold + 1.0) * (config.edge_threshold + 1.0) * determinant
    {
        return None;
    }

    Some(Adjusted {
        octave,
        layer,
        row,
        col,
        cx: col as f32 + xc,
        cy: row as f32 + xr,
        xi,
        response: contrast.abs(),
    })
}

/// 3×3の連立一次方程式を、クラメールの公式で解く。行列が特異なら `None`。
fn solve3(matrix: [[f32; 3]; 3], rhs: [f32; 3]) -> Option<[f32; 3]> {
    let m = [
        [
            f64::from(matrix[0][0]),
            f64::from(matrix[0][1]),
            f64::from(matrix[0][2]),
        ],
        [
            f64::from(matrix[1][0]),
            f64::from(matrix[1][1]),
            f64::from(matrix[1][2]),
        ],
        [
            f64::from(matrix[2][0]),
            f64::from(matrix[2][1]),
            f64::from(matrix[2][2]),
        ],
    ];
    let determinant = determinant3(m);
    if determinant.abs() < 1.0e-12 {
        return None;
    }
    let mut solution = [0.0f32; 3];
    for column in 0..3 {
        let mut replaced = m;
        for row in 0..3 {
            replaced[row][column] = f64::from(rhs[row]);
        }
        solution[column] = (determinant3(replaced) / determinant) as f32;
    }
    Some(solution)
}

fn determinant3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// 主方向のヒストグラム（OpenCVの `calcOrientationHist`）。平滑化したヒストグラムと最大を返す。
///
/// `weights` は距離の2乗ごとのガウスの重みを置く作業用で、極値ごとに使い回す。
fn orientation_histogram(
    image: &Plane,
    center_row: isize,
    center_col: isize,
    radius: isize,
    sigma: f32,
    weights: &mut Vec<f32>,
) -> ([f32; ORI_BINS], f32) {
    let mut raw = [0.0f32; ORI_BINS];
    let exponent = -1.0 / (2.0 * sigma * sigma);
    let table = (2 * radius * radius + 1).max(1) as usize;
    weights.clear();
    weights.reserve(table);
    for squared in 0..table {
        weights.push((squared as f32 * exponent).exp());
    }
    let (rows, cols) = (image.height as isize, image.width as isize);
    for i in -radius..=radius {
        let row = center_row + i;
        if row <= 0 || row >= rows - 1 {
            continue;
        }
        for j in -radius..=radius {
            let col = center_col + j;
            if col <= 0 || col >= cols - 1 {
                continue;
            }
            let row = row as usize;
            let col = col as usize;
            let dx = image.at(row, col + 1) - image.at(row, col - 1);
            let dy = image.at(row - 1, col) - image.at(row + 1, col);
            let orientation = atan2_degrees(dy, dx);
            let magnitude = (dx * dx + dy * dy).sqrt();
            let weight = weights[(i * i + j * j) as usize];
            let mut bin = (ORI_BINS as f32 / 360.0 * orientation).round_ties_even() as isize;
            if bin >= ORI_BINS as isize {
                bin -= ORI_BINS as isize;
            }
            if bin < 0 {
                bin += ORI_BINS as isize;
            }
            raw[bin as usize] += weight * magnitude;
        }
    }
    let mut histogram = [0.0f32; ORI_BINS];
    for bin in 0..ORI_BINS {
        let minus_two = raw[(bin + ORI_BINS - 2) % ORI_BINS];
        let minus_one = raw[(bin + ORI_BINS - 1) % ORI_BINS];
        let plus_one = raw[(bin + 1) % ORI_BINS];
        let plus_two = raw[(bin + 2) % ORI_BINS];
        histogram[bin] = (minus_two + plus_two) * (1.0 / 16.0)
            + (minus_one + plus_one) * (4.0 / 16.0)
            + raw[bin] * (6.0 / 16.0);
    }
    let mut maximum = histogram[0];
    for value in &histogram[1..] {
        maximum = maximum.max(*value);
    }
    (histogram, maximum)
}

/// OpenCVの `KeyPoint::angle` の360度を0度に戻す。
fn normalize_keypoint_angle(angle: f32) -> f32 {
    if (angle - 360.0).abs() < f32::EPSILON {
        0.0
    } else {
        angle
    }
}

/// 記述子が使う向き（OpenCVの `calcDescriptorsComputer` と同じで、`KeyPoint::angle` を戻す）。
fn descriptor_angle(angle: f32) -> f32 {
    let orientation = 360.0 - angle;
    if (orientation - 360.0).abs() < f32::EPSILON {
        0.0
    } else {
        orientation
    }
}

/// 128次元の記述子（OpenCVの `calcSIFTDescriptor`）。
///
/// `weights` は重みの表を置く作業用で、キーポイントごとに使い回す。
fn calc_descriptor(
    image: &Plane,
    center_x: f32,
    center_y: f32,
    orientation: f32,
    scale: f32,
    weights: &mut Vec<f32>,
) -> [f32; DESCRIPTOR_DIM] {
    let mut descriptor = [0.0f32; DESCRIPTOR_DIM];
    let d = DESCR_WIDTH;
    let n = DESCR_BINS;
    let histogram_scale = -1.0 / (d * d) as f32 * 2.0;
    let hist_width = DESCR_SCL_FCTR * scale;
    if !hist_width.is_finite() || hist_width <= 0.0 {
        return descriptor;
    }
    let point_x = center_x.round_ties_even() as isize;
    let point_y = center_y.round_ties_even() as isize;
    let radians = orientation * (std::f32::consts::PI / 180.0);
    let cos_t = radians.cos() / hist_width;
    let sin_t = radians.sin() / hist_width;
    let bins_per_radian = n as f32 / 360.0;
    let mut radius =
        (hist_width * std::f32::consts::SQRT_2 * (d + 1) as f32 * 0.5).round_ties_even() as isize;
    let diagonal = (((image.width * image.width + image.height * image.height) as f32).sqrt())
        .round_ties_even() as isize;
    radius = radius.clamp(0, diagonal);

    // 重みは回転で変わらず、iとjの2乗の和だけで決まる（exp(a + b) = exp(a) * exp(b)）。
    // ガウスの重みを距離の2乗ごとに1つ作れば足りる。
    let exponent = histogram_scale / (hist_width * hist_width);
    weights.clear();
    weights.reserve((2 * radius + 1) as usize);
    for offset in 0..2 * radius + 1 {
        let distance = offset - radius;
        weights.push(((distance * distance) as f32 * exponent).exp());
    }

    let mut hist = vec![0.0f32; (d + 2) * (d + 2) * (n + 2)];
    let (rows, cols) = (image.height as isize, image.width as isize);
    for i in -radius..=radius {
        for j in -radius..=radius {
            let c_rot = j as f32 * cos_t - i as f32 * sin_t;
            let r_rot = j as f32 * sin_t + i as f32 * cos_t;
            let rbin = r_rot + d as f32 / 2.0 - 0.5;
            let cbin = c_rot + d as f32 / 2.0 - 0.5;
            let row = point_y + i;
            let col = point_x + j;
            if rbin <= -1.0
                || rbin >= d as f32
                || cbin <= -1.0
                || cbin >= d as f32
                || row <= 0
                || row >= rows - 1
                || col <= 0
                || col >= cols - 1
            {
                continue;
            }
            let row = row as usize;
            let col = col as usize;
            let dx = image.at(row, col + 1) - image.at(row, col - 1);
            let dy = image.at(row - 1, col) - image.at(row + 1, col);
            let point_orientation = atan2_degrees(dy, dx);
            let magnitude = (dx * dx + dy * dy).sqrt();
            let weight = weights[(i + radius) as usize] * weights[(j + radius) as usize];
            let obin = (point_orientation - orientation) * bins_per_radian;
            add_trilinear(&mut hist, rbin, cbin, obin, magnitude * weight, d, n);
        }
    }

    let mut raw = [0.0f32; DESCRIPTOR_DIM];
    for i in 0..d {
        for j in 0..d {
            let index = ((i + 1) * (d + 2) + j + 1) * (n + 2);
            hist[index] += hist[index + n];
            hist[index + 1] += hist[index + n + 1];
            for k in 0..n {
                raw[(i * d + j) * n + k] = hist[index + k];
            }
        }
    }
    let mut norm = 0.0f32;
    for value in &raw {
        norm += value * value;
    }
    let threshold = norm.sqrt() * DESCR_MAG_THR;
    let mut squared = 0.0f32;
    let mut clamped = [0.0f32; DESCRIPTOR_DIM];
    for (slot, value) in raw.iter().enumerate() {
        let value = value.min(threshold);
        clamped[slot] = value;
        squared += value * value;
    }
    let factor = INT_DESCR_FCTR / squared.sqrt().max(f32::EPSILON);
    for (slot, value) in descriptor.iter_mut().enumerate() {
        *value = (clamped[slot] * factor).round_ties_even().clamp(0.0, 255.0);
    }
    descriptor
}

/// 勾配1つを、8つの近いセルと2つの方位のビンへ、三線形で振り分ける。
fn add_trilinear(
    hist: &mut [f32],
    rbin: f32,
    cbin: f32,
    obin: f32,
    magnitude: f32,
    d: usize,
    n: usize,
) {
    let r0 = rbin.floor();
    let c0 = cbin.floor();
    let o0 = obin.floor();
    let rf = rbin - r0;
    let cf = cbin - c0;
    let of = obin - o0;
    let mut bin = o0 as isize;
    if bin < 0 {
        bin += n as isize;
    }
    if bin >= n as isize {
        bin -= n as isize;
    }
    let row = r0 as isize;
    let col = c0 as isize;
    let weight_r1 = magnitude * rf;
    let weight_r0 = magnitude - weight_r1;
    let weight_rc11 = weight_r1 * cf;
    let weight_rc10 = weight_r1 - weight_rc11;
    let weight_rc01 = weight_r0 * cf;
    let weight_rc00 = weight_r0 - weight_rc01;
    let w111 = weight_rc11 * of;
    let w110 = weight_rc11 - w111;
    let w101 = weight_rc10 * of;
    let w100 = weight_rc10 - w101;
    let w011 = weight_rc01 * of;
    let w010 = weight_rc01 - w011;
    let w001 = weight_rc00 * of;
    let w000 = weight_rc00 - w001;
    let index = (((row + 1) * (d + 2) as isize + col + 1) * (n + 2) as isize + bin) as usize;
    hist[index] += w000;
    hist[index + 1] += w001;
    hist[index + (n + 2)] += w010;
    hist[index + (n + 3)] += w011;
    hist[index + (d + 2) * (n + 2)] += w100;
    hist[index + (d + 2) * (n + 2) + 1] += w101;
    hist[index + (d + 3) * (n + 2)] += w110;
    hist[index + (d + 3) * (n + 2) + 1] += w111;
}

/// 勾配の向き（度、0以上360未満）。
///
/// OpenCVの `fastAtan2` と同じ多項式の近似（誤差は0.3度ほど）。
fn atan2_degrees(dy: f32, dx: f32) -> f32 {
    // OpenCVの `atan_f32` と同じ定数。
    const UNITS: f32 = (180.0f64 / std::f64::consts::PI) as f32;
    const P1: f32 = 0.999_787_87 * UNITS;
    const P3: f32 = -0.325_808_4 * UNITS;
    const P5: f32 = 0.155_578_66 * UNITS;
    const P7: f32 = -0.044_326_555 * UNITS;
    const EPSILON: f32 = f64::EPSILON as f32;
    let ax = dx.abs();
    let ay = dy.abs();
    let mut degrees = if ax >= ay {
        let c = ay / (ax + EPSILON);
        let c2 = c * c;
        (((P7 * c2 + P5) * c2 + P3) * c2 + P1) * c
    } else {
        let c = ax / (ay + EPSILON);
        let c2 = c * c;
        90.0 - (((P7 * c2 + P5) * c2 + P3) * c2 + P1) * c
    };
    if dx < 0.0 {
        degrees = 180.0 - degrees;
    }
    if dy < 0.0 {
        degrees = 360.0 - degrees;
    }
    degrees
}

/// 同じ位置・大きさ・向きのキーポイントを1つにする（OpenCVの `removeDuplicatedSorted`）。
fn remove_duplicates(found: &mut Vec<Detected>) {
    found.sort_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| a.size.total_cmp(&b.size))
            .then_with(|| a.angle.total_cmp(&b.angle))
    });
    found.dedup_by(|a, b| a.x == b.x && a.y == b.y && a.size == b.size && a.angle == b.angle);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 期待値をOpenCVで求めたときの設定。
    const LOW_CONTRAST: Config = Config {
        features: 1200,
        octave_layers: 3,
        contrast_threshold: 0.01,
        edge_threshold: 12.0,
        sigma: 1.6,
    };

    /// 白黒の市松。
    fn checkerboard_image(width: usize, height: usize, cell: usize) -> Vec<u8> {
        (0..width * height)
            .map(|index| {
                let (col, row) = (index % width, index / width);
                if (col / cell + row / cell).is_multiple_of(2) {
                    220
                } else {
                    30
                }
            })
            .collect()
    }

    #[test]
    fn a_flat_image_has_no_features() {
        let data = vec![128u8; 64 * 64];
        let image = Image8::gray(&data, 64, 64).expect("a 64x64 image");
        assert!(
            extract(image, LOW_CONTRAST)
                .expect("the config is valid")
                .is_empty()
        );
    }

    #[test]
    fn a_checkerboard_has_features_at_every_cell_center() {
        let data = checkerboard_image(80, 80, 8);
        let image = Image8::gray(&data, 80, 80).expect("an 80x80 image");
        // 上限を置かない。升目の応答はほぼ同じ値に揃い、上限で切ると浮動小数点の端数で残る升目が変わる。
        let features = extract(
            image,
            Config {
                features: 0,
                ..LOW_CONTRAST
            },
        )
        .expect("the config is valid");
        // 期待はOpenCV 5.1.0の同じ設定の出力：258点。
        // 64か所の升目の中心（8の倍数＋3.75）すべてに出て、中心の外は左上の隅の (4.63, 4.63) の2点だけ。
        assert!(features.keypoints.iter().all(|k| k.size > 0.0));
        assert_eq!(features.len(), 258);
        let on_center = |v: f32| (v.rem_euclid(8.0) - 3.75).abs() < 0.05;
        let mut centers: Vec<(i32, i32)> = Vec::new();
        let mut off = Vec::new();
        for k in &features.keypoints {
            if on_center(k.x) && on_center(k.y) {
                centers.push(((k.x / 8.0) as i32, (k.y / 8.0) as i32));
            } else {
                off.push((k.x, k.y));
            }
        }
        centers.sort_unstable();
        centers.dedup();
        assert_eq!(centers.len(), 64, "{centers:?}");
        assert_eq!(off.len(), 2, "{off:?}");
        assert!(
            off.iter()
                .all(|(x, y)| (x - 4.63).abs() < 0.05 && (y - 4.63).abs() < 0.05),
            "{off:?}"
        );
    }
    #[test]
    fn the_feature_limit_keeps_every_feature_tied_with_the_last_kept() {
        let mut data = vec![200u8; 80 * 80];
        for row in 26..53 {
            for col in 26..53 {
                data[row * 80 + col] = 20;
            }
        }
        let image = Image8::gray(&data, 80, 80).expect("an 80x80 image");
        // 中心の1点は主方向ごとに5つの特徴になり、応答は同じ。期待はOpenCV 5.1.0：上限1でも5つ残す。
        let features = extract(
            image,
            Config {
                features: 1,
                ..LOW_CONTRAST
            },
        )
        .expect("the config is valid");
        assert_eq!(features.len(), 5);
    }
    #[test]
    fn a_dark_square_has_features_only_at_its_center() {
        let mut data = vec![200u8; 80 * 80];
        for row in 26..53 {
            for col in 26..53 {
                data[row * 80 + col] = 20;
            }
        }
        let image = Image8::gray(&data, 80, 80).expect("an 80x80 image");
        let features = extract(
            image,
            Config {
                features: 200,
                ..LOW_CONTRAST
            },
        )
        .expect("the config is valid");
        // 期待はOpenCV 5.1.0の同じ設定の出力：(39.25, 39.25) に5点（主方向だけが違う）。
        assert_eq!(features.len(), 5);
        assert!(
            features
                .keypoints
                .iter()
                .all(|k| (k.x - 39.25).abs() < 0.05 && (k.y - 39.25).abs() < 0.05),
            "a feature off the center"
        );
    }

    #[test]
    fn descriptors_are_normalized_to_the_opencv_integer_range() {
        let data = checkerboard_image(80, 80, 8);
        let image = Image8::gray(&data, 80, 80).expect("an 80x80 image");
        let features = extract(image, LOW_CONTRAST).expect("the config is valid");
        assert_eq!(features.descriptors.len(), features.len() * DESCRIPTOR_DIM);
        assert!(
            features
                .descriptors
                .iter()
                .all(|&v| (0.0..=255.0).contains(&v))
        );
    }

    #[test]
    fn the_simd_and_scalar_paths_give_the_same_features() {
        let data = checkerboard_image(97, 83, 7);
        let image = Image8::gray(&data, 97, 83).expect("the size matches");
        let config = Config {
            features: 300,
            ..LOW_CONTRAST
        };
        let slow =
            extract_pipeline(image, config, |_| {}, Simd::None).expect("the config is valid");
        assert!(!slow.is_empty());
        for path in [Simd::Sse2, Simd::Avx2] {
            if !path.supported() {
                continue;
            }
            let fast = extract_pipeline(image, config, |_| {}, path).expect("the config is valid");
            assert_eq!(fast.keypoints, slow.keypoints, "{path:?}");
            assert_eq!(fast.descriptors, slow.descriptors, "{path:?}");
        }
    }
}
