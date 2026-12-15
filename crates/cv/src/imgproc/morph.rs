// OpenCV 4.14.0の `modules/imgproc/src/morph.dispatch.cpp`・`morph.simd.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
//! 形の処理（OpenCVの `getStructuringElement`・`erode`・`dilate`・`morphologyEx` の `MORPH_CLOSE`）。
//!
//! 8ビットの1チャンネル画像を扱う。核には [`get_structuring_element`] の結果か、全要素が1の矩形を使う。
//! 反復回数は1。画像の外側は `morphologyDefaultBorderValue()` に従い、収縮では255、膨張では0として扱う。

use crate::simd::Simd;
use crate::{Image8, Image8Buf};

/// 核の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructuringShape {
    /// `MORPH_RECT`。
    Rect,
    /// `MORPH_ELLIPSE`。
    Ellipse,
}

/// 形の処理の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Morphology {
    /// `MORPH_CLOSE`。膨張してから収縮する。
    Close,
}

/// 形の処理の核。値が0でない位置だけを使う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kernel {
    width: usize,
    height: usize,
    values: Vec<u8>,
}

impl Kernel {
    /// 指定した幅と高さの矩形の核。全要素を1にする。
    pub fn rect(width: usize, height: usize) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let values = crate::checked_allocation::<u8>(width.checked_mul(height)?)?;
        Some(Self {
            width,
            height,
            values: vec![1; values],
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// 行優先の核の値。
    pub fn values(&self) -> &[u8] {
        &self.values
    }

    /// 核の中心。OpenCVの `normalizeAnchor` と同じく、幅と高さを2で割った所。
    fn anchor(&self) -> (usize, usize) {
        (self.width / 2, self.height / 2)
    }
}

/// 中央を基準点とする構造要素を作る。幅と高さは正の奇数に限る。画素数が `i32` に収まらない場合も `None`。
pub fn get_structuring_element(
    shape: StructuringShape,
    width: usize,
    height: usize,
) -> Option<Kernel> {
    if width == 0 || height == 0 || width.is_multiple_of(2) || height.is_multiple_of(2) {
        return None;
    }
    // lab側と同じく、核の総画素数を `i32` の範囲に制限する。
    let elements = width.checked_mul(height)?;
    if i32::try_from(elements).is_err() {
        return None;
    }
    let mut values = vec![0u8; elements];
    if width == 1 && height == 1 {
        values[0] = 1;
        return Some(Kernel {
            width,
            height,
            values,
        });
    }
    let (r, c) = (height / 2, width / 2);
    // OpenCV は楕円の半径を `int` のまま二乗する。収まらない高さの答えは決まらないので断る。
    if shape == StructuringShape::Ellipse && i32::try_from(r.checked_mul(r)?).is_err() {
        return None;
    }
    // 整数の積がオーバーフローしないよう、半径の二乗は `f64` で計算する。
    let radius_squared = (r as f64) * (r as f64);
    for row in 0..height {
        let range = match shape {
            StructuringShape::Rect => Some((0, width)),
            StructuringShape::Ellipse => {
                let dy = row as f64 - r as f64;
                let remaining = radius_squared - dy * dy;
                let dx = if r == 0 {
                    0
                } else {
                    (c as f64 * (remaining / radius_squared).max(0.0).sqrt()).round_ties_even()
                        as usize
                };
                Some((c.saturating_sub(dx), (c + dx + 1).min(width)))
            }
        };
        if let Some((first, end)) = range {
            for value in &mut values[row * width + first..row * width + end] {
                *value = 1;
            }
        }
    }
    Some(Kernel {
        width,
        height,
        values,
    })
}

/// 収縮（`erode`）。1チャンネルでなければ `None`。
pub fn erode(image: Image8<'_>, kernel: &Kernel) -> Option<Image8Buf> {
    morphology_path(image, kernel, false, Simd::available())
}

/// 膨張（`dilate`）。1チャンネルでなければ `None`。
pub fn dilate(image: Image8<'_>, kernel: &Kernel) -> Option<Image8Buf> {
    morphology_path(image, kernel, true, Simd::available())
}

/// 形の処理。1チャンネルでなければ `None`。
pub fn morphology_ex(
    image: Image8<'_>,
    kernel: &Kernel,
    operation: Morphology,
) -> Option<Image8Buf> {
    let path = Simd::available();
    morphology_ex_path(image, kernel, operation, path)
}

fn morphology_ex_path(
    image: Image8<'_>,
    kernel: &Kernel,
    operation: Morphology,
    path: Simd,
) -> Option<Image8Buf> {
    match operation {
        Morphology::Close => morphology_close_ring(image, kernel, path)
            .or_else(|| morphology_close_in_place(image, kernel, path)),
    }
}

/// リングバッファの行数。窓に入る行が同じ枠に重ならない大きさ。
///
/// 窓は連続する `kernel.height()` 行以内で、画像の中の行はどれも `0..height` にある。
/// 核が画像より高いときは高々 `height` 行しか入らないので、その行は `source_y % height` で重ならない。
fn ring_rows(kernel: &Kernel, height: usize) -> usize {
    kernel.height().min(height)
}

/// 横方向の結果を区間ごとのリングに持つか、核の非ゼロ要素から直接集めるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MorphologyStorage {
    /// 区間ごとに横方向の結果を `rows` 行のリングへ持つ。
    RunRings,
    /// 横方向の結果を持たず、核の非ゼロ要素から出力の行へ直接集める。
    Direct,
}

/// 区間ごとのリングの総量（`intervals * rows` 行）が画像の行数を超えるなら直接集める。
/// 中間の領域が入力の画像より大きくならないよう、画像の大きさから決める。
fn morphology_storage(intervals: usize, rows: usize, height: usize) -> MorphologyStorage {
    if intervals.saturating_mul(rows) > height {
        MorphologyStorage::Direct
    } else {
        MorphologyStorage::RunRings
    }
}

/// 区間のうち、幅1で中心にある入力の行そのものを除いた、リングを持つ区間の数。
fn stored_interval_count(runs: &[(usize, usize)], anchor_x: usize) -> usize {
    runs.iter()
        .filter(|&&(start, end)| !(end - start == 1 && start == anchor_x))
        .count()
}

/// [`Morphology::Close`] の膨張結果をリングバッファに保持し、収縮結果を行ごとに書き込む。
/// リングバッファの行数は `ring_rows` で決める。
/// 核が64行を超える場合や、非ゼロ要素が単一の連続区間をなさない行がある場合、
/// 区間ごとのリングが画像の行数を超える場合は `None`。
#[expect(
    unsafe_code,
    reason = "全要素を書いてから出力の `Vec` の長さを設定する"
)]
fn morphology_close_ring(image: Image8<'_>, kernel: &Kernel, path: Simd) -> Option<Image8Buf> {
    if image.channels_count() != 1 {
        return None;
    }
    let width = image.width();
    let height = image.height();
    let source = image.data();
    let (anchor_x, anchor_y) = kernel.anchor();
    let kernel_rows = kernel.height();
    if kernel_rows > 64 {
        return None;
    }
    let rows = ring_rows(kernel, height);
    let below = kernel_rows - 1 - anchor_y;
    let runs = kernel_runs(kernel)?;
    let (runs, row_run) = runs;
    // 幅1で中心にある範囲は入力の行そのものなので、横の結果を持たない。
    let mut storage = Vec::with_capacity(runs.len());
    let mut stored = 0;
    for &(start, end) in &runs {
        if end - start == 1 && start == anchor_x {
            storage.push(None);
        } else {
            storage.push(Some(stored));
            stored += 1;
        }
    }
    if morphology_storage(stored, rows, height) == MorphologyStorage::Direct {
        return None;
    }
    let slots = super::ring_slots(height, rows);
    let mut input_horizontal: Vec<Vec<u8>> = vec![vec![0u8; width]; stored * rows];
    let mut input_horizontal_row = vec![usize::MAX; stored * rows];
    let mut dilated: Vec<Vec<u8>> = vec![vec![0u8; width]; rows];
    let mut dilated_row = vec![usize::MAX; rows];
    let mut eroded_horizontal: Vec<Vec<u8>> = vec![vec![0u8; width]; stored * rows];
    let mut eroded_horizontal_row = vec![usize::MAX; stored * rows];
    let mut data = crate::OutputBuffer::new(width * height);
    // 行の出どころ（元の画像の行か、横の結果の枠か）は行ごとに作り直さず、1本のベクトルを使い回す。
    let mut row_plan: Vec<(usize, Option<usize>)> = Vec::new();
    for y in 0..height {
        // 出力の `y` 行目の収縮に必要な膨張結果のうち、未計算の行だけを求める。
        let first = y.saturating_sub(anchor_y);
        let last = (y + below).min(height - 1);
        for dilated_y in first..=last {
            let slot = slots[dilated_y];
            if dilated_row[slot] == dilated_y {
                continue;
            }
            for input_y in dilated_y.saturating_sub(anchor_y)..=(dilated_y + below).min(height - 1)
            {
                let ky = input_y + anchor_y - dilated_y;
                if let Some(index) = storage[row_run[ky]] {
                    let horizontal_slot = index * rows + slots[input_y];
                    if input_horizontal_row[horizontal_slot] != input_y {
                        fill_horizontal_run(
                            &source[input_y * width..(input_y + 1) * width],
                            &mut input_horizontal[horizontal_slot],
                            runs[row_run[ky]],
                            anchor_x,
                            true,
                            0,
                            path,
                        );
                        input_horizontal_row[horizontal_slot] = input_y;
                    }
                }
            }
            if kernel_rows <= 8 {
                let mut row_refs: [&[u8]; 8] = [&[]; 8];
                let mut count = 0;
                for ky in 0..kernel_rows {
                    let input_y = dilated_y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&input_y) {
                        continue;
                    }
                    let input_y = input_y as usize;
                    row_refs[count] = match storage[row_run[ky]] {
                        Some(index) => &input_horizontal[index * rows + slots[input_y]],
                        None => &source[input_y * width..(input_y + 1) * width],
                    };
                    count += 1;
                }
                combine_rows(
                    &mut dilated[slot],
                    count,
                    |index| row_refs[index],
                    true,
                    0,
                    path,
                );
            } else {
                for ky in 0..kernel_rows {
                    let input_y = dilated_y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&input_y) {
                        continue;
                    }
                    let input_y = input_y as usize;
                    row_plan.push((
                        input_y,
                        storage[row_run[ky]].map(|index| index * rows + slots[input_y]),
                    ));
                }
                combine_rows(
                    &mut dilated[slot],
                    row_plan.len(),
                    |index| match row_plan[index].1 {
                        Some(offset) => &input_horizontal[offset],
                        None => &source[row_plan[index].0 * width..][..width],
                    },
                    true,
                    0,
                    path,
                );
                row_plan.clear();
            }
            dilated_row[slot] = dilated_y;
        }
        // リングバッファにある膨張結果から横方向の収縮を求める。
        for ky in 0..kernel_rows {
            let dilated_y = y as isize + ky as isize - anchor_y as isize;
            if !(0..height as isize).contains(&dilated_y) {
                continue;
            }
            let dilated_y = dilated_y as usize;
            if let Some(index) = storage[row_run[ky]] {
                let horizontal_slot = index * rows + slots[dilated_y];
                if eroded_horizontal_row[horizontal_slot] != dilated_y {
                    fill_horizontal_run(
                        &dilated[slots[dilated_y]],
                        &mut eroded_horizontal[horizontal_slot],
                        runs[row_run[ky]],
                        anchor_x,
                        false,
                        255,
                        path,
                    );
                    eroded_horizontal_row[horizontal_slot] = dilated_y;
                }
            }
        }
        let target = &mut data.spare_capacity_mut()[y * width..(y + 1) * width];
        if kernel_rows <= 8 {
            let mut row_refs: [&[u8]; 8] = [&[]; 8];
            let mut count = 0;
            for ky in 0..kernel_rows {
                let dilated_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&dilated_y) {
                    continue;
                }
                let dilated_y = dilated_y as usize;
                row_refs[count] = match storage[row_run[ky]] {
                    Some(index) => &eroded_horizontal[index * rows + slots[dilated_y]],
                    None => &dilated[slots[dilated_y]],
                };
                count += 1;
            }
            combine_rows_uninit(target, count, |index| row_refs[index], false, 255, path);
        } else {
            for ky in 0..kernel_rows {
                let dilated_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&dilated_y) {
                    continue;
                }
                let dilated_y = dilated_y as usize;
                row_plan.push((
                    dilated_y,
                    storage[row_run[ky]].map(|index| index * rows + slots[dilated_y]),
                ));
            }
            combine_rows_uninit(
                target,
                row_plan.len(),
                |index| match row_plan[index].1 {
                    Some(offset) => &eroded_horizontal[offset],
                    None => &dilated[slots[row_plan[index].0]],
                },
                false,
                255,
                path,
            );
            row_plan.clear();
        }
    }
    // SAFETY: 各行の `combine_rows_uninit` が横幅のすべての画素を書く。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, width, height, crate::Channels::One)
}

