// OpenCV 4.14.0の `modules/imgproc/src/shapedescr.cpp` をRustへ移し、変更を加えたもの。
// 移したのは `cv::contourArea`・`cv::minEnclosingCircle`・`findMinEnclosingCircle`・
// `findSecondPoint`・`findThirdPoint`・`findCircle3pts` と、使う `cv::RNG` の `next`・`uniform(int, int)`
// （`modules/core/include/opencv2/core/operations.hpp`）。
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
//! 整数座標の輪郭の面積と最小外接円（OpenCVの `contourArea`・`minEnclosingCircle`）。
//!
//! 外接円はWelzlの方法で求める。11点以上なら入力から決まる種で `cv::RNG` と同じように点を並べ替える。

use crate::Point;

/// 円の半径に加える余裕。3点が一直線上にあるかの判定にも使う（OpenCVの `EPS`）。
const EPS: f32 = 1.0e-4;

/// 外接円の中心と半径。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: [f32; 2],
    pub radius: f32,
}

/// 輪郭の符号なし面積（OpenCVの `contourArea` の `oriented = false`）。
///
/// 点がなければ0。座標を `f32` に変換し、靴紐の公式の積と和は `f64` で計算する。
pub fn contour_area(points: &[Point]) -> f64 {
    let count = points.len();
    if count == 0 {
        return 0.0;
    }
    let coordinate = |point: Point| [point.x as f32, point.y as f32];
    let mut previous = coordinate(points[count - 1]);
    let mut area = 0.0f64;
    for &point in points {
        let current = coordinate(point);
        area += f64::from(previous[0]) * f64::from(current[1])
            - f64::from(previous[1]) * f64::from(current[0]);
        previous = current;
    }
    area *= 0.5;
    area.abs()
}

/// 点をすべて囲む最小の円（OpenCVの `minEnclosingCircle` の `CV_32S` の経路）。
///
/// 点がなければ中心は `[0, 0]` で半径は0。1点なら中心はその点で半径は `EPS`。
pub fn min_enclosing_circle(points: &[Point]) -> Circle {
    match points.len() {
        0 => Circle {
            center: [0.0, 0.0],
            radius: 0.0,
        },
        1 => Circle {
            center: [points[0].x as f32, points[0].y as f32],
            radius: EPS,
        },
        _ => find_min_enclosing_circle(points),
    }
}

/// Welzlの方法（`findMinEnclosingCircle`）。11点以上なら処理順による遅さを避けるため、先に並べ替える。
fn find_min_enclosing_circle(points: &[Point]) -> Circle {
    let mut pts = points.to_vec();
    let count = pts.len();
    if count > 10 {
        let first = pts[0];
        let last = pts[count - 1];
        let x0 = (first.x as f32).to_bits();
        let y0 = (first.y as f32).to_bits();
        let xn = (last.x as f32).to_bits();
        let yn = (last.y as f32).to_bits();
        let seed = (count as u32) ^ x0 ^ (y0 << 8) ^ (xn << 16) ^ (yn << 24);
        let mut rng = Rng::new(u64::from(seed));
        for i in 1..count {
            let j = rng.uniform(0, i as i32 + 1);
            pts.swap(i, j as usize);
        }
    }
    let first = pts[0];
    let second = pts[1];
    let mut center = [
        ((i64::from(first.x) + i64::from(second.x)) as f32) / 2.0,
        ((i64::from(first.y) + i64::from(second.y)) as f32) / 2.0,
    ];
    let mut radius = norm(
        (i64::from(first.x) - i64::from(second.x)) as f32,
        (i64::from(first.y) - i64::from(second.y)) as f32,
    ) / 2.0
        + EPS;
    for (i, point) in pts.iter().enumerate().skip(2) {
        let dx = point.x as f32 - center[0];
        let dy = point.y as f32 - center[1];
        if norm(dx, dy) < radius {
            continue;
        }
        (center, radius) = find_second_point(&pts, i);
    }
    Circle { center, radius }
}

