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
//! モデルは2点から解く。OpenCVがインライアの全部で行う最後の微調整（`refineIters`）は移していない。

use crate::splitmix::SplitMix64;

/// RANSACの設定。既定はOpenCVの `estimateAffinePartial2D` と同じ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineConfig {
    /// 再投影の誤差の閾値（画素）。
    pub reproj_threshold: f64,
    /// 試すモデルの数の上限。
    pub max_iters: usize,
    /// これだけの確信が得られたら止める。
    pub confidence: f64,
    /// 乱数の種。どの値でもよい。同じ種と入力からは同じ答えを返す。
    pub seed: u64,
}

impl Default for AffineConfig {
    fn default() -> Self {
        Self {
            reproj_threshold: 3.0,
            max_iters: 2000,
            confidence: 0.99,
            seed: 0x5eed_5eed_5eed_5eed,
        }
    }
}

/// RANSACで求めた相似変換とインライア数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AffineEstimate {
    /// 当てはめた相似変換。
    pub transform: SimilarityTransform,
    /// インライアの数。
    pub inliers: usize,
}

/// 当てはめた相似変換。`from` の点を `to` の点へ写す。
///
/// 係数 `a`・`b` と平行移動 `tx`・`ty` で `x' = a*x - b*y + tx`、`y' = b*x + a*y + ty` を表す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimilarityTransform {
    a: f64,
    b: f64,
    tx: f64,
    ty: f64,
}

impl SimilarityTransform {
    /// `warp_affine` が受ける2行3列の並び（`[a, -b, tx, b, a, ty]`）。入力から出力への写像。
    pub fn matrix(&self) -> [f64; 6] {
        [self.a, -self.b, self.tx, self.b, self.a, self.ty]
    }

    /// 拡大・縮小の倍率。
    pub fn scale(&self) -> f64 {
        self.a.hypot(self.b)
    }

    /// 回転角（度）。y軸が上向きの座標系では反時計回りが正。
    pub fn rotation_degrees(&self) -> f64 {
        self.b.atan2(self.a).to_degrees()
    }

    /// 点を写す。
    pub fn apply(&self, point: [f32; 2]) -> [f32; 2] {
        let x = f64::from(point[0]);
        let y = f64::from(point[1]);
        [
            (self.a * x - self.b * y + self.tx) as f32,
            (self.b * x + self.a * y + self.ty) as f32,
        ]
    }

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

    /// 倍率が0でないか。倍率0ではすべての点が同じ位置に写るため逆変換できない。
    fn has_scale(&self) -> bool {
        self.a != 0.0 || self.b != 0.0
    }
}

/// 対応点から相似変換をRANSACで当てはめ、変換とインライアの数を返す。
///
/// 対応点が2組未満、入力と出力の点数が異なる、または有限でない座標を含む場合は `None`。
/// `reproj_threshold` は有限かつ0以上、`confidence` は0より大きく1未満でなければならない。
/// 設定が無効な場合、モデルが見つからない場合、選んだモデルの倍率が0の場合も `None`。
/// 閾値は `config.reproj_threshold` で、誤差がその2乗以下ならインライア（OpenCVの `findInliers` と同じ）。
pub fn estimate_affine_partial(
    from: &[[f32; 2]],
    to: &[[f32; 2]],
    config: AffineConfig,
) -> Option<AffineEstimate> {
    let count = from.len();
    if count < 2
        || count != to.len()
        || !from
            .iter()
            .chain(to)
            .all(|point| point.iter().all(|value| value.is_finite()))
        || !config.reproj_threshold.is_finite()
        || config.reproj_threshold < 0.0
        || !(config.confidence > 0.0 && config.confidence < 1.0)
    {
        return None;
    }
    if count == 2 {
        let model = SimilarityTransform::from_two([from[0], from[1]], [to[0], to[1]])?;
        if !model.has_scale() {
            return None;
        }
        return Some(AffineEstimate {
            transform: model,
            inliers: 2,
        });
    }
    let threshold = config.reproj_threshold * config.reproj_threshold;
    let mut rng = SplitMix64::new(config.seed);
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
            SimilarityTransform::from_two([from[first], from[second]], [to[first], to[second]])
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
    let model = best_model?;
    if !model.has_scale() {
        return None;
    }
    Some(AffineEstimate {
        transform: model,
        inliers: best_count,
    })
}

/// モデルのインライアの数を数える。`best` を超えられないと分かった時点で止める。
fn count_inliers(
    model: &SimilarityTransform,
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
        let found = estimate_affine_partial(&from, &to, AffineConfig::default()).expect("a model");
        assert_eq!(found.inliers, 32);
    }

    #[test]
    fn unrelated_points_have_few_inliers() {
        let from = points(40);
        let mut to = points(40);
        to.reverse();
        let inliers = estimate_affine_partial(&from, &to, AffineConfig::default())
            .map_or(0, |found| found.inliers);
        assert!(inliers < 20, "{inliers}");
    }

    #[test]
    fn fewer_than_two_points_have_no_model() {
        assert!(estimate_affine_partial(&[], &[], AffineConfig::default()).is_none());
        assert!(
            estimate_affine_partial(&[[1.0, 2.0]], &[[3.0, 4.0]], AffineConfig::default())
                .is_none()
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
            estimate_affine_partial(&from, &to, config),
            estimate_affine_partial(&from, &to, config)
        );
    }
}