/// [`Morphology::Close`] の膨張結果に収縮結果を上書きする。
/// OpenCVの `FilterEngine` と同様に収縮に必要な行をリングバッファに保持する。
/// リングバッファの行数は `ring_rows` で決める。
fn morphology_close_in_place(image: Image8<'_>, kernel: &Kernel, path: Simd) -> Option<Image8Buf> {
    let mut grown = morphology_path(image, kernel, true, path)?;
    let (width, height) = (grown.width(), grown.height());
    morphology_in_place(grown.data_mut(), width, height, kernel, false, path);
    Some(grown)
}

/// 収縮または膨張の結果を `data`（`width * height` 画素）に上書きする。
/// 上書き前の画素を後続の行でも参照できるよう、`ring_rows` が返す行数のリングバッファに退避する。
fn morphology_in_place(
    data: &mut [u8],
    width: usize,
    height: usize,
    kernel: &Kernel,
    dilate: bool,
    path: Simd,
) {
    let (anchor_x, anchor_y) = kernel.anchor();
    let kernel_rows = kernel.height();
    let rows = ring_rows(kernel, height);
    let slots = super::ring_slots(height, rows);
    let below = kernel_rows - 1 - anchor_y;
    let border = if dilate { 0 } else { 255 };
    let elements = kernel.values().iter().filter(|&&value| value != 0).count();
    let mut original: Vec<Vec<u8>> = vec![vec![0u8; width]; rows];
    let mut original_row = vec![usize::MAX; rows];
    let all_ones = elements == kernel_rows * kernel.width();
    let run_plan = if all_ones {
        None
    } else {
        kernel_runs(kernel).filter(|(runs, _)| {
            let stored = stored_interval_count(runs, anchor_x);
            morphology_storage(stored, rows, height) == MorphologyStorage::RunRings
        })
    };
    let mut horizontal: Vec<Vec<u8>> = vec![vec![border; width]; rows];
    let mut horizontal_row = vec![usize::MAX; rows];
    // 幅1で中心にある範囲は入力の行そのものなので、横の結果を持たない。
    let mut run_storage: Vec<Option<usize>> = Vec::new();
    let mut stored_runs = 0;
    if let Some((runs, _)) = &run_plan {
        for &(start, end) in runs {
            if end - start == 1 && start == anchor_x {
                run_storage.push(None);
            } else {
                run_storage.push(Some(stored_runs));
                stored_runs += 1;
            }
        }
    }
    let mut run_horizontal = vec![vec![border; width]; stored_runs * rows];
    let mut run_horizontal_row = vec![usize::MAX; stored_runs * rows];
    let mut window = Vec::with_capacity(rows);
    for y in 0..height {
        window.clear();
        let first = y.saturating_sub(anchor_y);
        let last = (y + below).min(height - 1);
        for source_y in first..=last {
            let slot = slots[source_y];
            if original_row[slot] != source_y {
                original[slot].copy_from_slice(&data[source_y * width..][..width]);
                original_row[slot] = source_y;
            }
            window.push(source_y);
        }
        let target = &mut data[y * width..(y + 1) * width];
        if all_ones {
            for &source_y in &window {
                let slot = slots[source_y];
                if horizontal_row[slot] != source_y {
                    let source_row = &original[slot];
                    let horizontal_row_slice = &mut horizontal[slot];
                    horizontal_row_slice.fill(border);
                    for kx in 0..kernel.width() {
                        let offset = kx as isize - anchor_x as isize;
                        let (start, end) = shifted_range(width, offset);
                        if start >= end {
                            continue;
                        }
                        let source_start = (start as isize + offset) as usize;
                        combine_path(
                            &mut horizontal_row_slice[start..end],
                            &source_row[source_start..source_start + end - start],
                            dilate,
                            path,
                        );
                    }
                    horizontal_row[slot] = source_y;
                }
            }
            let mut row_refs = Vec::with_capacity(window.len());
            for &source_y in &window {
                row_refs.push(horizontal[slots[source_y]].as_slice());
            }
            combine_rows(
                target,
                row_refs.len(),
                |index| row_refs[index],
                dilate,
                border,
                path,
            );
            continue;
        }
        if let Some((runs, row_run)) = &run_plan {
            for ky in 0..kernel_rows {
                let source_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&source_y) {
                    continue;
                }
                let source_y = source_y as usize;
                if let Some(index) = run_storage[row_run[ky]] {
                    let slot = index * rows + slots[source_y];
                    if run_horizontal_row[slot] != source_y {
                        fill_horizontal_run(
                            &original[slots[source_y]],
                            &mut run_horizontal[slot],
                            runs[row_run[ky]],
                            anchor_x,
                            dilate,
                            border,
                            path,
                        );
                        run_horizontal_row[slot] = source_y;
                    }
                }
            }
            // 64は下のスタックの `[&[u8]; 64]` の大きさに合わせた区切りで、速さから選んだ値ではない。
            if rows <= 64 {
                let mut row_refs: [&[u8]; 64] = [&[]; 64];
                let mut count = 0;
                for ky in 0..kernel_rows {
                    let source_y = y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&source_y) {
                        continue;
                    }
                    let source_y = source_y as usize;
                    row_refs[count] = match run_storage[row_run[ky]] {
                        Some(index) => &run_horizontal[index * rows + slots[source_y]],
                        None => original[slots[source_y]].as_slice(),
                    };
                    count += 1;
                }
                combine_rows(target, count, |index| row_refs[index], dilate, border, path);
            } else {
                let mut row_refs = Vec::with_capacity(rows);
                for ky in 0..kernel_rows {
                    let source_y = y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&source_y) {
                        continue;
                    }
                    let source_y = source_y as usize;
                    row_refs.push(match run_storage[row_run[ky]] {
                        Some(index) => run_horizontal[index * rows + slots[source_y]].as_slice(),
                        None => original[slots[source_y]].as_slice(),
                    });
                }
                combine_rows(
                    target,
                    row_refs.len(),
                    |index| row_refs[index],
                    dilate,
                    border,
                    path,
                );
            }
            continue;
        }
        if elements > 32 {
            target.fill(border);
            for ky in 0..kernel_rows {
                let source_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&source_y) {
                    continue;
                }
                let source_y = source_y as usize;
                let source_row = &original[slots[source_y]];
                let values = kernel
                    .values()
                    .chunks_exact(kernel.width())
                    .nth(ky)
                    .unwrap_or(&[]);
                for (kx, &included) in values.iter().enumerate() {
                    if included == 0 {
                        continue;
                    }
                    let offset = kx as isize - anchor_x as isize;
                    let (start, end) = shifted_range(width, offset);
                    if start >= end {
                        continue;
                    }
                    let source_start = (start as isize + offset) as usize;
                    combine_path(
                        &mut target[start..end],
                        &source_row[source_start..source_start + end - start],
                        dilate,
                        path,
                    );
                }
            }
            continue;
        }
        let interior_start = anchor_x.min(width);
        let interior_end = width.saturating_sub(anchor_x).max(interior_start);
        if interior_end > interior_start {
            let mut row_refs = Vec::with_capacity(elements);
            for ky in 0..kernel_rows {
                let source_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&source_y) {
                    continue;
                }
                let source_y = source_y as usize;
                let source_row = &original[slots[source_y]];
                let values = kernel
                    .values()
                    .chunks_exact(kernel.width())
                    .nth(ky)
                    .unwrap_or(&[]);
                for (kx, &included) in values.iter().enumerate() {
                    if included != 0 {
                        row_refs.push(&source_row[kx..]);
                    }
                }
            }
            combine_rows(
                &mut target[interior_start..interior_end],
                row_refs.len(),
                |index| row_refs[index],
                dilate,
                border,
                path,
            );
        }
        target[..interior_start].fill(border);
        target[interior_end..].fill(border);
        for ky in 0..kernel_rows {
            let source_y = y as isize + ky as isize - anchor_y as isize;
            if !(0..height as isize).contains(&source_y) {
                continue;
            }
            let source_y = source_y as usize;
            let source_row = &original[slots[source_y]];
            let values = kernel
                .values()
                .chunks_exact(kernel.width())
                .nth(ky)
                .unwrap_or(&[]);
            for (kx, &included) in values.iter().enumerate() {
                if included == 0 {
                    continue;
                }
                let offset = kx as isize - anchor_x as isize;
                for x in (0..interior_start).chain(interior_end..width) {
                    let source_x = x as isize + offset;
                    if !(0..width as isize).contains(&source_x) {
                        continue;
                    }
                    let sample = source_row[source_x as usize];
                    target[x] = if dilate {
                        target[x].max(sample)
                    } else {
                        target[x].min(sample)
                    };
                }
            }
        }
    }
}

