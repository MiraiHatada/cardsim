// OpenCV 4.14.0の `modules/calib3d/src/ptsetreg.cpp` をRustへ移し、変更を加えたもの。
// OpenCVの部分の条件は Apache-2.0（下の古いヘッダーの条件ではない）。
// 元のヘッダーの表示：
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
//                          License Agreement
//                For Open Source Computer Vision Library
//
// Copyright (C) 2000-2008, Intel Corporation, all rights reserved.
// Copyright (C) 2009, Willow Garage Inc., all rights reserved.
// Copyright (C) 2013, OpenCV Foundation, all rights reserved.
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
//! 相似変換（拡大・回転・平行移動）をRANSACで当てはめ、インライアの数を返す。
//!
//! OpenCV 4.14.0の `estimateAffinePartial2D`（`modules/calib3d/src/ptsetreg.cpp`）のモデル・再投影の閾値・打ち切りの考え方に合わせた。
//! モデルは2点から解く。

/// RANSACの設定。既定はOpenCVの `estimateAffinePartial2D` と同じ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineConfig {
    /// 再投影の誤差の閾値（画素）。
    pub reproj_threshold: f64,
    /// 試すモデルの数の上限。
    pub max_iters: usize,
    /// これだけの確信が得られたら止める。
    pub confidence: f64,
}

impl Default for AffineConfig {
    fn default() -> Self {
        Self {
            reproj_threshold: 4.0,
            max_iters: 2000,
            confidence: 0.995,
        }
    }
}

/// 当てはめた相似変換。`from` の点を `to` の点へ写す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimilarityTransform {
    /// 拡大率。
    pub scale: f64,
    /// 回転（度、反時計回りが正）。
    pub rotation_degrees: f64,
    /// 平行移動のx。
    pub tx: f64,
    /// 平行移動のy。
    pub ty: f64,
}

impl SimilarityTransform {
    /// 点を写す。
    pub fn apply(&self, point: [f32; 2]) -> [f32; 2] {
        let radians = self.rotation_degrees.to_radians();
        let (sin, cos) = radians.sin_cos();
        let x = f64::from(point[0]);
        let y = f64::from(point[1]);
        [
            (self.scale * (cos * x - sin * y) + self.tx) as f32,
            (self.scale * (sin * x + cos * y) + self.ty) as f32,
        ]
    }
}

/// `x' = a*x - b*y + tx`, `y' = b*x + a*y + ty` の相似変換。
#[derive(Clone, Copy, Debug)]
struct Similarity {
    a: f64,
    b: f64,
    tx: f64,
    ty: f64,
}

impl Similarity {
    /// 2組の対応から解く。2点が同じ位置なら `None`。
    fn from_two(from: [[f32; 2]; 2], to: [[f32; 2]; 2]) -> Option<Self> {
        let x1 = f64::from(from[0][0]);
        let y1 = f64::from(from[0][1]);
        let x2 = f64::from(from[1][0]);
        let y2 = f64::from(from[1][1]);
        let u1 = f64::from(to[0][0]);
        let v1 = f64::from(to[0][1]);
        let u2 = f64::from(to[1][0]);
        let v2 = f64::from(to[1][1]);
        let dx = x1 - x2;
        let dy = y1 - y2;
        let denominator = dx * dx + dy * dy;
        if denominator < 1.0e-12 {
            return None;
        }
        let du = u1 - u2;
        let dv = v1 - v2;
        let a = (du * dx + dv * dy) / denominator;
        let b = (dv * dx - du * dy) / denominator;
        let tx = u1 - a * x1 + b * y1;
        let ty = v1 - b * x1 - a * y1;
        Some(Self { a, b, tx, ty })
    }

    /// 点 `from` を写した点と `to` の2乗誤差。
    fn squared_error(&self, from: [f32; 2], to: [f32; 2]) -> f64 {
        let x = f64::from(from[0]);
        let y = f64::from(from[1]);
        let dx = self.a * x - self.b * y + self.tx - f64::from(to[0]);
        let dy = self.b * x + self.a * y + self.ty - f64::from(to[1]);
        dx * dx + dy * dy
    }

    fn to_transform(&self) -> SimilarityTransform {
        SimilarityTransform {
            scale: self.a.hypot(self.b),
            rotation_degrees: self.b.atan2(self.a).to_degrees(),
            tx: self.tx,
            ty: self.ty,
        }
    }
}

