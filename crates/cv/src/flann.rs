// FLANN（OpenCV 4.14.0の `modules/flann/include/opencv2/flann/kdtree_index.h`・`result_set.h`）の乱択のKD木と近傍の集合をRustへ移した。
// OpenCV 4.14.0の `modules/features2d/src/matchers.cpp` の総当たりの照合（`BFMatcher`）も移した。
// どちらも中身を変えている。
// FLANNの部分の条件は下のBSD、総当たりの照合の部分の条件はApache-2.0。
// 元の表示：
//
// /*M*********************************************************************
//  * Software License Agreement (BSD License)
//  *
//  * Copyright 2008-2009  Marius Muja (mariusm@cs.ubc.ca). All rights reserved.
//  * Copyright 2008-2009  David G. Lowe (lowe@cs.ubc.ca). All rights reserved.
//  *
//  * THE BSD LICENSE
//  *
//  * Redistribution and use in source and binary forms, with or without
//  * modification, are permitted provided that the following conditions
//  * are met:
//  *
//  * 1. Redistributions of source code must retain the above copyright
//  *    notice, this list of conditions and the following disclaimer.
//  * 2. Redistributions in binary form must reproduce the above copyright
//  *    notice, this list of conditions and the following disclaimer in the
//  *    documentation and/or other materials provided with the distribution.
//  *
//  * THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
//  * IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
//  * OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
//  * IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
//  * INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
//  * NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
//  * DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
//  * THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
//  * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
//  * THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//  *************************************************************************/
//
// 総当たりの照合の元の表示：
//
// /*M///////////////////////////////////////////////////////////////////////////////////////
// //
// //  IMPORTANT: READ BEFORE DOWNLOADING, COPYING, INSTALLING OR USING.
// //
// //  By downloading, copying, installing or using the software you agree to this license.
// //  If you do not agree to this license, do not download, install,
// //  copy or use the software.
// //
// //
// //                        Intel License Agreement
// //                For Open Source Computer Vision Library
// //
// // Copyright (C) 2000, Intel Corporation, all rights reserved.
// // Third party copyrights are property of their respective owners.
// //
// // Redistribution and use in source and binary forms, with or without modification,
// // are permitted provided that the following conditions are met:
// //
// //   * Redistribution's of source code must retain the above copyright notice,
// //     this list of conditions and the following disclaimer.
// //
// //   * Redistribution's in binary form must reproduce the above copyright notice,
// //     this list of conditions and the following disclaimer in the documentation
// //     and/or other materials provided with the distribution.
// //
// //   * The name of Intel Corporation may not be used to endorse or promote products
// //     derived from this software without specific prior written permission.
// //
// // This software is provided by the copyright holders and contributors "as is" and
// // any express or implied warranties, including, but not limited to, the implied
// // warranties of merchantability and fitness for a particular purpose are disclaimed.
// // In no event shall the Intel Corporation or contributors be liable for any direct,
// // indirect, incidental, special, exemplary, or consequential damages
// // (including, but not limited to, procurement of substitute goods or services;
// // loss of use, data, or profits; or business interruption) however caused
// // and on any theory of liability, whether in contract, strict liability,
// // or tort (including negligence or otherwise) arising in any way out of
// // the use of this software, even if advised of the possibility of such damage.
// //
// //M*/
//! 記述子の近似近傍。FLANNの乱択のKD木と、総当たりの照合。
//!
//! 木は1点を葉に持ち、節では平均で分ける。
//! 分ける次元は分散の大きい上位5つから乱数で選ぶ。
//! 探索は最良優先で、`checks` 個の点との距離を測ったら止める（木をまたいで数える）。
//! 乱数は固定の種で、同じ入力からは同じ結果になる。

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

use crate::features::DESCRIPTOR_DIM;
use crate::simd::Simd;
use crate::splitmix::SplitMix64;