/// 3×3の矩形核による収縮と膨張。横方向の3点の結果をリングバッファに保持し、縦方向の3行を直接集約する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn morphology_rect3_avx2(image: Image8<'_>, dilate: bool) -> Image8Buf {
    let width = image.width();
    let height = image.height();
    let source = image.data();
    let mut ring = [
        vec![0u8; width],
        vec![0u8; width],
        vec![0u8; width],
        vec![0u8; width],
    ];
    let mut ring_row = [usize::MAX; 4];
    let mut data = crate::OutputBuffer::<u8>::new(width * height);
    // SAFETY: AVX2の組み込み関数を呼ぶ。リングの行と出力の行は、下のループが横幅の範囲で書く。
    unsafe {
        let mut y = 0;
        while y < height {
            // 2行を同時に集約する。中央の2行の読みを2つの出力で共有する（OpenCVの `MorphColumnVec` と同じ）。
            if y >= 1 && y + 2 < height {
                for source_y in (y - 1)..=(y + 2) {
                    let slot = source_y % 4;
                    if ring_row[slot] != source_y {
                        three_tap_avx2(
                            &mut ring[slot],
                            &source[source_y * width..(source_y + 1) * width],
                            dilate,
                        );
                        ring_row[slot] = source_y;
                    }
                }
                let rows: [&[u8]; 4] = [
                    &ring[(y - 1) % 4],
                    &ring[y % 4],
                    &ring[(y + 1) % 4],
                    &ring[(y + 2) % 4],
                ];
                combine_rect3_pair_avx2(
                    data.as_mut_ptr().add(y * width),
                    data.as_mut_ptr().add((y + 1) * width),
                    width,
                    &rows,
                    dilate,
                );
                y += 2;
                continue;
            }
            let first = y.saturating_sub(1);
            let last = (y + 1).min(height - 1);
            for source_y in first..=last {
                let slot = source_y % 4;
                if ring_row[slot] != source_y {
                    three_tap_avx2(
                        &mut ring[slot],
                        &source[source_y * width..(source_y + 1) * width],
                        dilate,
                    );
                    ring_row[slot] = source_y;
                }
            }
            let mut rows: [&[u8]; 3] = [&[]; 3];
            for (index, source_y) in (first..=last).enumerate() {
                rows[index] = &ring[source_y % 4];
            }
            combine_rect3_avx2(
                data.as_mut_ptr().add(y * width),
                width,
                &rows,
                last - first + 1,
                dilate,
            );
            y += 1;
        }
    }
    // SAFETY: 各行の `combine_rect3_avx2` か `combine_rect3_pair_avx2` が横幅のすべての画素を書く。
    let data = unsafe { data.into_vec() };
    Image8Buf::from_vec(data, width, height, crate::Channels::One)
        .expect("the result has the image's shape")
}

