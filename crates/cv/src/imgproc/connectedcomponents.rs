// OpenCV 4.14.0の `modules/imgproc/src/connectedcomponents.cpp` をRustへ移し、変更を加えたもの。
// 移したのは `cv::connectedComponentsWithStats`・`connectedComponents_sub1`・`LabelingBolelli`
// （8近傍の1スレッドの経路）・`CCStatsOp`・`flattenL`・union-findの関数。
// 判定の木は `ccl_bolelli_forest*.inc.hpp` から `connectedcomponents_forest.rs` を作った。
// OpenCVの部分の条件はApache-2.0。元の著作権の表示：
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
// 2011 Jason Newton <nevion@gmail.com>
// 2016, 2021 Costantino Grana <costantino.grana@unimore.it>
// 2016, 2021 Federico Bolelli <federico.bolelli@unimore.it>
// 2016 Lorenzo Baraldi <lorenzo.baraldi@unimore.it>
// 2016 Roberto Vezzani <roberto.vezzani@unimore.it>
// 2016 Michele Cancilla <cancilla.michele@gmail.com>
// 2021 Stefano Allegretti <stefano.allegretti@unimore.it>
//M*/
//! 塊のラベル（OpenCVの `connectedComponentsWithStats`）。
//!
//! 8ビットの1チャンネル画像で、値が0でない画素を8近傍でつないで塊に分ける。
//! 画素ごとのラベル（`i32`）と塊ごとの外接矩形・面積・重心を返す。ラベルの番号はOpenCVと一致し、0番は背景。
//! 並列処理は行わない。

use super::connectedcomponents_forest::{run_firstline, run_forest, run_lastline, run_singleline};
use crate::Image8;

/// 塊ごとの外接矩形と面積。フィールドの順序はOpenCVの統計の列順に対応する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentStats {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub area: i32,
}

/// 画素ごとのラベルと塊ごとの統計。
#[derive(Clone, Debug, PartialEq)]
pub struct Components {
    /// 画素ごとのラベル（行優先）。0は背景。
    pub labels: Vec<i32>,
    pub width: usize,
    pub height: usize,
    /// ラベル順の統計。先頭は背景。
    pub stats: Vec<ComponentStats>,
    /// ラベル順の重心の `[x, y]` 座標。背景の画素がなければ先頭は `[NaN, NaN]`。
    pub centroids: Vec<[f64; 2]>,
}

impl Components {
    /// ラベルの数（背景を含む）。
    pub fn count(&self) -> usize {
        self.stats.len()
    }
}

/// 前景を8近傍で塊に分ける。3チャンネル画像か、画素数が `i32` に収まらない画像なら `None`。
pub fn connected_components_with_stats(image: Image8<'_>) -> Option<Components> {
    if image.channels_count() != 1 {
        return None;
    }
    let width = image.width();
    let height = image.height();
    let pixels = width.checked_mul(height)?;
    // ラベルの型は `i32`。画素より多いラベルは付かない。
    if i32::try_from(pixels).is_err() {
        return None;
    }
    let label_count = crate::checked_allocation::<i32>(pixels)?;
    let mut labels = vec![0i32; label_count];
    // OpenCVの `Plength`。2×2ブロックあたり新しいラベルは高々1つ。
    let blocks = height.div_ceil(2).checked_mul(width.div_ceil(2))?;
    let parent_count = crate::checked_allocation::<i32>(blocks.checked_add(1)?)?;
    let parents = vec![0i32; parent_count];
    let (mut parents, next_label) = {
        let mut scan = Scan {
            image: image.data(),
            labels: &mut labels,
            parents,
            next_label: 1,
            width,
            row_offsets: row_offsets(0, width),
            column: -2,
        };
        if height == 1 {
            run_singleline(&mut scan);
        } else {
            run_firstline(&mut scan);
            let even_rows = height & !1;
            let mut row = 2;
            while row < even_rows {
                scan.set_row(row);
                run_forest(&mut scan);
                row += 2;
            }
            if height % 2 == 1 {
                scan.set_row(height - 1);
                run_lastline(&mut scan);
            }
        }
        let Scan {
            parents,
            next_label,
            ..
        } = scan;
        (parents, next_label)
    };
    let label_count = flatten(&mut parents, next_label);
    let (stats, centroids) = second_scan(
        image.data(),
        &mut labels,
        width,
        height,
        &parents,
        label_count,
    );
    Some(Components {
        labels,
        width,
        height,
        stats,
        centroids,
    })
}