/// 近傍の設定。木の数と点の数の既定はFLANNと同じ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexConfig {
    /// 木の数（FLANNの `trees`）。
    pub trees: usize,
    /// 記述子1つで距離を測る点の数の上限（FLANNの `checks`）。
    pub checks: usize,
    /// 乱数の種。同じ種と同じ入力からは同じ木ができる。
    pub seed: u64,
}

impl Default for IndexConfig {
    fn default() -> Self {
        Self {
            trees: 4,
            checks: 32,
            seed: 0x5eed_5eed_5eed_5eed,
        }
    }
}

/// 見つかった近傍。`distance` はL2の距離（平方根を取ったもの）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbor {
    pub index: usize,
    pub distance: f32,
}

/// 記述子の乱択KD木の森。記述子を所有し、木はその添字を持つ。
pub struct DescriptorIndex {
    descriptors: Vec<f32>,
    trees: Vec<Vec<Node>>,
    config: IndexConfig,
}

/// 木の節。葉は `left` が `u32::MAX` で、`point` が記述子の添字。
#[derive(Clone, Copy, Debug)]
struct Node {
    left: u32,
    right: u32,
    dim: u8,
    point: u32,
    cut: f32,
}

impl Node {
    fn leaf(point: u32) -> Self {
        Self {
            left: u32::MAX,
            right: u32::MAX,
            dim: 0,
            point,
            cut: 0.0,
        }
    }

    fn internal(dim: usize, cut: f32, left: u32, right: u32) -> Self {
        Self {
            left,
            right,
            dim: dim as u8,
            point: u32::MAX,
            cut,
        }
    }

    fn is_leaf(&self) -> bool {
        self.left == u32::MAX
    }
}

/// 最良優先の探索で持つ、まだ行っていない枝。
#[derive(Clone, Copy, Debug)]
struct Branch {
    distance_sq: f32,
    tree: u32,
    node: u32,
}

impl PartialEq for Branch {
    fn eq(&self, other: &Self) -> bool {
        self.distance_sq == other.distance_sq && self.tree == other.tree && self.node == other.node
    }
}

impl Eq for Branch {}

impl PartialOrd for Branch {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Branch {
    fn cmp(&self, other: &Self) -> Ordering {
        self.distance_sq
            .total_cmp(&other.distance_sq)
            .then_with(|| self.tree.cmp(&other.tree))
            .then_with(|| self.node.cmp(&other.node))
    }
}

/// 近い2つを保つ（OpenCVの `KNNResultSet`）。距離は2乗のまま比べる。
#[derive(Clone, Copy, Debug)]
struct Nearest {
    index: [usize; 2],
    distance_sq: [f32; 2],
    len: usize,
}

impl Nearest {
    fn new() -> Self {
        Self {
            index: [usize::MAX; 2],
            distance_sq: [f32::INFINITY; 2],
            len: 0,
        }
    }

    fn full(&self) -> bool {
        self.len == 2
    }

    fn worst(&self) -> f32 {
        if self.full() {
            self.distance_sq[1]
        } else {
            f32::INFINITY
        }
    }