/// 最初の点と点 `i` を直径の両端とする円から始め、先行する点も含む円を求める（`findSecondPoint`）。
fn find_second_point(points: &[Point], i: usize) -> ([f32; 2], f32) {
    let mut center = [
        ((i64::from(points[0].x) + i64::from(points[i].x)) as f32) / 2.0,
        ((i64::from(points[0].y) + i64::from(points[i].y)) as f32) / 2.0,
    ];
    let dx = (i64::from(points[0].x) - i64::from(points[i].x)) as f32;
    let dy = (i64::from(points[0].y) - i64::from(points[i].y)) as f32;
    let mut radius = norm(dx, dy) / 2.0 + EPS;
    for j in 1..i {
        let dx = center[0] - points[j].x as f32;
        let dy = center[1] - points[j].y as f32;
        if norm_f64(dx, dy) < f64::from(radius) {
            continue;
        }
        (center, radius) = find_third_point(points, i, j);
    }
    (center, radius)
}

/// 点 `i` と点 `j` で円を作り、収まらない先行点があれば3点から円を求め直す（`findThirdPoint`）。
fn find_third_point(points: &[Point], i: usize, j: usize) -> ([f32; 2], f32) {
    let mut center = [
        ((i64::from(points[j].x) + i64::from(points[i].x)) as f32) / 2.0,
        ((i64::from(points[j].y) + i64::from(points[i].y)) as f32) / 2.0,
    ];
    let dx = (i64::from(points[j].x) - i64::from(points[i].x)) as f32;
    let dy = (i64::from(points[j].y) - i64::from(points[i].y)) as f32;
    let mut radius = norm(dx, dy) / 2.0 + EPS;
    for k in 0..j {
        let dx = center[0] - points[k].x as f32;
        let dy = center[1] - points[k].y as f32;
        if norm_f64(dx, dy) < f64::from(radius) {
            continue;
        }
        (center, radius) = find_circle_3pts([points[i], points[j], points[k]], center, radius);
    }
    (center, radius)
}

/// 3点を通る円（`findCircle3pts`）。3点が一直線上なら受け取った中心と半径を返す。
#[expect(
    clippy::manual_midpoint,
    reason = "OpenCV adds the two coordinates and halves the sum; midpoint rounds differently"
)]
fn find_circle_3pts(points: [Point; 3], mut center: [f32; 2], radius: f32) -> ([f32; 2], f32) {
    let mut radius = radius;
    let first = [points[0].x as f32, points[0].y as f32];
    let second = [points[1].x as f32, points[1].y as f32];
    let third = [points[2].x as f32, points[2].y as f32];
    let v1 = [second[0] - first[0], second[1] - first[1]];
    let v2 = [third[0] - first[0], third[1] - first[1]];
    let mid1 = [(first[0] + second[0]) / 2.0, (first[1] + second[1]) / 2.0];
    let c1 = mid1[0] * v1[0] + mid1[1] * v1[1];
    let mid2 = [(first[0] + third[0]) / 2.0, (first[1] + third[1]) / 2.0];
    let c2 = mid2[0] * v2[0] + mid2[1] * v2[1];
    let det = v1[0] * v2[1] - v1[1] * v2[0];
    if det.abs() <= EPS {
        return (center, radius);
    }
    let cx = (c1 * v2[1] - c2 * v1[1]) / det;
    let cy = (v1[0] * c2 - v2[0] * c1) / det;
    center = [cx, cy];
    let dx = cx - first[0];
    let dy = cy - first[1];
    radius = (dx * dx + dy * dy).sqrt() + EPS;
    (center, radius)
}

/// `norm(Point2f)` を `f32` に落としたもの。外側の走査と半径の作り方が使う。
fn norm(dx: f32, dy: f32) -> f32 {
    norm_f64(dx, dy) as f32
}

/// `norm(Point2f)`。`f64` で二乗を足してから平方根を取る。内側の2段はこの値を丸めずに半径と比べる。
fn norm_f64(dx: f32, dy: f32) -> f64 {
    let x = f64::from(dx);
    let y = f64::from(dy);
    (x * x + y * y).sqrt()
}

/// `cv::RNG` の `next` と `uniform(int, int)`。
struct Rng {
    state: u64,
}

impl Rng {
    /// `cv::RNG` のコンストラクタ。0は `0xffffffff` にする。
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0xffff_ffff } else { seed },
        }
    }

    /// 次の32ビット（`cv::RNG::next`）。
    fn next(&mut self) -> u32 {
        self.state = u64::from(self.state as u32)
            .wrapping_mul(4164903690)
            .wrapping_add(self.state >> 32);
        self.state as u32
    }

    /// `[a, b)` の整数（`cv::RNG::uniform(int, int)`）。
    fn uniform(&mut self, a: i32, b: i32) -> i32 {
        if a == b {
            return a;
        }
        (self.next() % (b - a) as u32).wrapping_add(a as u32) as i32
    }
}