/// 対応点から相似変換をRANSACで当てはめ、変換とインライアの数を返す。
///
/// 点が2組未満、または2つの長さが違えば `None`。
/// 閾値は `config.reproj_threshold` で、誤差がその2乗以下ならインライア（OpenCVの `findInliers` と同じ）。
pub fn estimate_affine_partial(
    from: &[[f32; 2]],
    to: &[[f32; 2]],
    config: AffineConfig,
) -> Option<(SimilarityTransform, usize)> {
    let count = from.len();
    if count < 2 || count != to.len() {
        return None;
    }
    if count == 2 {
        let model = Similarity::from_two([from[0], from[1]], [to[0], to[1]])?;
        return Some((model.to_transform(), 2));
    }
    let threshold = config.reproj_threshold * config.reproj_threshold;
    let mut rng = SplitMix64::new(0x5eed_5eed_5eed_5eed);
    let mut best_count = 0usize;
    let mut best_model = None;
    let mut iterations = config.max_iters.max(1);
    let mut iteration = 0usize;
    while iteration < iterations {
        let first = (rng.next_u64() % count as u64) as usize;
        let second = loop {
            let candidate = (rng.next_u64() % count as u64) as usize;
            if candidate != first {
                break candidate;
            }
        };
        if let Some(model) =
            Similarity::from_two([from[first], from[second]], [to[first], to[second]])
        {
            let inliers = count_inliers(&model, from, to, threshold, best_count);
            // 2点以上で、これまでの最良より多いモデルを覚える。
            if inliers > best_count.max(1) {
                best_count = inliers;
                best_model = Some(model);
                let inlier_ratio = inliers as f64 / count as f64;
                let denominator = 1.0 - inlier_ratio * inlier_ratio;
                if denominator <= 0.0 {
                    iterations = 1;
                } else {
                    let needed = (1.0 - config.confidence).ln() / denominator.ln();
                    iterations = iterations.min(needed.max(1.0) as usize);
                }
            }
        }
        iteration += 1;
    }
    best_model.map(|model| (model.to_transform(), best_count))
}

/// モデルのインライアの数を数える。`best` を超えられないと分かった時点で止める。
fn count_inliers(
    model: &Similarity,
    from: &[[f32; 2]],
    to: &[[f32; 2]],
    threshold: f64,
    best: usize,
) -> usize {
    let mut count = 0usize;
    let mut remaining = from.len();
    for (source, target) in from.iter().zip(to) {
        remaining -= 1;
        if model.squared_error(*source, *target) <= threshold {
            count += 1;
        }
        // 続く点がすべてインライアでも `best` を超えないなら、数え終わる意味がない。
        if count + remaining <= best {
            break;
        }
    }
    count
}

/// 対応点から相似変換をRANSACで当てはめ、インライアの数だけを返す。
pub fn affine_partial_inliers(from: &[[f32; 2]], to: &[[f32; 2]], config: AffineConfig) -> usize {
    estimate_affine_partial(from, to, config).map_or(0, |(_, inliers)| inliers)
}

/// 固定の種の乱数（SplitMix64）。結果を決定的にするためだけに使う。
struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 既知の相似変換（1.2倍・30度・(+17, -9)）で写した点を作る。
    fn similarity(from: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let (angle, scale) = (30.0f64.to_radians(), 1.2f64);
        let (cos, sin) = (angle.cos() * scale, angle.sin() * scale);
        from.iter()
            .map(|p| {
                let (x, y) = (f64::from(p[0]), f64::from(p[1]));
                [
                    (cos * x - sin * y + 17.0) as f32,
                    (sin * x + cos * y - 9.0) as f32,
                ]
            })
            .collect()
    }

    fn points(count: usize) -> Vec<[f32; 2]> {
        (0..count)
            .map(|i| {
                let x = (i * 37 % 211) as f32;
                let y = (i * 53 % 197) as f32;
                [x, y]
            })
            .collect()
    }

    #[test]
    fn a_known_similarity_is_recovered() {
        let from = points(40);
        let mut to = similarity(&from);
        // 8点を外れ値にする。
        for i in 0..8 {
            to[i * 3] = [to[i * 3][0] + 80.0, to[i * 3][1] - 65.0];
        }
        let inliers = affine_partial_inliers(&from, &to, AffineConfig::default());
        assert_eq!(inliers, 32);
    }

    #[test]
    fn unrelated_points_have_few_inliers() {
        let from = points(40);
        let mut to = points(40);
        to.reverse();
        let inliers = affine_partial_inliers(&from, &to, AffineConfig::default());
        assert!(inliers < 20, "{inliers}");
    }

    #[test]
    fn fewer_than_two_points_have_no_model() {
        assert_eq!(affine_partial_inliers(&[], &[], AffineConfig::default()), 0);
        assert_eq!(
            affine_partial_inliers(&[[1.0, 2.0]], &[[3.0, 4.0]], AffineConfig::default()),
            0
        );
    }

    #[test]
    fn the_same_input_gives_the_same_count() {
        let from = points(300);
        let mut to = similarity(&from);
        for i in 0..70 {
            to[i * 4] = [to[i * 4][0] - 40.0, to[i * 4][1] + 30.0];
        }
        let config = AffineConfig::default();
        assert_eq!(
            affine_partial_inliers(&from, &to, config),
            affine_partial_inliers(&from, &to, config)
        );
    }
}