    fn add(&mut self, distance_sq: f32, index: usize) {
        if distance_sq >= self.worst() {
            return;
        }
        if self.len < 2 {
            self.len += 1;
        }
        let mut slot = self.len - 1;
        while slot > 0 {
            if distance_sq > self.distance_sq[slot - 1] {
                break;
            }
            self.distance_sq[slot] = self.distance_sq[slot - 1];
            self.index[slot] = self.index[slot - 1];
            slot -= 1;
        }
        self.distance_sq[slot] = distance_sq;
        self.index[slot] = index;
    }
}

/// 受け付ける値の絶対値の上限（2の59乗）。差の2乗を128個足しても2の127乗までで、`f32` の無限大にならない。
/// 無限大の距離は、近傍が無いことと区別できない。
const VALUE_LIMIT: f32 = (1u64 << 59) as f32;

/// 全部の値が有限で、距離の2乗があふれない大きさか。
fn values_fit(values: &[f32]) -> bool {
    values.iter().all(|value| value.abs() <= VALUE_LIMIT)
}

/// 節点数 `2 * rows - 1` と木の数がそれぞれ `u32` に収まるか。
fn dimensions_fit(rows: usize, trees: usize) -> bool {
    rows > 0
        && trees > 0
        && rows
            .checked_mul(2)
            .and_then(|twice| twice.checked_sub(1))
            .is_some_and(|nodes| u32::try_from(nodes).is_ok())
        && u32::try_from(trees).is_ok()
}

impl DescriptorIndex {
    /// 1行128要素の記述子からKD木を作る。
    /// 記述子が空、長さが128の倍数でない、または有限でないか絶対値が2の59乗を超える要素を含む場合は `None`。
    /// 木の数が0の場合や、節点数か木の数が `u32` に収まらない場合も `None`。
    pub fn build(descriptors: Vec<f32>, config: IndexConfig) -> Option<Self> {
        if descriptors.is_empty()
            || !descriptors.len().is_multiple_of(DESCRIPTOR_DIM)
            || !values_fit(&descriptors)
            || !dimensions_fit(descriptors.len() / DESCRIPTOR_DIM, config.trees)
        {
            return None;
        }
        let rows = descriptors.len() / DESCRIPTOR_DIM;
        let mut rng = SplitMix64::new(config.seed);
        let mut trees = Vec::with_capacity(config.trees);
        for _ in 0..config.trees {
            let mut order: Vec<u32> = (0..rows as u32).collect();
            shuffle(&mut order, &mut rng);
            let mut nodes = Vec::with_capacity(rows * 2);
            divide(&descriptors, &mut order, &mut nodes, &mut rng);
            trees.push(nodes);
        }
        Some(Self {
            descriptors,
            trees,
            config,
        })
    }

    /// 索引に入れた記述子。
    pub fn descriptors(&self) -> &[f32] {
        &self.descriptors
    }

    /// 索引に入れた記述子の行数。
    pub fn len(&self) -> usize {
        self.descriptors.len() / DESCRIPTOR_DIM
    }

    pub fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }

    /// `query`（行優先で `128` 個ずつの `f32`）の行ごとに、近い2つを返す。
    ///
    /// `None`：長さが `128` の倍数でない、または有限でないか絶対値が2の59乗を超える値を含む。
    /// 近傍の欄の `None` は、索引の行が足りないこと。`checks` は全KD木を通じて距離を測る点の数の目安。
    pub fn knn2(&self, query: &[f32]) -> Option<Vec<[Option<Neighbor>; 2]>> {
        if !query.len().is_multiple_of(DESCRIPTOR_DIM) || !values_fit(query) {
            return None;
        }
        let rows = query.len() / DESCRIPTOR_DIM;
        let mut out = vec![[None; 2]; rows];
        if self.is_empty() || rows == 0 {
            return Some(out);
        }
        let mut seen = vec![0u32; self.len()];
        let mut stamp = 0u32;
        let mut heap: BinaryHeap<Reverse<Branch>> = BinaryHeap::new();
        for row in 0..rows {
            stamp = stamp.wrapping_add(1);
            if stamp == 0 {
                seen.fill(0);
                stamp = 1;
            }
            let descriptor = &query[row * DESCRIPTOR_DIM..(row + 1) * DESCRIPTOR_DIM];
            let mut nearest = Nearest::new();
            let mut checked = 0usize;
            heap.clear();
            for (tree_index, tree) in self.trees.iter().enumerate() {
                self.search_level(
                    tree,
                    tree_index as u32,
                    0,
                    0.0,
                    descriptor,
                    &mut nearest,
                    &mut checked,
                    &mut heap,
                    &mut seen,
                    stamp,
                );
                if checked >= self.config.checks && nearest.full() {
                    break;
                }
            }
            while let Some(Reverse(branch)) = heap.pop() {
                if checked >= self.config.checks && nearest.full() {
                    break;
                }
                let tree = &self.trees[branch.tree as usize];
                self.search_level(
                    tree,
                    branch.tree,
                    branch.node,
                    branch.distance_sq,
                    descriptor,
                    &mut nearest,
                    &mut checked,
                    &mut heap,
                    &mut seen,
                    stamp,
                );
            }
            for slot in 0..nearest.len {
                out[row][slot] = Some(Neighbor {
                    index: nearest.index[slot],
                    distance: nearest.distance_sq[slot].sqrt(),
                });
            }
        }
        Some(out)
    }