/// 4行の横方向の結果から、2つの出力行をまとめて求める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_rect3_pair_avx2(
    target0: *mut u8,
    target1: *mut u8,
    length: usize,
    rows: &[&[u8]; 4],
    dilate: bool,
) {
    // SAFETY: 呼び出し元がAVX2の検出を確かめている。
    unsafe {
        if dilate {
            combine_rect3_pair_avx2_impl::<true>(target0, target1, length, rows);
        } else {
            combine_rect3_pair_avx2_impl::<false>(target0, target1, length, rows);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_rect3_pair_avx2_impl<const DILATE: bool>(
    target0: *mut u8,
    target1: *mut u8,
    length: usize,
    rows: &[&[u8]; 4],
) {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_max_epu8, _mm256_min_epu8, _mm256_storeu_si256,
    };
    let mut offset = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。各行は `length` 以上の長さで、32バイトずつの範囲を読む。
    unsafe {
        while offset + 32 <= length {
            let above = _mm256_loadu_si256(rows[0].as_ptr().add(offset).cast());
            let middle = _mm256_loadu_si256(rows[1].as_ptr().add(offset).cast());
            let below = _mm256_loadu_si256(rows[2].as_ptr().add(offset).cast());
            let lower = _mm256_loadu_si256(rows[3].as_ptr().add(offset).cast());
            let (first, second) = if DILATE {
                (
                    _mm256_max_epu8(_mm256_max_epu8(above, middle), below),
                    _mm256_max_epu8(_mm256_max_epu8(middle, below), lower),
                )
            } else {
                (
                    _mm256_min_epu8(_mm256_min_epu8(above, middle), below),
                    _mm256_min_epu8(_mm256_min_epu8(middle, below), lower),
                )
            };
            _mm256_storeu_si256(target0.add(offset).cast(), first);
            _mm256_storeu_si256(target1.add(offset).cast(), second);
            offset += 32;
        }
    }
    for column in offset..length {
        let (first, second) = if DILATE {
            (
                rows[0][column].max(rows[1][column]).max(rows[2][column]),
                rows[1][column].max(rows[2][column]).max(rows[3][column]),
            )
        } else {
            (
                rows[0][column].min(rows[1][column]).min(rows[2][column]),
                rows[1][column].min(rows[2][column]).min(rows[3][column]),
            )
        };
        // SAFETY: `target0` と `target1` は `length` 要素を書ける。
        unsafe {
            target0.add(column).write(first);
            target1.add(column).write(second);
        }
    }
}

/// 3行以内の横方向の結果から、画素ごとの最小か最大を取って `target` に書く。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_rect3_avx2(
    target: *mut u8,
    length: usize,
    rows: &[&[u8]; 3],
    count: usize,
    dilate: bool,
) {
    // SAFETY: 呼び出し元がAVX2の検出を確かめている。
    unsafe {
        if dilate {
            combine_rect3_avx2_impl::<true>(target, length, rows, count);
        } else {
            combine_rect3_avx2_impl::<false>(target, length, rows, count);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_rect3_avx2_impl<const DILATE: bool>(
    target: *mut u8,
    length: usize,
    rows: &[&[u8]; 3],
    count: usize,
) {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_max_epu8, _mm256_min_epu8, _mm256_storeu_si256,
    };
    let mut offset = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。各行は `length` 以上の長さで、32バイトずつの範囲を読む。
    unsafe {
        while offset + 32 <= length {
            let mut value = _mm256_loadu_si256(rows[0].as_ptr().add(offset).cast());
            for row in &rows[1..count] {
                let other = _mm256_loadu_si256(row.as_ptr().add(offset).cast());
                value = if DILATE {
                    _mm256_max_epu8(value, other)
                } else {
                    _mm256_min_epu8(value, other)
                };
            }
            _mm256_storeu_si256(target.add(offset).cast(), value);
            offset += 32;
        }
    }
    for column in offset..length {
        let mut value = rows[0][column];
        for row in &rows[1..count] {
            value = if DILATE {
                value.max(row[column])
            } else {
                value.min(row[column])
            };
        }
        // SAFETY: `target` は `length` 要素を書ける。
        unsafe { target.add(column).write(value) };
    }
}

#[expect(
    unsafe_code,
    reason = "AVX2の経路の呼び出しと、全要素を書いた出力の長さの設定に unsafe を使う"
)]
fn morphology_path(
    image: Image8<'_>,
    kernel: &Kernel,
    dilate: bool,
    path: Simd,
) -> Option<Image8Buf> {
    if image.channels_count() != 1 {
        return None;
    }
    let width = image.width();
    let height = image.height();
    let source = image.data();
    let (anchor_x, anchor_y) = kernel.anchor();
    let border = if dilate { 0 } else { 255 };
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2
        && width >= 3
        && kernel.width() == 3
        && kernel.height() == 3
        && anchor_x == 1
        && anchor_y == 1
        && kernel.values().iter().all(|&value| value != 0)
    {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        return Some(unsafe { morphology_rect3_avx2(image, dilate) });
    }
    // 核の各行で非ゼロ要素が連続するなら、区間ごとに横方向の結果をリングバッファへ保存する。
    // 同じ区間を持つ核の行は横方向の結果を共有し、縦方向の処理では必要な行だけを集約する。
    let kernel_rows = kernel.height();
    let rows = ring_rows(kernel, height);
    let run_plan = kernel_runs(kernel).filter(|(runs, _)| {
        let stored = stored_interval_count(runs, anchor_x);
        morphology_storage(stored, rows, height) == MorphologyStorage::RunRings
    });
    if let Some((runs, row_run)) = run_plan {
        let slots = super::ring_slots(height, rows);
        // 幅1で中心にある範囲は入力の行そのものなので、横の結果を持たない。
        let direct: Vec<bool> = runs
            .iter()
            .map(|&(start, end)| end - start == 1 && start == anchor_x)
            .collect();
        let mut storage = Vec::with_capacity(runs.len());
        let mut stored = 0;
        for &is_direct in &direct {
            if is_direct {
                storage.push(None);
            } else {
                storage.push(Some(stored));
                stored += 1;
            }
        }
        let mut horizontal: Vec<Vec<u8>> = vec![vec![border; width]; stored * rows];
        let mut horizontal_row = vec![usize::MAX; stored * rows];
        let mut data = crate::OutputBuffer::new(width * height);
        // 行の出どころ（元の画像の行か、横の結果の枠か）は行ごとに作り直さず、1本のベクトルを使い回す。
        let mut row_plan: Vec<(usize, Option<usize>)> = Vec::new();
        for y in 0..height {
            for ky in 0..kernel_rows {
                let source_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&source_y) {
                    continue;
                }
                let source_y = source_y as usize;
                if let Some(index) = storage[row_run[ky]] {
                    let slot = index * rows + slots[source_y];
                    if horizontal_row[slot] != source_y {
                        fill_horizontal_run(
                            &source[source_y * width..(source_y + 1) * width],
                            &mut horizontal[slot],
                            runs[row_run[ky]],
                            anchor_x,
                            dilate,
                            border,
                            path,
                        );
                        horizontal_row[slot] = source_y;
                    }
                }
            }
            let target = &mut data.spare_capacity_mut()[y * width..(y + 1) * width];
            if kernel_rows <= 8 {
                let mut row_refs: [&[u8]; 8] = [&[]; 8];
                let mut count = 0;
                for ky in 0..kernel_rows {
                    let source_y = y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&source_y) {
                        continue;
                    }
                    let source_y = source_y as usize;
                    row_refs[count] = match storage[row_run[ky]] {
                        Some(index) => &horizontal[index * rows + slots[source_y]],
                        None => &source[source_y * width..(source_y + 1) * width],
                    };
                    count += 1;
                }
                combine_rows_uninit(target, count, |index| row_refs[index], dilate, border, path);
            } else {
                for ky in 0..kernel_rows {
                    let source_y = y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&source_y) {
                        continue;
                    }
                    let source_y = source_y as usize;
                    row_plan.push((
                        source_y,
                        storage[row_run[ky]].map(|index| index * rows + slots[source_y]),
                    ));
                }
                combine_rows_uninit(
                    target,
                    row_plan.len(),
                    |index| match row_plan[index].1 {
                        Some(offset) => &horizontal[offset],
                        None => &source[row_plan[index].0 * width..][..width],
                    },
                    dilate,
                    border,
                    path,
                );
                row_plan.clear();
            }
        }
        // SAFETY: 各行の `combine_rows_uninit` が横幅のすべての画素を書く。
        let data = unsafe { data.into_vec() };
        return Image8Buf::from_vec(data, width, height, crate::Channels::One);
    }
    // 行を連続区間に分解できない核は、非ゼロ要素が指す画素を集約する。
    // 疎な核では内側の列をまとめて処理し、端の列だけ画素ごとに座標を調べる。
    let elements = kernel.values().iter().filter(|&&value| value != 0).count();
    let interior_start = anchor_x.min(width);
    let interior_end = width.saturating_sub(anchor_x).max(interior_start);
    let border_row = vec![border; width];
    let mut data: Vec<u8> = vec![0; width * height];
    for y in 0..height {
        let target = &mut data[y * width..(y + 1) * width];
        if elements > 32 {
            target.fill(border);
            for (ky, values) in kernel.values().chunks_exact(kernel.width()).enumerate() {
                let source_y = y as isize + ky as isize - anchor_y as isize;
                if !(0..height as isize).contains(&source_y) {
                    continue;
                }
                let row = &source[source_y as usize * width..][..width];
                for (kx, &included) in values.iter().enumerate() {
                    if included == 0 {
                        continue;
                    }
                    let offset = kx as isize - anchor_x as isize;
                    let (start, end) = shifted_range(width, offset);
                    if start >= end {
                        continue;
                    }
                    let source_start = (start as isize + offset) as usize;
                    combine_path(
                        &mut target[start..end],
                        &row[source_start..source_start + end - start],
                        dilate,
                        path,
                    );
                }
            }
            continue;
        }
        if interior_end > interior_start {
            let mut row_refs: [&[u8]; 32] = [&[]; 32];
            let mut count = 0;
            for (ky, values) in kernel.values().chunks_exact(kernel.width()).enumerate() {
                let source_y = y as isize + ky as isize - anchor_y as isize;
                let row = if (0..height as isize).contains(&source_y) {
                    &source[source_y as usize * width..][..width]
                } else {
                    &border_row[..]
                };
                for (kx, &included) in values.iter().enumerate() {
                    if included == 0 {
                        continue;
                    }
                    row_refs[count] = &row[kx..];
                    count += 1;
                }
            }
            combine_rows(
                &mut target[interior_start..interior_end],
                count,
                |index| row_refs[index],
                dilate,
                border,
                path,
            );
        }
        target[..interior_start].fill(border);
        target[interior_end..].fill(border);
        for (ky, values) in kernel.values().chunks_exact(kernel.width()).enumerate() {
            let source_y = y as isize + ky as isize - anchor_y as isize;
            if !(0..height as isize).contains(&source_y) {
                continue;
            }
            let row = &source[source_y as usize * width..][..width];
            for (kx, &included) in values.iter().enumerate() {
                if included == 0 {
                    continue;
                }
                let offset = kx as isize - anchor_x as isize;
                for x in (0..interior_start).chain(interior_end..width) {
                    let source_x = x as isize + offset;
                    if !(0..width as isize).contains(&source_x) {
                        continue;
                    }
                    let sample = row[source_x as usize];
                    target[x] = if dilate {
                        target[x].max(sample)
                    } else {
                        target[x].min(sample)
                    };
                }
            }
        }
    }
    Image8Buf::from_vec(data, width, height, crate::Channels::One)
}

