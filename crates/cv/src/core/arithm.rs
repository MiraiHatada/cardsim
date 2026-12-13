// OpenCV 4.14.0の `modules/core/src/arithm.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
// Copyright (C) 2009-2011, Willow Garage Inc., all rights reserved.
// Copyright (C) 2014-2015, Itseez Inc., all rights reserved.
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
//! 画素ごとの演算（OpenCVの `absdiff` と `inRange`）。
//!
//! どちらも8ビットの画素だけを扱う。形の合わない入力は `None`。

use crate::imgproc::{Channels, Image8, Image8Buf};

/// 2つの画像の差の絶対値（`absdiff`）。2つの形が違えば `None`。
pub fn absdiff(left: Image8<'_>, right: Image8<'_>) -> Option<Image8Buf> {
    if left.width() != right.width()
        || left.height() != right.height()
        || left.channels() != right.channels()
    {
        return None;
    }
    let data = left
        .data()
        .iter()
        .zip(right.data())
        .map(|(&a, &b)| a.abs_diff(b))
        .collect();
    Image8Buf::from_vec(data, left.width(), left.height(), left.channels())
}

/// すべてのチャンネルの値が下限と上限の間（両端を含む）にある画素を255、ほかを0にする（`inRange`）。
///
/// 入力は3チャンネル、出力は1チャンネル。入力が3チャンネルでなければ `None`。
pub fn in_range(image: Image8<'_>, lower: [u8; 3], upper: [u8; 3]) -> Option<Image8Buf> {
    if image.channels() != Channels::Three {
        return None;
    }
    let data = image
        .data()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|pixel| {
            let inside = (0..3).all(|channel| {
                lower[channel] <= pixel[channel] && pixel[channel] <= upper[channel]
            });
            if inside { 255 } else { 0 }
        })
        .collect();
    Image8Buf::from_vec(data, image.width(), image.height(), Channels::One)
}