    fn search_level(
        &self,
        tree: &[Node],
        tree_index: u32,
        node_index: u32,
        mindist_sq: f32,
        query: &[f32],
        nearest: &mut Nearest,
        checked: &mut usize,
        heap: &mut BinaryHeap<Reverse<Branch>>,
        seen: &mut [u32],
        stamp: u32,
    ) {
        let node = &tree[node_index as usize];
        if nearest.worst() < mindist_sq {
            return;
        }
        if node.is_leaf() {
            let index = node.point as usize;
            if seen[index] == stamp || (*checked >= self.config.checks && nearest.full()) {
                return;
            }
            seen[index] = stamp;
            *checked += 1;
            nearest.add(distance_sq(query, &self.descriptors, index), index);
            return;
        }
        let value = query[node.dim as usize];
        let difference = value - node.cut;
        let (best, other) = if difference < 0.0 {
            (node.left, node.right)
        } else {
            (node.right, node.left)
        };
        let branch_distance_sq = mindist_sq + difference * difference;
        if branch_distance_sq < nearest.worst() || !nearest.full() {
            heap.push(Reverse(Branch {
                distance_sq: branch_distance_sq,
                tree: tree_index,
                node: other,
            }));
        }
        self.search_level(
            tree, tree_index, best, mindist_sq, query, nearest, checked, heap, seen, stamp,
        );
    }
}

/// 総当たりで近い2つを返す。比の検定と幾何の検証に使う（OpenCVの `BFMatcher` と同じ）。
///
/// `None`：長さが `128` の倍数でない、または有限でないか絶対値が2の59乗を超える値を含む。
/// 問い合わせが空なら `Some`（空）、見本が空なら問い合わせの行ごとに `[None, None]`。
pub fn brute_force_knn2(train: &[f32], query: &[f32]) -> Option<Vec<[Option<Neighbor>; 2]>> {
    if !query.len().is_multiple_of(DESCRIPTOR_DIM)
        || !train.len().is_multiple_of(DESCRIPTOR_DIM)
        || !values_fit(query)
        || !values_fit(train)
    {
        return None;
    }
    let rows = query.len() / DESCRIPTOR_DIM;
    let train_rows = train.len() / DESCRIPTOR_DIM;
    let mut out = vec![[None; 2]; rows];
    if rows == 0 || train_rows == 0 {
        return Some(out);
    }
    let path = Simd::available();
    for row in 0..rows {
        let descriptor = &query[row * DESCRIPTOR_DIM..(row + 1) * DESCRIPTOR_DIM];
        let nearest = nearest_two(descriptor, train, train_rows, path);
        for slot in 0..nearest.len {
            out[row][slot] = Some(Neighbor {
                index: nearest.index[slot],
                distance: nearest.distance_sq[slot].sqrt(),
            });
        }
    }
    Some(out)
}