/// 核の範囲の並びと、核の行ごとの範囲の番号。
type KernelRuns = (Vec<(usize, usize)>, Vec<usize>);

/// 非ゼロ要素の連続区間の並びと、核の各行が使う区間の番号を求める。
/// 非ゼロ要素がない行や、非ゼロ要素が途切れる行があれば `None`。
fn kernel_runs(kernel: &Kernel) -> Option<KernelRuns> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut row_run = Vec::with_capacity(kernel.height());
    for values in kernel.values().chunks_exact(kernel.width()) {
        let first = values.iter().position(|&value| value != 0)?;
        let last = values.iter().rposition(|&value| value != 0)?;
        if values[first..=last].contains(&0) {
            return None;
        }
        let run = (first, last + 1);
        let index = match runs.iter().position(|&existing| existing == run) {
            Some(index) => index,
            None => {
                runs.push(run);
                runs.len() - 1
            }
        };
        row_run.push(index);
    }
    Some((runs, row_run))
}

/// 核の区間 `run` を使って横方向の収縮または膨張を1行分計算する。画像外の値には `border` を使う。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn fill_horizontal_run(
    source_row: &[u8],
    target: &mut [u8],
    run: (usize, usize),
    anchor_x: usize,
    dilate: bool,
    border: u8,
    path: Simd,
) {
    // 矩形の3点の核は、入力の行を1回読むだけで済む専用の走査にする。
    if run == (0, 3) && anchor_x == 1 && target.len() == source_row.len() && target.len() >= 33 {
        #[cfg(target_arch = "x86_64")]
        if path == Simd::Avx2 {
            // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
            unsafe { three_tap_avx2(target, source_row, dilate) };
            return;
        }
        let _ = path;
        three_tap_scalar(target, source_row, dilate);
        return;
    }
    if run.1 - run.0 == 1 {
        let offset = run.0 as isize - anchor_x as isize;
        let (start, end) = shifted_range(target.len(), offset);
        target[..start].fill(border);
        if start < end {
            let source_start = (start as isize + offset) as usize;
            target[start..end]
                .copy_from_slice(&source_row[source_start..source_start + end - start]);
        }
        target[end..].fill(border);
        return;
    }
    // OpenCVの `MorphRowVec` と同様に核の区間を走査して極値だけを書き込む。入力行を複製してから更新するより書き込みが少ない。
    let offset = run.0 as isize - anchor_x as isize;
    let (start, _) = shifted_range(target.len(), offset);
    let run_length = run.1 - run.0;
    // 核の区間全体が画像内に収まる列の範囲。
    let end = (target.len() as isize - offset - (run_length as isize - 1))
        .clamp(start as isize, target.len() as isize) as usize;
    // 端は核の窓が画像の外にはみ出す。外の画素は境界値（収縮は255、膨張は0）なので、
    // 窓の中で画像に入る画素だけを集める。
    for x in 0..start {
        let mut value = border;
        for tap in 0..run_length {
            let source_x = x as isize + offset + tap as isize;
            if (0..target.len() as isize).contains(&source_x) {
                let sample = source_row[source_x as usize];
                value = if dilate {
                    value.max(sample)
                } else {
                    value.min(sample)
                };
            }
        }
        target[x] = value;
    }
    for x in end..target.len() {
        let mut value = border;
        for tap in 0..run_length {
            let source_x = x as isize + offset + tap as isize;
            if (0..target.len() as isize).contains(&source_x) {
                let sample = source_row[source_x as usize];
                value = if dilate {
                    value.max(sample)
                } else {
                    value.min(sample)
                };
            }
        }
        target[x] = value;
    }
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && end - start >= 128 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        unsafe {
            fill_run_avx2(
                &mut target[start..end],
                source_row,
                start as isize + offset,
                run_length,
                dilate,
            );
        }
        return;
    }
    let _ = path;
    for (column, target) in target[start..end].iter_mut().enumerate() {
        let source_start = (start + column) as isize + offset;
        let mut value = source_row[source_start as usize];
        for tap in 1..run_length {
            let sample = source_row[source_start as usize + tap];
            value = if dilate {
                value.max(sample)
            } else {
                value.min(sample)
            };
        }
        *target = value;
    }
}