/// `row` とその上下2行ずつの行頭の添字。
fn row_offsets(row: usize, width: usize) -> [isize; 5] {
    let mut offsets = [0isize; 5];
    for (index, offset) in offsets.iter_mut().enumerate() {
        *offset = (row as isize + index as isize - 2) * width as isize;
    }
    offsets
}

/// 塊のラベルの1回目の走査の作業領域。判定の木（`connectedcomponents_forest.rs`）が使う。
pub(super) struct Scan<'a> {
    image: &'a [u8],
    labels: &'a mut [i32],
    parents: Vec<i32>,
    next_label: i32,
    pub(super) width: usize,
    row_offsets: [isize; 5],
    pub(super) column: isize,
}

impl Scan<'_> {
    /// 次に処理する2×2ブロックの行へ移り、行頭の添字を更新する。
    fn set_row(&mut self, row: usize) {
        self.row_offsets = row_offsets(row, self.width);
        self.column = -2;
    }

    /// 現在の2×2ブロックの左上から `(dy, dx)` 離れた画素が前景か。
    #[inline]
    pub(super) fn foreground(&self, dy: isize, dx: isize) -> bool {
        self.pixel(dy, dx) > 0
    }

    #[inline]
    fn pixel(&self, dy: isize, dx: isize) -> u8 {
        let index = self.row_offsets[(dy + 2) as usize] + self.column + dx;
        self.image[index as usize]
    }

    #[inline]
    fn label(&self, dy: isize, dx: isize) -> i32 {
        let index = self.row_offsets[(dy + 2) as usize] + self.column + dx;
        self.labels[index as usize]
    }

    #[inline]
    fn set_label(&mut self, dy: isize, dx: isize, value: i32) {
        let index = self.row_offsets[(dy + 2) as usize] + self.column + dx;
        self.labels[index as usize] = value;
    }

    /// ラベルの木のルートを探す（`findRoot`）。
    #[inline]
    fn find_root(&self, start: i32) -> i32 {
        let mut root = start;
        while self.parents[root as usize] < root {
            root = self.parents[root as usize];
        }
        root
    }

    /// ラベル `i` からルートまでの各節の親を `root` に付け替える（`setRoot`）。
    #[inline]
    fn set_root(&mut self, mut i: i32, root: i32) {
        while self.parents[i as usize] < i {
            let next = self.parents[i as usize];
            self.parents[i as usize] = root;
            i = next;
        }
        self.parents[i as usize] = root;
    }

    /// ラベル `i` と `j` の木を合わせ、新しいルートを返す（`set_union`）。
    #[inline]
    fn union(&mut self, i: i32, j: i32) -> i32 {
        let mut root = self.find_root(i);
        if i != j {
            let root_j = self.find_root(j);
            if root > root_j {
                root = root_j;
            }
            self.set_root(j, root);
        }
        self.set_root(i, root);
        root
    }

    #[inline]
    pub(super) fn action_1(&mut self) {
        self.set_label(0, 0, 0);
    }

    #[inline]
    pub(super) fn action_2(&mut self) {
        let label = self.next_label;
        self.parents[label as usize] = label;
        self.next_label += 1;
        self.set_label(0, 0, label);
    }

    #[inline]
    pub(super) fn action_3(&mut self) {
        let value = self.label(-2, -2);
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_4(&mut self) {
        let value = self.label(-2, 0);
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_5(&mut self) {
        let value = self.label(-2, 2);
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_6(&mut self) {
        let value = self.label(0, -2);
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_7(&mut self) {
        let value = self.union(self.label(-2, -2), self.label(-2, 0));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_8(&mut self) {
        let value = self.union(self.label(-2, -2), self.label(-2, 2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_9(&mut self) {
        let value = self.union(self.label(-2, -2), self.label(0, -2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_10(&mut self) {
        let value = self.union(self.label(-2, 0), self.label(-2, 2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_11(&mut self) {
        let value = self.union(self.label(-2, 0), self.label(0, -2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_12(&mut self) {
        let value = self.union(self.label(-2, 2), self.label(0, -2));
        self.set_label(0, 0, value);
    }

    #[expect(dead_code, reason = "the generated trees never use this action")]
    #[inline]
    pub(super) fn action_13(&mut self) {
        let left = self.union(self.label(-2, -2), self.label(-2, 0));
        let value = self.union(left, self.label(-2, 2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_14(&mut self) {
        let pair = self.union(self.label(-2, -2), self.label(-2, 0));
        let value = self.union(pair, self.label(0, -2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_15(&mut self) {
        let pair = self.union(self.label(-2, -2), self.label(-2, 2));
        let value = self.union(pair, self.label(0, -2));
        self.set_label(0, 0, value);
    }

    #[inline]
    pub(super) fn action_16(&mut self) {
        let pair = self.union(self.label(-2, 0), self.label(-2, 2));
        let value = self.union(pair, self.label(0, -2));
        self.set_label(0, 0, value);
    }
}

/// 同じルートのラベルを同じ番号にまとめ、前景を1から振り直す（`flattenL`）。返す数には背景も含む。
fn flatten(parents: &mut [i32], length: i32) -> i32 {
    let mut next = 1;
    for i in 1..length {
        if parents[i as usize] < i {
            parents[i as usize] = parents[parents[i as usize] as usize];
        } else {
            parents[i as usize] = next;
            next += 1;
        }
    }
    next
}

/// 塊の端の座標・画素数・座標の総和（`CCStatsOp`）。
#[derive(Clone, Copy)]
struct BlockStats {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    area: i32,
    sum_columns: u64,
    sum_rows: u64,
}

impl BlockStats {
    const EMPTY: Self = Self {
        left: i32::MAX,
        top: i32::MAX,
        right: i32::MIN,
        bottom: i32::MIN,
        area: 0,
        sum_columns: 0,
        sum_rows: 0,
    };

    /// 2×2ブロックのうち `mask` で指定された画素を集計する。ビット0から順に左上・右上・左下・右下。
    #[inline]
    fn add_mask(&mut self, row: usize, column: usize, mask: u8) {
        if mask == 0 {
            return;
        }
        if mask == 0b1111 {
            self.add_all(row, column);
            return;
        }
        let row = row as i32;
        let column = column as i32;
        if mask & 0b0001 != 0 {
            self.add_pixel(row, column);
        }
        if mask & 0b0010 != 0 {
            self.add_pixel(row, column + 1);
        }
        if mask & 0b0100 != 0 {
            self.add_pixel(row + 1, column);
        }
        if mask & 0b1000 != 0 {
            self.add_pixel(row + 1, column + 1);
        }
    }

    /// 2×2ブロックの4画素をまとめて集計する。
    #[inline]
    fn add_all(&mut self, row: usize, column: usize) {
        let row = row as i32;
        let column = column as i32;
        self.left = self.left.min(column);
        self.top = self.top.min(row);
        self.right = self.right.max(column + 1);
        self.bottom = self.bottom.max(row + 1);
        self.area += 4;
        self.sum_columns += column as u64 * 4 + 2;
        self.sum_rows += row as u64 * 4 + 2;
    }

    #[inline]
    fn add_pixel(&mut self, row: i32, column: i32) {
        self.left = self.left.min(column);
        self.top = self.top.min(row);
        self.right = self.right.max(column);
        self.bottom = self.bottom.max(row);
        self.area += 1;
        self.sum_columns += column as u64;
        self.sum_rows += row as u64;
    }
}

/// 塊ごとの統計を集め、`finish` で外接矩形と重心に直す（`CCStatsOp`）。
struct StatsOp {
    components: Vec<BlockStats>,
}

impl StatsOp {
    fn new(count: i32) -> Self {
        Self {
            components: vec![BlockStats::EMPTY; count as usize],
        }
    }

    /// 2×2ブロックの有効画素（`present`）を集計する。前景（`foreground`）は確定したラベル、残りは背景に加える。
    #[inline]
    fn add_block(
        &mut self,
        parents: &[i32],
        carrier: i32,
        row: usize,
        column: usize,
        present: u8,
        foreground: u8,
    ) -> i32 {
        let label = if carrier > 0 {
            parents[carrier as usize]
        } else {
            0
        };
        if label > 0 {
            self.components[label as usize].add_mask(row, column, foreground);
            let background = present & !foreground;
            if background != 0 {
                self.components[0].add_mask(row, column, background);
            }
        } else {
            self.components[0].add_mask(row, column, present);
        }
        label
    }

    /// 端の座標から幅と高さを、座標の総和と面積から重心を求める（`CCStatsOp::finish`）。
    fn finish(self) -> (Vec<ComponentStats>, Vec<[f64; 2]>) {
        let mut centroids = vec![[f64::NAN; 2]; self.components.len()];
        let mut stats = Vec::with_capacity(self.components.len());
        for (label, values) in self.components.iter().enumerate() {
            let area = values.area as u32;
            if area > 0 {
                centroids[label] = [
                    values.sum_columns as f64 / f64::from(area),
                    values.sum_rows as f64 / f64::from(area),
                ];
                stats.push(ComponentStats {
                    left: values.left,
                    top: values.top,
                    width: values.right - values.left + 1,
                    height: values.bottom - values.top + 1,
                    area: values.area,
                });
            } else {
                // OpenCVは上の座標を初期値のまま残す。
                stats.push(ComponentStats {
                    left: -1,
                    top: values.top,
                    width: 0,
                    height: 0,
                    area: 0,
                });
            }
        }
        (stats, centroids)
    }
}

/// 2回目の走査。確定したラベルを書き戻し、塊ごとの統計を集計する。
///
/// 最小値・最大値・面積・座標の総和は画素の順序に依存しないので、背景も含めて同じラベルの画素を2×2ブロック内でまとめて集計できる。
/// 行と列をペアに分けて走査し、画素ごとの境界検査を省く。
fn second_scan(
    image: &[u8],
    labels: &mut [i32],
    width: usize,
    height: usize,
    parents: &[i32],
    label_count: i32,
) -> (Vec<ComponentStats>, Vec<[f64; 2]>) {
    let mut stats = StatsOp::new(label_count);
    let even_columns = width & !1;
    let odd_column = width % 2 == 1;

    let mut row = 0;
    while row + 1 < height {
        let start = row * width;
        let (label_pair, _) = labels[start..].split_at_mut(2 * width);
        let (labels_top, labels_bottom) = label_pair.split_at_mut(width);
        let (image_top, image_pair) = image[start..].split_at(width);
        let (image_bottom, _) = image_pair.split_at(width);

        let top_labels = labels_top[..even_columns].as_chunks_mut::<2>().0;
        let bottom_labels = labels_bottom[..even_columns].as_chunks_mut::<2>().0;
        let top_images = image_top[..even_columns].as_chunks::<2>().0;
        let bottom_images = image_bottom[..even_columns].as_chunks::<2>().0;

        for (((top_labels, bottom_labels), (top_image, bottom_image)), column) in top_labels
            .iter_mut()
            .zip(bottom_labels)
            .zip(top_images.iter().zip(bottom_images))
            .zip((0..even_columns).step_by(2))
        {
            let foreground = u8::from(top_image[0] > 0)
                | (u8::from(top_image[1] > 0) << 1)
                | (u8::from(bottom_image[0] > 0) << 2)
                | (u8::from(bottom_image[1] > 0) << 3);
            let label = stats.add_block(parents, top_labels[0], row, column, 0b1111, foreground);
            top_labels[0] = if foreground & 0b0001 != 0 { label } else { 0 };
            top_labels[1] = if foreground & 0b0010 != 0 { label } else { 0 };
            bottom_labels[0] = if foreground & 0b0100 != 0 { label } else { 0 };
            bottom_labels[1] = if foreground & 0b1000 != 0 { label } else { 0 };
        }
        if odd_column {
            let column = even_columns;
            let foreground =
                u8::from(image_top[column] > 0) | (u8::from(image_bottom[column] > 0) << 2);
            let label =
                stats.add_block(parents, labels_top[column], row, column, 0b0101, foreground);
            labels_top[column] = if foreground & 0b0001 != 0 { label } else { 0 };
            labels_bottom[column] = if foreground & 0b0100 != 0 { label } else { 0 };
        }
        row += 2;
    }

    if row < height {
        // 高さが奇数のときの最後の行。
        let start = row * width;
        let labels_row = &mut labels[start..start + width];
        let image_row = &image[start..start + width];
        let label_pairs = labels_row[..even_columns].as_chunks_mut::<2>().0;
        let image_pairs = image_row[..even_columns].as_chunks::<2>().0;
        for (column, (label_pair, image_pair)) in
            label_pairs.iter_mut().zip(image_pairs).enumerate()
        {
            let column = column * 2;
            let foreground = u8::from(image_pair[0] > 0) | (u8::from(image_pair[1] > 0) << 1);
            let label = stats.add_block(parents, label_pair[0], row, column, 0b0011, foreground);
            label_pair[0] = if foreground & 0b0001 != 0 { label } else { 0 };
            label_pair[1] = if foreground & 0b0010 != 0 { label } else { 0 };
        }
        if odd_column {
            let column = even_columns;
            let foreground = u8::from(image_row[column] > 0);
            let label =
                stats.add_block(parents, labels_row[column], row, column, 0b0001, foreground);
            labels_row[column] = if foreground & 0b0001 != 0 { label } else { 0 };
        }
    }

    stats.finish()
}