/// `query` から `train` の各行への距離を測り、近い2つを返す。
#[cfg_attr(
    target_arch = "x86_64",
    expect(
        unsafe_code,
        reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
    )
)]
fn nearest_two(query: &[f32], train: &[f32], rows: usize, path: Simd) -> Nearest {
    match path {
        Simd::None => nearest_two_scalar(query, train, rows),
        #[cfg(target_arch = "x86_64")]
        // SAFETY: 経路は `Simd::available` がこの機械の対応を確かめて選んだ。
        Simd::Sse2 => unsafe { nearest_two_sse2(query, train, rows) },
        #[cfg(target_arch = "x86_64")]
        // SAFETY: 経路は `Simd::available` がこの機械の対応を確かめて選んだ。
        Simd::Avx2 => unsafe { nearest_two_avx2(query, train, rows) },
        // x86_64 の外では `Simd::available` がこの2つを選ばないが、変種は残るので素の経路で受ける。
        #[cfg(not(target_arch = "x86_64"))]
        Simd::Sse2 | Simd::Avx2 => nearest_two_scalar(query, train, rows),
    }
}

fn nearest_two_scalar(query: &[f32], train: &[f32], rows: usize) -> Nearest {
    let mut nearest = Nearest::new();
    for index in 0..rows {
        let other = &train[index * DESCRIPTOR_DIM..(index + 1) * DESCRIPTOR_DIM];
        let mut sum = 0.0f32;
        for (a, b) in query.iter().zip(other) {
            let difference = a - b;
            sum += difference * difference;
        }
        nearest.add(sum, index);
    }
    nearest
}

/// [`nearest_two`] のSSE2の経路。
///
/// unsafe はSSE2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[expect(
    unsafe_code,
    reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn nearest_two_sse2(query: &[f32], train: &[f32], rows: usize) -> Nearest {
    use std::arch::x86_64::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_setzero_ps, _mm_sub_ps};
    let mut nearest = Nearest::new();
    for index in 0..rows {
        let mut k = 0;
        // SAFETY: `DESCRIPTOR_DIM` は4の倍数で、読む4要素はどちらの記述子の中にある。
        let sum = unsafe {
            let other = train.as_ptr().add(index * DESCRIPTOR_DIM);
            let mut sum = _mm_setzero_ps();
            while k + 4 <= DESCRIPTOR_DIM {
                let a = _mm_loadu_ps(query.as_ptr().add(k));
                let b = _mm_loadu_ps(other.add(k));
                let difference = _mm_sub_ps(a, b);
                sum = _mm_add_ps(sum, _mm_mul_ps(difference, difference));
                k += 4;
            }
            let mut lanes = [0.0f32; 4];
            std::arch::x86_64::_mm_storeu_ps(lanes.as_mut_ptr(), sum);
            lanes[0] + lanes[1] + lanes[2] + lanes[3]
        };
        nearest.add(sum, index);
    }
    nearest
}

/// [`nearest_two`] のAVX2の経路。
///
/// unsafe はAVX2の組み込み関数の呼び出しだけに使う。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "SSE2/AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn nearest_two_avx2(query: &[f32], train: &[f32], rows: usize) -> Nearest {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_setzero_ps, _mm256_storeu_ps,
        _mm256_sub_ps,
    };
    let mut nearest = Nearest::new();
    for index in 0..rows {
        let mut k = 0;
        // SAFETY: `DESCRIPTOR_DIM` は8の倍数で、読む8要素はどちらの記述子の中にある。
        let sum = unsafe {
            let other = train.as_ptr().add(index * DESCRIPTOR_DIM);
            let mut sum = _mm256_setzero_ps();
            while k + 8 <= DESCRIPTOR_DIM {
                let a = _mm256_loadu_ps(query.as_ptr().add(k));
                let b = _mm256_loadu_ps(other.add(k));
                let difference = _mm256_sub_ps(a, b);
                sum = _mm256_add_ps(sum, _mm256_mul_ps(difference, difference));
                k += 8;
            }
            let mut lanes = [0.0f32; 8];
            _mm256_storeu_ps(lanes.as_mut_ptr(), sum);
            lanes.iter().sum()
        };
        nearest.add(sum, index);
    }
    nearest
}