/// [`fill_horizontal_run`] のAVX2経路。出力画素ごとに核の区間内の画素を読み、極値を書き込む。
/// OpenCVの `MorphRowVec` と同じく、4ベクトルずつ展開する。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fill_run_avx2(
    target: &mut [u8],
    source: &[u8],
    source_offset: isize,
    run_length: usize,
    dilate: bool,
) {
    // SAFETY: 呼び出し元がAVX2の検出を確かめている。
    unsafe {
        if dilate {
            fill_run_avx2_impl::<true>(target, source, source_offset, run_length);
        } else {
            fill_run_avx2_impl::<false>(target, source, source_offset, run_length);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn fill_run_avx2_impl<const DILATE: bool>(
    target: &mut [u8],
    source: &[u8],
    source_offset: isize,
    run_length: usize,
) {
    use std::arch::x86_64::{
        _mm_loadu_si128, _mm_max_epu8, _mm_min_epu8, _mm_storeu_si128, _mm256_loadu_si256,
        _mm256_max_epu8, _mm256_min_epu8, _mm256_storeu_si256,
    };
    let mut column = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。区間は `shifted_range` が入力を読める範囲に限っており、
    // `column + 32` の範囲は `target` の長さの中にある。
    unsafe {
        while column + 128 <= target.len() {
            let pointer = source
                .as_ptr()
                .add((column as isize + source_offset) as usize);
            let mut value0 = _mm256_loadu_si256(pointer.cast());
            let mut value1 = _mm256_loadu_si256(pointer.add(32).cast());
            let mut value2 = _mm256_loadu_si256(pointer.add(64).cast());
            let mut value3 = _mm256_loadu_si256(pointer.add(96).cast());
            for tap in 1..run_length {
                let sample = pointer.add(tap);
                let sample0 = _mm256_loadu_si256(sample.cast());
                let sample1 = _mm256_loadu_si256(sample.add(32).cast());
                let sample2 = _mm256_loadu_si256(sample.add(64).cast());
                let sample3 = _mm256_loadu_si256(sample.add(96).cast());
                if DILATE {
                    value0 = _mm256_max_epu8(value0, sample0);
                    value1 = _mm256_max_epu8(value1, sample1);
                    value2 = _mm256_max_epu8(value2, sample2);
                    value3 = _mm256_max_epu8(value3, sample3);
                } else {
                    value0 = _mm256_min_epu8(value0, sample0);
                    value1 = _mm256_min_epu8(value1, sample1);
                    value2 = _mm256_min_epu8(value2, sample2);
                    value3 = _mm256_min_epu8(value3, sample3);
                }
            }
            _mm256_storeu_si256(target.as_mut_ptr().add(column).cast(), value0);
            _mm256_storeu_si256(target.as_mut_ptr().add(column + 32).cast(), value1);
            _mm256_storeu_si256(target.as_mut_ptr().add(column + 64).cast(), value2);
            _mm256_storeu_si256(target.as_mut_ptr().add(column + 96).cast(), value3);
            column += 128;
        }
        while column + 32 <= target.len() {
            let pointer = source
                .as_ptr()
                .add((column as isize + source_offset) as usize);
            let mut value = _mm256_loadu_si256(pointer.cast());
            for tap in 1..run_length {
                let sample = _mm256_loadu_si256(pointer.add(tap).cast());
                value = if DILATE {
                    _mm256_max_epu8(value, sample)
                } else {
                    _mm256_min_epu8(value, sample)
                };
            }
            _mm256_storeu_si256(target.as_mut_ptr().add(column).cast(), value);
            column += 32;
        }
        if column < target.len() {
            // 端数は、末尾に重ねるベクトルで書く。全幅の範囲の外は読まないので、
            // 書き直す画素は前の区画と同じ値になる。
            if target.len() >= 32 {
                let tail = target.len() - 32;
                let pointer = source
                    .as_ptr()
                    .add((tail as isize + source_offset) as usize);
                let mut value = _mm256_loadu_si256(pointer.cast());
                for tap in 1..run_length {
                    let sample = _mm256_loadu_si256(pointer.add(tap).cast());
                    value = if DILATE {
                        _mm256_max_epu8(value, sample)
                    } else {
                        _mm256_min_epu8(value, sample)
                    };
                }
                _mm256_storeu_si256(target.as_mut_ptr().add(tail).cast(), value);
            } else if target.len() >= 16 {
                let tail = target.len() - 16;
                let pointer = source
                    .as_ptr()
                    .add((tail as isize + source_offset) as usize);
                let mut value = _mm_loadu_si128(pointer.cast());
                for tap in 1..run_length {
                    let sample = _mm_loadu_si128(pointer.add(tap).cast());
                    value = if DILATE {
                        _mm_max_epu8(value, sample)
                    } else {
                        _mm_min_epu8(value, sample)
                    };
                }
                _mm_storeu_si128(target.as_mut_ptr().add(tail).cast(), value);
            } else {
                for index in column..target.len() {
                    let source_start = (index as isize + source_offset) as usize;
                    let mut value = source[source_start];
                    for tap in 1..run_length {
                        let sample = source[source_start + tap];
                        value = if DILATE {
                            value.max(sample)
                        } else {
                            value.min(sample)
                        };
                    }
                    target[index] = value;
                }
            }
        }
    }
}

/// 矩形の3点の核（中心が1）の横方向の収縮または膨張。入力の行を1回読み、隣り合う3画素の最小か最大を書く。
fn three_tap_scalar(target: &mut [u8], source: &[u8], dilate: bool) {
    let last = target.len() - 1;
    target[0] = if dilate {
        source[0].max(source[1])
    } else {
        source[0].min(source[1])
    };
    target[last] = if dilate {
        source[last].max(source[last - 1])
    } else {
        source[last].min(source[last - 1])
    };
    for x in 1..last {
        target[x] = if dilate {
            source[x - 1].max(source[x]).max(source[x + 1])
        } else {
            source[x - 1].min(source[x]).min(source[x + 1])
        };
    }
}

/// [`three_tap_scalar`] のAVX2経路。32画素ずつ隣り合う3画素の最小か最大を取る。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn three_tap_avx2(target: &mut [u8], source: &[u8], dilate: bool) {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_max_epu8, _mm256_min_epu8, _mm256_storeu_si256,
    };
    let last = target.len() - 1;
    target[0] = if dilate {
        source[0].max(source[1])
    } else {
        source[0].min(source[1])
    };
    target[last] = if dilate {
        source[last].max(source[last - 1])
    } else {
        source[last].min(source[last - 1])
    };
    let mut x = 1;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `source` の `x + 32` バイトまでと `target` の `x..x + 32` を確かめている。
    unsafe {
        while x + 32 < target.len() {
            let before = _mm256_loadu_si256(source.as_ptr().add(x - 1).cast());
            let center = _mm256_loadu_si256(source.as_ptr().add(x).cast());
            let after = _mm256_loadu_si256(source.as_ptr().add(x + 1).cast());
            let value = if dilate {
                _mm256_max_epu8(_mm256_max_epu8(before, center), after)
            } else {
                _mm256_min_epu8(_mm256_min_epu8(before, center), after)
            };
            _mm256_storeu_si256(target.as_mut_ptr().add(x).cast(), value);
            x += 32;
        }
    }
    if x < last {
        let before = &source[x - 1..last - 1];
        let center = &source[x..last];
        let after = &source[x + 1..last + 1];
        for (((&before, &center), &after), value) in before
            .iter()
            .zip(center)
            .zip(after)
            .zip(&mut target[x..last])
        {
            *value = if dilate {
                before.max(center).max(after)
            } else {
                before.min(center).min(after)
            };
        }
    }
}

/// `offset` を足した座標が `0..length` に収まる範囲 `(start, end)`。終端は含まない。
fn shifted_range(length: usize, offset: isize) -> (usize, usize) {
    let start = (-offset).clamp(0, length as isize) as usize;
    let end = (length as isize - offset).clamp(0, length as isize) as usize;
    (start, end)
}

/// 対応する画素の最大値（膨張）か最小値（収縮）を `target` に書き込む。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn combine_path(target: &mut [u8], source: &[u8], dilate: bool, path: Simd) {
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && target.len() >= 32 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        unsafe { combine_avx2(target, source, dilate) };
        return;
    }
    let _ = path;
    if dilate {
        for (target, &sample) in target.iter_mut().zip(source) {
            *target = (*target).max(sample);
        }
    } else {
        for (target, &sample) in target.iter_mut().zip(source) {
            *target = (*target).min(sample);
        }
    }
}

