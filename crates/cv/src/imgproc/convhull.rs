// OpenCV 4.14.0の `modules/imgproc/src/convhull.cpp` をRustへ移し、変更を加えたもの。
// 移したのは `cv::convexHull`（`CV_32S`・`clockwise = false`・点を返す経路）・`Sklansky_`・
// `CHullCmpPoints`。凸包の座標を返すだけで、元の点の添字は返さない。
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
//M*/
//! 凸包（OpenCVの `convexHull` の `clockwise = false`）。
//!
//! 整数座標の点から凸包の頂点をOpenCVと同じ順序で返す。点がなければ空の `Vec` を返す。

use crate::Point;
use std::cmp::Ordering;

/// 凸包の頂点を返す（OpenCVの `convexHull` の `CV_32S`・`returnPoints = true`・`clockwise = false`）。
pub fn convex_hull(points: &[Point]) -> Vec<Point> {
    let total = points.len();
    if total == 0 {
        return Vec::new();
    }
    // x座標、y座標、入力での添字を順に比較して整列する（`CHullCmpPoints`）。
    let mut order: Vec<usize> = (0..total).collect();
    order.sort_by(|&left, &right| compare(points[left], points[right], left, right));
    let mut min_y = 0usize;
    let mut max_y = 0usize;
    for i in 1..total {
        let y = points[order[i]].y;
        if points[order[min_y]].y > y {
            min_y = i;
        }
        if points[order[max_y]].y < y {
            max_y = i;
        }
    }
    let mut stack = vec![0isize; total + 2];
    let mut hull: Vec<usize> = Vec::new();
    if points[order[0]] == points[order[total - 1]] {
        hull.push(0);
    } else {
        // 凸包の上半分。
        let tl_count = sklansky(points, &order, 0, max_y as isize, &mut stack, -1, 1);
        let tr_count = sklansky(
            points,
            &order,
            total as isize - 1,
            max_y as isize,
            &mut stack[tl_count..],
            -1,
            -1,
        );
        // `clockwise = false` なので左右を入れ替える。
        let (first, first_count, second, second_count) = (tl_count, tr_count, 0usize, tl_count);
        for i in 0..first_count - 1 {
            hull.push(stack[first + i] as usize);
        }
        for i in (1..second_count).rev() {
            hull.push(stack[second + i] as usize);
        }
        let stop = if second_count > 2 {
            Some(stack[second + 1] as usize)
        } else if first_count > 2 {
            Some(stack[first + first_count - 2] as usize)
        } else {
            None
        };

        // 凸包の下半分。左側は `stack` の先頭、右側は添字 `bl_count` から。
        // 左側の頂点数を切り詰めても右側の開始位置は変えない。
        let bl_count = sklansky(points, &order, 0, min_y as isize, &mut stack, 1, -1);
        let br_stack = bl_count;
        let br_count = sklansky(
            points,
            &order,
            total as isize - 1,
            min_y as isize,
            &mut stack[br_stack..],
            1,
            1,
        );
        let (mut bl_count, mut br_count) = (bl_count, br_count);
        if let Some(stop) = stop {
            let check = if bl_count > 2 {
                Some(stack[1])
            } else if bl_count + br_count > 2 {
                Some(stack[br_stack + 2 - bl_count])
            } else {
                None
            };
            if check == Some(stop as isize)
                || check.is_some_and(|index| points[order[index as usize]] == points[order[stop]])
            {
                // すべての点が一直線上にあるときは、下の半分は上の半分の鏡写し。
                bl_count = bl_count.min(2);
                br_count = br_count.min(2);
            }
        }
        for i in 0..bl_count - 1 {
            hull.push(stack[i] as usize);
        }
        for i in (1..br_count).rev() {
            hull.push(stack[br_stack + i] as usize);
        }
        for index in &mut hull {
            *index = order[*index];
        }

        // 入力での添字が昇順か降順になるよう、可能なら凸包の先頭をずらす。
        let count = hull.len();
        if count >= 3 {
            let mut minimum = 0usize;
            let mut maximum = 0usize;
            let mut ascending = 0i64;
            for i in 1..count {
                let index = hull[i];
                ascending += i64::from(hull[i - 1] < index);
                if ascending > 1 && ascending <= i as i64 - 2 {
                    break;
                }
                if index < hull[minimum] {
                    minimum = i;
                }
                if index > hull[maximum] {
                    maximum = i;
                }
            }
            let distance = maximum.abs_diff(minimum);
            if (distance == 1 || distance == count - 1)
                && (ascending <= 1 || ascending >= count as i64 - 2)
            {
                let up = (maximum + 1) % count == minimum;
                let start = if up { minimum } else { maximum };
                if start > 0 {
                    let mut j = start;
                    let mut i = 0usize;
                    let mut shifted = Vec::with_capacity(count);
                    while i < count {
                        let current = hull[j];
                        shifted.push(current);
                        let next_j = if j + 1 < count { j + 1 } else { 0 };
                        let next = hull[next_j];
                        if i < count - 1 && (up != (current < next)) {
                            break;
                        }
                        j = next_j;
                        i += 1;
                    }
                    if i == count {
                        hull = shifted;
                    }
                }
            }
        }
    }
    hull.into_iter().map(|index| points[index]).collect()
}

/// x座標、y座標、入力での添字を順に比較する（`CHullCmpPoints`）。
fn compare(left: Point, right: Point, left_index: usize, right_index: usize) -> Ordering {
    left.x
        .cmp(&right.x)
        .then_with(|| left.y.cmp(&right.y))
        .then_with(|| left_index.cmp(&right_index))
}

/// Sklanskyの方法で凸包の片側を求め、`stack` に書き込んだ頂点の数を返す（`Sklansky_`）。
fn sklansky(
    points: &[Point],
    order: &[usize],
    start: isize,
    end: isize,
    stack: &mut [isize],
    nsign: i64,
    sign2: i64,
) -> usize {
    let increment = if end > start { 1 } else { -1 };
    let mut previous = start;
    let mut current = previous + increment;
    let mut next = current + increment;
    let mut size = 3usize;
    if start == end || points[order[start as usize]] == points[order[end as usize]] {
        stack[0] = start;
        return 1;
    }
    stack[0] = previous;
    stack[1] = current;
    stack[2] = next;
    let after = end + increment;
    while next != after {
        let current_y = i64::from(points[order[current as usize]].y);
        let next_y = i64::from(points[order[next as usize]].y);
        let by = next_y - current_y;
        if sign(by) != nsign {
            let a = [
                i64::from(points[order[current as usize]].x)
                    - i64::from(points[order[previous as usize]].x),
                current_y - i64::from(points[order[previous as usize]].y),
            ];
            let b = [
                i64::from(points[order[next as usize]].x)
                    - i64::from(points[order[current as usize]].x),
                by,
            ];
            let convexity =
                i128::from(a[1]) * i128::from(b[0]) - i128::from(a[0]) * i128::from(b[1]);
            if sign128(convexity) == i128::from(sign2) && (a[0] != 0 || a[1] != 0) {
                previous = current;
                current = next;
                next += increment;
                stack[size] = next;
                size += 1;
            } else if previous == start {
                current = next;
                stack[1] = current;
                next += increment;
                stack[2] = next;
            } else {
                stack[size - 2] = next;
                current = previous;
                previous = stack[size - 4];
                size -= 1;
            }
        } else {
            next += increment;
            stack[size - 1] = next;
        }
    }
    size - 1
}

/// `CV_SIGN`。
fn sign(value: i64) -> i64 {
    match value.cmp(&0) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

fn sign128(value: i128) -> i128 {
    match value.cmp(&0) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}