/// 記述子 `index` と `query` のL2の2乗。
fn distance_sq(query: &[f32], descriptors: &[f32], index: usize) -> f32 {
    let other = &descriptors[index * DESCRIPTOR_DIM..(index + 1) * DESCRIPTOR_DIM];
    let mut sum = 0.0f32;
    for (a, b) in query.iter().zip(other) {
        let difference = a - b;
        sum += difference * difference;
    }
    sum
}

/// 木を1つ作る。作ったルートの添字を返す。
fn divide(
    descriptors: &[f32],
    order: &mut [u32],
    nodes: &mut Vec<Node>,
    rng: &mut SplitMix64,
) -> u32 {
    let index = nodes.len() as u32;
    nodes.push(Node::leaf(order.first().copied().unwrap_or(0)));
    if order.len() <= 1 {
        return index;
    }
    let (split, dim, cut) = mean_split(descriptors, order, rng);
    let (left_order, right_order) = order.split_at_mut(split);
    let left = divide(descriptors, left_order, nodes, rng);
    let right = divide(descriptors, right_order, nodes, rng);
    nodes[index as usize] = Node::internal(dim, cut, left, right);
    index
}

/// 分散の大きい上位5つから次元を1つ選び、平均で分ける。分ける位置と次元と値を返す。
fn mean_split(descriptors: &[f32], order: &mut [u32], rng: &mut SplitMix64) -> (usize, usize, f32) {
    const RAND_DIM: usize = 5;
    const SAMPLE_MEAN: usize = 100;
    let count = order.len();
    let sampled = count.min(SAMPLE_MEAN + 1);
    let mut mean = [0.0f32; DESCRIPTOR_DIM];
    for &index in &order[..sampled] {
        let row = &descriptors[index as usize * DESCRIPTOR_DIM..][..DESCRIPTOR_DIM];
        for (slot, &value) in mean.iter_mut().zip(row) {
            *slot += value;
        }
    }
    let sampled_scale = 1.0 / sampled as f32;
    for value in &mut mean {
        *value *= sampled_scale;
    }
    let mut variance = [0.0f32; DESCRIPTOR_DIM];
    for &index in &order[..sampled] {
        let row = &descriptors[index as usize * DESCRIPTOR_DIM..][..DESCRIPTOR_DIM];
        for (dim, &value) in row.iter().enumerate() {
            let difference = value - mean[dim];
            variance[dim] += difference * difference;
        }
    }
    let mut top = [0usize; RAND_DIM];
    let mut top_count = 0usize;
    for (dim, &value) in variance.iter().enumerate() {
        if top_count < RAND_DIM || value > variance[top[top_count - 1]] {
            if top_count < RAND_DIM {
                top[top_count] = dim;
                top_count += 1;
            } else {
                top[top_count - 1] = dim;
            }
            let mut slot = top_count - 1;
            while slot > 0 && variance[top[slot]] > variance[top[slot - 1]] {
                top.swap(slot, slot - 1);
                slot -= 1;
            }
        }
    }
    let dim = top[(rng.next_u64() % top_count as u64) as usize];
    let cut = mean[dim];
    let (lim1, lim2) = plane_split(descriptors, order, dim, cut);
    let half = count / 2;
    let mut split = if lim1 > half {
        lim1
    } else if lim2 < half {
        lim2
    } else {
        half
    };
    if lim1 == count || lim2 == 0 {
        split = half;
    }
    (split.clamp(1, count - 1), dim, cut)
}

/// `dim` の値が `cut` より小さい・等しい・大きい点に並べ替え、境目の2つを返す（FLANNの `planeSplit`）。
fn plane_split(descriptors: &[f32], order: &mut [u32], dim: usize, cut: f32) -> (usize, usize) {
    let count = order.len();
    let value = |index: u32| descriptors[index as usize * DESCRIPTOR_DIM + dim];
    let (mut left, mut right) = (0usize, count as isize - 1);
    loop {
        while left as isize <= right && value(order[left]) < cut {
            left += 1;
        }
        while left as isize <= right && value(order[right as usize]) >= cut {
            right -= 1;
        }
        if left as isize > right {
            break;
        }
        order.swap(left, right as usize);
        left += 1;
        right -= 1;
    }
    let lim1 = left;
    right = count as isize - 1;
    loop {
        while left as isize <= right && value(order[left]) <= cut {
            left += 1;
        }
        while left as isize <= right && value(order[right as usize]) > cut {
            right -= 1;
        }
        if left as isize > right {
            break;
        }
        order.swap(left, right as usize);
        left += 1;
        right -= 1;
    }
    (lim1, left)
}