/// [`combine_path`] のAVX2の経路。32バイトずつ最小か最大を取る。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_avx2(target: &mut [u8], source: &[u8], dilate: bool) {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_max_epu8, _mm256_min_epu8, _mm256_storeu_si256,
    };
    let mut offset = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。ループの条件が `target` と `source` の32バイトずつの範囲を確かめている。
    unsafe {
        while offset + 32 <= target.len() {
            let target_value = _mm256_loadu_si256(target[offset..].as_ptr().cast());
            let source_value = _mm256_loadu_si256(source[offset..].as_ptr().cast());
            let value = if dilate {
                _mm256_max_epu8(target_value, source_value)
            } else {
                _mm256_min_epu8(target_value, source_value)
            };
            _mm256_storeu_si256(target[offset..].as_mut_ptr().cast(), value);
            offset += 32;
        }
    }
    if dilate {
        for (target, &sample) in target[offset..].iter_mut().zip(&source[offset..]) {
            *target = (*target).max(sample);
        }
    } else {
        for (target, &sample) in target[offset..].iter_mut().zip(&source[offset..]) {
            *target = (*target).min(sample);
        }
    }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_rows_avx2<'a>(
    target: *mut u8,
    length: usize,
    rows: usize,
    row: impl Fn(usize) -> &'a [u8],
    dilate: bool,
    border: u8,
) {
    // SAFETY: 呼び出し元がAVX2の検出を確かめている。
    unsafe {
        if dilate {
            combine_rows_avx2_impl::<true>(target, length, rows, row, border);
        } else {
            combine_rows_avx2_impl::<false>(target, length, rows, row, border);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn combine_rows_avx2_impl<'a, const DILATE: bool>(
    target: *mut u8,
    length: usize,
    rows: usize,
    row: impl Fn(usize) -> &'a [u8],
    border: u8,
) {
    use std::arch::x86_64::{
        _mm256_loadu_si256, _mm256_max_epu8, _mm256_min_epu8, _mm256_storeu_si256,
    };
    assert!((0..rows).all(|index| row(index).len() >= length));
    if rows == 0 {
        // SAFETY: `target` は `length` 要素を書ける。
        unsafe {
            for column in 0..length {
                target.add(column).write(border);
            }
        }
        return;
    }
    // 先頭の行を初期値にする。画像の外の行は、渡されないか、境界値だけの行として渡される。
    let mut offset = 0;
    // SAFETY: AVX2の組み込み関数を呼ぶ。`assert` が各行の長さを `length` 以上と確かめている。
    unsafe {
        while offset + 128 <= length {
            let first = row(0).as_ptr().add(offset);
            let mut value0 = _mm256_loadu_si256(first.cast());
            let mut value1 = _mm256_loadu_si256(first.add(32).cast());
            let mut value2 = _mm256_loadu_si256(first.add(64).cast());
            let mut value3 = _mm256_loadu_si256(first.add(96).cast());
            for index in 1..rows {
                let pointer = row(index).as_ptr().add(offset);
                let row0 = _mm256_loadu_si256(pointer.cast());
                let row1 = _mm256_loadu_si256(pointer.add(32).cast());
                let row2 = _mm256_loadu_si256(pointer.add(64).cast());
                let row3 = _mm256_loadu_si256(pointer.add(96).cast());
                if DILATE {
                    value0 = _mm256_max_epu8(value0, row0);
                    value1 = _mm256_max_epu8(value1, row1);
                    value2 = _mm256_max_epu8(value2, row2);
                    value3 = _mm256_max_epu8(value3, row3);
                } else {
                    value0 = _mm256_min_epu8(value0, row0);
                    value1 = _mm256_min_epu8(value1, row1);
                    value2 = _mm256_min_epu8(value2, row2);
                    value3 = _mm256_min_epu8(value3, row3);
                }
            }
            _mm256_storeu_si256(target.add(offset).cast(), value0);
            _mm256_storeu_si256(target.add(offset + 32).cast(), value1);
            _mm256_storeu_si256(target.add(offset + 64).cast(), value2);
            _mm256_storeu_si256(target.add(offset + 96).cast(), value3);
            offset += 128;
        }
        while offset + 32 <= length {
            let mut value = _mm256_loadu_si256(row(0).as_ptr().add(offset).cast());
            for index in 1..rows {
                let row_value = _mm256_loadu_si256(row(index).as_ptr().add(offset).cast());
                value = if DILATE {
                    _mm256_max_epu8(value, row_value)
                } else {
                    _mm256_min_epu8(value, row_value)
                };
            }
            _mm256_storeu_si256(target.add(offset).cast(), value);
            offset += 32;
        }
        if offset < length {
            if length >= 32 {
                // 端数は、末尾に重ねるベクトルで書く。各行の同じ列を読むので、
                // 書き直す画素は前の区画と同じ値になる。
                let tail = length - 32;
                let mut value = _mm256_loadu_si256(row(0).as_ptr().add(tail).cast());
                for index in 1..rows {
                    let row_value = _mm256_loadu_si256(row(index).as_ptr().add(tail).cast());
                    value = if DILATE {
                        _mm256_max_epu8(value, row_value)
                    } else {
                        _mm256_min_epu8(value, row_value)
                    };
                }
                _mm256_storeu_si256(target.add(tail).cast(), value);
            } else {
                for column in offset..length {
                    let mut value = row(0)[column];
                    for index in 1..rows {
                        let line = row(index);
                        value = if DILATE {
                            value.max(line[column])
                        } else {
                            value.min(line[column])
                        };
                    }
                    target.add(column).write(value);
                }
            }
        }
    }
}

/// 複数の行の列ごとの極値を1回の走査で求める。入力行がなければ境界値で埋める。
///
/// `row` に0オリジンの添字を渡して入力行を取得する。`rows` は入力行の数。
/// 画像外の行は省くか境界値だけの行として渡す。境界値は極値を変えないので、先頭の行を集約の初期値にできる。
fn combine_rows<'a>(
    target: &mut [u8],
    rows: usize,
    row: impl Fn(usize) -> &'a [u8],
    dilate: bool,
    border: u8,
    path: Simd,
) {
    combine_rows_any(
        target.as_mut_ptr(),
        target.len(),
        rows,
        row,
        dilate,
        border,
        path,
    );
}

/// [`combine_rows`] の、まだ初期化していない出力用。全要素を書く。
fn combine_rows_uninit<'a>(
    target: &mut [core::mem::MaybeUninit<u8>],
    rows: usize,
    row: impl Fn(usize) -> &'a [u8],
    dilate: bool,
    border: u8,
    path: Simd,
) {
    combine_rows_any(
        target.as_mut_ptr().cast(),
        target.len(),
        rows,
        row,
        dilate,
        border,
        path,
    );
}

