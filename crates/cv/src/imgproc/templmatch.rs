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
//! 1チャンネルの8ビットの画像と見本だけを扱う。相関は総和で直に求める。
//! OpenCVはDFTで求めるが、使う所の探索範囲と見本が小さいので、DFTは移植しない（速さは後で測って決める）。
//! 平均と分散の補正と、分母が小さいときやスコアが±1を超えるときの扱いはOpenCVのとおり。

use super::Image8;

/// `matchTemplate` の結果。`scores` は行優先で `width * height` 個。
#[derive(Clone, Debug, PartialEq)]
pub struct MatchScores {
    scores: Vec<f32>,
    width: usize,
    height: usize,
}

impl MatchScores {
    /// 行優先のスコア。左上の窓が `scores[0]`。
    pub fn scores(&self) -> &[f32] {
        &self.scores
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// 左上が `(x, y)` の窓のスコア。
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.scores[y * self.width + x]
    }
}

/// 見本が画像に収まるすべての位置について、`TM_CCOEFF_NORMED` のスコアを返す。
///
/// 画像と見本はどちらも1チャンネル。そうでないか、見本の幅か高さが画像を超えるなら `None`。
pub fn match_template(image: Image8<'_>, template: Image8<'_>) -> Option<MatchScores> {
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

    let count = (template_width * template_height) as f64;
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
        return Some(MatchScores {
            scores: vec![1.0; width * height],
            width,
            height,
        });
    }
    let template_norm = template_sdv2.sqrt() / inv_area.sqrt();

    // 窓の和と2乗和の積分画像（1行は `image_width + 1` 要素）。
    let integral_width = image_width + 1;
    let mut sum = vec![0.0f64; integral_width * (image_height + 1)];
    let mut square = vec![0.0f64; integral_width * (image_height + 1)];
    for y in 0..image_height {
        let mut row_sum = 0.0;
        let mut row_square = 0.0;
        for x in 0..image_width {
            let value = f64::from(source[y * image_width + x]);
            row_sum += value;
            row_square += value * value;
            sum[(y + 1) * integral_width + x + 1] = sum[y * integral_width + x + 1] + row_sum;
            square[(y + 1) * integral_width + x + 1] =
                square[y * integral_width + x + 1] + row_square;
        }
    }

    let window_sum = |integral: &[f64], x: usize, y: usize| {
        let at = |x: usize, y: usize| integral[y * integral_width + x];
        at(x, y) - at(x + template_width, y) - at(x, y + template_height)
            + at(x + template_width, y + template_height)
    };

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
            let mut num = f64::from(correlation as f32);
            let t = window_sum(&sum, x, y);
            let wnd_sum2 = window_sum(&square, x, y);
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
            scores.push(value as f32);
        }
    }
    Some(MatchScores {
        scores,
        width,
        height,
    })
}