fn shuffle(order: &mut [u32], rng: &mut SplitMix64) {
    for i in (1..order.len()).rev() {
        let j = (rng.next_u64() % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 128次元の、行ごとに違う記述子。
    fn descriptors(rows: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(rows * DESCRIPTOR_DIM);
        for row in 0..rows {
            for dim in 0..DESCRIPTOR_DIM {
                out.push(((row * 37 + dim * 11) % 251) as f32);
            }
        }
        out
    }

    #[test]
    fn the_dimensions_that_fit_the_tree_node_numbers_are_exact() {
        assert!(dimensions_fit(1, 1));
        assert!(dimensions_fit(2_147_483_648, u32::MAX as usize));
        assert!(!dimensions_fit(2_147_483_649, 1));
        assert!(!dimensions_fit(0, 1));
        assert!(!dimensions_fit(1, 0));
        assert!(dimensions_fit(1, u32::MAX as usize));
        assert!(!dimensions_fit(1, u32::MAX as usize + 1));
    }

    #[test]
    fn the_two_nearest_are_the_two_closest_rows() {
        let data = descriptors(200);
        let index = DescriptorIndex::build(
            data.clone(),
            IndexConfig {
                trees: 3,
                checks: 64,
                seed: 7,
            },
        )
        .expect("an index");
        let query = &data[..DESCRIPTOR_DIM];
        let found = index.knn2(query).expect("the query has 128 values");
        let first = found[0][0].as_ref().expect("a nearest neighbour");
        assert_eq!(first.index, 0);
        assert!(first.distance < 1.0e-3);
        assert!(found[0][1].is_some());
    }

    #[test]
    fn the_same_seed_gives_the_same_neighbours() {
        let data = descriptors(500);
        let config = IndexConfig::default();
        let a = DescriptorIndex::build(data.clone(), config).expect("an index");
        let b = DescriptorIndex::build(data.clone(), config).expect("an index");
        let query = &data[..DESCRIPTOR_DIM * 5];
        assert_eq!(a.knn2(query), b.knn2(query));
    }

    #[test]
    fn brute_force_finds_the_exact_two() {
        let data = descriptors(120);
        let query = &data[..DESCRIPTOR_DIM * 3];
        let found = brute_force_knn2(&data, query).expect("the query has 384 values");
        assert_eq!(found[0][0].as_ref().expect("a neighbour").index, 0);
        assert_eq!(found[1][0].as_ref().expect("a neighbour").index, 1);
        assert_eq!(found[2][0].as_ref().expect("a neighbour").index, 2);
    }

    #[test]
    fn the_simd_distances_find_the_same_two() {
        let data = descriptors(120);
        let query = &data[..DESCRIPTOR_DIM];
        let scalar = nearest_two(query, &data, 120, Simd::None);
        for path in [Simd::Sse2, Simd::Avx2] {
            if !path.supported() {
                continue;
            }
            let fast = nearest_two(query, &data, 120, path);
            assert_eq!(fast.len, scalar.len, "{path:?}");
            for slot in 0..scalar.len {
                assert_eq!(fast.index[slot], scalar.index[slot], "{path:?}");
                let difference = (fast.distance_sq[slot] - scalar.distance_sq[slot]).abs();
                assert!(
                    difference <= 1.0e-3 * scalar.distance_sq[slot].max(1.0),
                    "{path:?} slot {slot}: {difference}"
                );
            }
        }
    }
}