#[expect(unsafe_code, reason = "書き込み先のポインタを使う")]
fn combine_rows_any<'a>(
    target: *mut u8,
    length: usize,
    rows: usize,
    row: impl Fn(usize) -> &'a [u8],
    dilate: bool,
    border: u8,
    path: Simd,
) {
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 && length >= 32 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。`target` は `length` 要素を書ける。
        unsafe { combine_rows_avx2(target, length, rows, &row, dilate, border) };
        return;
    }
    let _ = path;
    if rows == 0 {
        // SAFETY: `target` は `length` 要素を書ける。
        unsafe {
            for column in 0..length {
                target.add(column).write(border);
            }
        }
        return;
    }
    // 先頭の行を初期値にする。画像の外の行は、渡されないか、境界値だけの行として渡される。
    for column in 0..length {
        let mut value = row(0)[column];
        for index in 1..rows {
            let line = row(index);
            value = if dilate {
                value.max(line[column])
            } else {
                value.min(line[column])
            };
        }
        // SAFETY: `target` は `length` 要素を書ける。
        unsafe { target.add(column).write(value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    #[test]
    fn the_morphology_paths_agree() {
        // 高さが核より小さい画像（16×1・16×2・31×1・33×1）と、3×3の矩形の専用の形が
        // 使われる幅3の画像（3×1）を含める。
        for (width, height) in [
            (1, 1),
            (3, 1),
            (5, 3),
            (16, 1),
            (16, 2),
            (16, 9),
            (31, 1),
            (33, 1),
            (37, 23),
        ] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            let rect = Kernel::rect(3, 3).expect("a valid kernel");
            let ellipse =
                get_structuring_element(StructuringShape::Ellipse, 5, 5).expect("a valid element");
            for kernel in [&rect, &ellipse] {
                for dilate in [false, true] {
                    let expected = morphology_path(image, kernel, dilate, Simd::None);
                    for path in PATHS {
                        if !path.supported() {
                            continue;
                        }
                        assert_eq!(
                            morphology_path(image, kernel, dilate, path),
                            expected,
                            "{width}x{height} {path:?} dilate {dilate}"
                        );
                    }
                }
                let expected = morphology_ex_path(image, kernel, Morphology::Close, Simd::None);
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    assert_eq!(
                        morphology_ex_path(image, kernel, Morphology::Close, path),
                        expected,
                        "{width}x{height} {path:?} close"
                    );
                }
            }
        }
    }

    #[test]
    fn closing_in_place_matches_a_separate_dilation_and_erosion() {
        for (width, height) in [
            (1, 1),
            (2, 1),
            (3, 1),
            (5, 3),
            (16, 1),
            (16, 2),
            (16, 9),
            (31, 1),
            (33, 1),
            (37, 23),
        ] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            let rect_one = Kernel::rect(1, 1).expect("a valid kernel");
            let rect_three = Kernel::rect(3, 3).expect("a valid kernel");
            let rect_five = Kernel::rect(5, 5).expect("a valid kernel");
            let rect_nine = Kernel::rect(3, 9).expect("a valid kernel");
            let rect_sixty_four = Kernel::rect(3, 64).expect("a valid kernel");
            let rect_tall = Kernel::rect(3, 65).expect("a valid kernel");
            let ellipse_five =
                get_structuring_element(StructuringShape::Ellipse, 5, 5).expect("a valid element");
            let ellipse_seven =
                get_structuring_element(StructuringShape::Ellipse, 7, 7).expect("a valid element");
            let ellipse_tall =
                get_structuring_element(StructuringShape::Ellipse, 5, 65).expect("a valid element");
            for kernel in [
                &rect_one,
                &rect_three,
                &rect_five,
                &rect_nine,
                &rect_sixty_four,
                &rect_tall,
                &ellipse_five,
                &ellipse_seven,
                &ellipse_tall,
            ] {
                let grown = morphology_path(image, kernel, true, Simd::None).expect("cv dilates");
                let expected = morphology_path(
                    Image8::gray(grown.data(), width, height)
                        .expect("the result has the image's shape"),
                    kernel,
                    false,
                    Simd::None,
                )
                .expect("cv erodes");
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    assert_eq!(
                        morphology_ex_path(image, kernel, Morphology::Close, path),
                        Some(expected.clone()),
                        "{width}x{height} {path:?} close"
                    );
                }
            }
        }
        // 核が64行を超える場合は、膨張結果に収縮結果を上書きする経路を通す。
        let pixels: Vec<u8> = (0..37 * 23)
            .map(|index| ((index * 53 + 7) % 256) as u8)
            .collect();
        let image = Image8::new(&pixels, 37, 23, Channels::One).expect("a valid image");
        let tall = Kernel::rect(3, 65).expect("a valid kernel");
        assert!(
            morphology_close_ring(image, &tall, Simd::None).is_none(),
            "a kernel with 65 rows uses the in-place fallback"
        );
    }

    #[test]
    fn the_morphology_storage_keeps_the_ring_within_the_image() {
        // 4096×1080の画像に1001×1001の楕円の核: 293区間 × 1001行 > 1080行。
        let large = get_structuring_element(StructuringShape::Ellipse, 1001, 1001)
            .expect("a valid element");
        let height = 1080;
        let (runs, _) = kernel_runs(&large).expect("the ellipse rows are intervals");
        let stored = stored_interval_count(&runs, large.anchor().0);
        let rows = ring_rows(&large, height);
        assert_eq!(stored, 293, "the ellipse has 293 stored intervals");
        assert_eq!(rows, 1001, "the ring keeps the kernel's rows");
        assert_eq!(
            morphology_storage(stored, rows, height),
            MorphologyStorage::Direct
        );

        // 1920×1080の画像に5×5の楕円の核: 1区間 × 5行 <= 1080行。
        let small =
            get_structuring_element(StructuringShape::Ellipse, 5, 5).expect("a valid element");
        let (runs, _) = kernel_runs(&small).expect("the ellipse rows are intervals");
        let stored = stored_interval_count(&runs, small.anchor().0);
        let rows = ring_rows(&small, height);
        assert_eq!(stored, 1, "only the four-wide run needs a ring");
        assert_eq!(rows, 5, "the ring keeps the kernel's rows");
        assert_eq!(
            morphology_storage(stored, rows, height),
            MorphologyStorage::RunRings
        );
    }

    #[test]
    fn the_ring_keeps_only_the_rows_the_window_can_hold() {
        let tall = Kernel::rect(3, 4097).expect("a valid kernel");
        assert_eq!(ring_rows(&tall, 1), 1, "a 1-pixel image needs one row");
        assert_eq!(ring_rows(&tall, 3), 3, "a 3-pixel image needs three rows");
        assert_eq!(
            ring_rows(&tall, 4097),
            4097,
            "a tall image keeps the kernel"
        );
        assert_eq!(
            ring_rows(&tall, 8192),
            4097,
            "the ring never exceeds the kernel"
        );
        let square = Kernel::rect(3, 3).expect("a valid kernel");
        assert_eq!(ring_rows(&square, 2), 2, "the ring keeps the image's rows");
        assert_eq!(ring_rows(&square, 3), 3, "the ring keeps the kernel's rows");
        assert_eq!(
            ring_rows(&square, 10),
            3,
            "the ring never exceeds the kernel"
        );
    }

    /// 核を画像に当て、画像の外を `border` として画素ごとに集約する素直な計算。
    fn direct_morphology(
        source: &[u8],
        width: usize,
        height: usize,
        kernel: &Kernel,
        dilate: bool,
    ) -> Vec<u8> {
        let (anchor_x, anchor_y) = kernel.anchor();
        let border = if dilate { 0 } else { 255 };
        let mut result = vec![0u8; width * height];
        for y in 0..height {
            for x in 0..width {
                let mut value = border;
                for ky in 0..kernel.height() {
                    let source_y = y as isize + ky as isize - anchor_y as isize;
                    if !(0..height as isize).contains(&source_y) {
                        continue;
                    }
                    for kx in 0..kernel.width() {
                        if kernel.values()[ky * kernel.width() + kx] == 0 {
                            continue;
                        }
                        let source_x = x as isize + kx as isize - anchor_x as isize;
                        if !(0..width as isize).contains(&source_x) {
                            continue;
                        }
                        let sample = source[source_y as usize * width + source_x as usize];
                        value = if dilate {
                            value.max(sample)
                        } else {
                            value.min(sample)
                        };
                    }
                }
                result[y * width + x] = value;
            }
        }
        result
    }

    #[test]
    fn a_rectangular_kernel_matches_the_direct_extremes() {
        for (width, height) in [(37, 23), (64, 9), (160, 120)] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            for kernel in [
                Kernel::rect(5, 1).expect("a valid kernel"),
                Kernel::rect(1, 5).expect("a valid kernel"),
                Kernel::rect(5, 3).expect("a valid kernel"),
                Kernel::rect(3, 5).expect("a valid kernel"),
                Kernel::rect(5, 5).expect("a valid kernel"),
            ] {
                for dilate in [false, true] {
                    let expected = direct_morphology(&pixels, width, height, &kernel, dilate);
                    for path in PATHS {
                        if !path.supported() {
                            continue;
                        }
                        let actual = morphology_path(image, &kernel, dilate, path)
                            .expect("cv applies the kernel");
                        if actual.data() != expected.as_slice() {
                            let first = actual
                                .data()
                                .iter()
                                .zip(&expected)
                                .position(|(a, b)| a != b)
                                .unwrap();
                            panic!(
                                "{width}x{height} {}x{} {path:?} dilate {dilate}: first diff at ({}, {}) actual {} expected {}",
                                kernel.width(),
                                kernel.height(),
                                first % width,
                                first / width,
                                actual.data()[first],
                                expected[first]
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_large_ellipse_on_a_short_image_matches_the_direct_extremes() {
        let (width, height) = (40, 12);
        let pixels: Vec<u8> = (0..width * height)
            .map(|index| ((index * 53 + 7) % 256) as u8)
            .collect();
        let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
        let kernel =
            get_structuring_element(StructuringShape::Ellipse, 31, 31).expect("a valid element");
        let (runs, _) = kernel_runs(&kernel).expect("the ellipse rows are intervals");
        let stored = stored_interval_count(&runs, kernel.anchor().0);
        let rows = ring_rows(&kernel, height);
        assert_eq!(
            morphology_storage(stored, rows, height),
            MorphologyStorage::Direct,
            "the 31x31 ellipse on 40x12 exceeds the image rows"
        );
        for dilate in [false, true] {
            let expected = direct_morphology(&pixels, width, height, &kernel, dilate);
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual =
                    morphology_path(image, &kernel, dilate, path).expect("cv applies the kernel");
                assert_eq!(
                    actual.data(),
                    &expected,
                    "{width}x{height} {path:?} dilate {dilate}"
                );
            }
        }
        let grown = direct_morphology(&pixels, width, height, &kernel, true);
        let expected = direct_morphology(&grown, width, height, &kernel, false);
        for path in PATHS {
            if !path.supported() {
                continue;
            }
            let actual = morphology_ex_path(image, &kernel, Morphology::Close, path)
                .expect("cv closes the image");
            assert_eq!(actual.data(), &expected, "{width}x{height} {path:?} close");
        }
    }

    #[test]
    fn a_tall_kernel_on_a_short_image_matches_the_direct_extremes() {
        let kernel = Kernel::rect(3, 4097).expect("a valid kernel");
        for (width, height) in [(64, 1), (64, 3)] {
            let pixels: Vec<u8> = (0..width * height)
                .map(|index| ((index * 53 + 7) % 256) as u8)
                .collect();
            let image = Image8::new(&pixels, width, height, Channels::One).expect("a valid image");
            for dilate in [false, true] {
                let expected = direct_morphology(&pixels, width, height, &kernel, dilate);
                for path in PATHS {
                    if !path.supported() {
                        continue;
                    }
                    let actual = morphology_path(image, &kernel, dilate, path)
                        .expect("cv applies the kernel");
                    assert_eq!(
                        actual.data(),
                        &expected,
                        "{width}x{height} {path:?} dilate {dilate}"
                    );
                }
            }
            let grown = direct_morphology(&pixels, width, height, &kernel, true);
            let expected = direct_morphology(&grown, width, height, &kernel, false);
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual = morphology_ex_path(image, &kernel, Morphology::Close, path)
                    .expect("cv closes the image");
                assert_eq!(actual.data(), &expected, "{width}x{height} {path:?} close");
            }
        }
    }
}
