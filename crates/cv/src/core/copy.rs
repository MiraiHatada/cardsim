// OpenCV 4.14.0の `modules/core/src/copy.cpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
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
//                           License Agreement
//                For Open Source Computer Vision Library
//
// Copyright (C) 2000-2008, Intel Corporation, all rights reserved.
// Copyright (C) 2009-2011, Willow Garage Inc., all rights reserved.
// Copyright (C) 2014, Itseez Inc., all rights reserved.
// Copyright (C) 2025, SpaceMIT Inc., all rights reserved.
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
//! 画像のまわりに余白を付ける（OpenCVの `copyMakeBorder`）。
//!
//! 8ビットの1チャンネルと3チャンネルを扱う。余白は0で埋めるか、画像の端の画素を複製する。

use crate::{Image8, Image8Buf};

/// 余白の埋め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    /// `BORDER_CONSTANT`。値は0。
    ConstantZero,
    /// `BORDER_REPLICATE`。端の画素を複製する。
    Replicate,
}

/// 上下左右に余白を付けた画像。出力の寸法やバッファの大きさが上限を超える場合は `None`。
pub fn copy_make_border(
    image: Image8<'_>,
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
    border: Border,
) -> Option<Image8Buf> {
    let width = image.width().checked_add(left)?.checked_add(right)?;
    let height = image.height().checked_add(top)?.checked_add(bottom)?;
    let channels = image.channels_count();
    let values =
        crate::checked_allocation::<u8>(width.checked_mul(height)?.checked_mul(channels)?)?;
    let data = match border {
        Border::ConstantZero => {
            let mut data = vec![0u8; values];
            let source = image.data();
            let source_height = image.height();
            let row_length = image.width() * channels;
            for y in 0..source_height {
                let source_row = y * row_length;
                let target_row = ((top + y) * width + left) * channels;
                data[target_row..target_row + row_length]
                    .copy_from_slice(&source[source_row..source_row + row_length]);
            }
            data
        }
        Border::Replicate => copy_replicate(image, top, bottom, left, right, width, values),
    };
    Image8Buf::from_vec(data, width, height, image.channels())
}

/// 端の画素を複製して余白を付ける。全画素を書き込んでから `Vec` の長さを設定する。
#[expect(
    unsafe_code,
    reason = "確保したままの領域に、下のループがすべての画素を書く"
)]
fn copy_replicate(
    image: Image8<'_>,
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
    width: usize,
    values: usize,
) -> Vec<u8> {
    let channels = image.channels_count();
    let source = image.data();
    let source_width = image.width();
    let source_height = image.height();
    let row_length = source_width * channels;
    let stride = width * channels;
    let mut data: Vec<u8> = Vec::with_capacity(values);
    // SAFETY: 確保した `values` バイトのうち、先に元画像の行と左右の余白を書き、次にその両端の行を上下の余白に複製する。
    // すべての書き込みが確保した領域に収まり、全画素を初期化してから長さを設定する。
    unsafe {
        let target = data.as_mut_ptr();
        let source_pointer = source.as_ptr();
        for y in 0..source_height {
            let source_row = source_pointer.add(y * row_length);
            let row_start = target.add((top + y) * stride);
            std::ptr::copy_nonoverlapping(source_row, row_start.add(left * channels), row_length);
            if channels == 1 {
                std::ptr::write_bytes(row_start, *source_row, left);
                std::ptr::write_bytes(
                    row_start.add(left + source_width),
                    *source_row.add(row_length - 1),
                    right,
                );
            } else {
                repeat_pixel(row_start, source_row, left, channels);
                let last_pixel = source_row.add(row_length - channels);
                repeat_pixel(
                    row_start.add((left + source_width) * channels),
                    last_pixel,
                    right,
                    channels,
                );
            }
        }
        // 上下の余白は、端の画素を複製した行を丸ごと写す。
        let first_row = target.add(top * stride);
        for y in 0..top {
            std::ptr::copy_nonoverlapping(first_row, target.add(y * stride), stride);
        }
        let last_row = target.add((top + source_height - 1) * stride);
        for y in 0..bottom {
            std::ptr::copy_nonoverlapping(
                last_row,
                target.add((top + source_height + y) * stride),
                stride,
            );
        }
        data.set_len(values);
    }
    data
}

/// `BORDER_REFLECT_101`（`gfedcb|abcdefgh|gfedcba`）で画像外の添字を画像内へ折り返す。
pub(crate) fn reflect101(index: isize, length: usize) -> usize {
    if length <= 1 {
        return 0;
    }
    let length = length as isize;
    let period = 2 * (length - 1);
    let mut index = index % period;
    if index < 0 {
        index += period;
    }
    if index >= length {
        index = period - index;
    }
    index as usize
}

/// 同じ値で `count` 画素を埋める。初期化済みの範囲を最大2倍ずつ広げてコピー回数を抑える。
#[expect(unsafe_code, reason = "確保したままの領域へ、生のポインタで画素を書く")]
unsafe fn repeat_pixel(target: *mut u8, pixel: *const u8, count: usize, channels: usize) {
    if count == 0 {
        return;
    }
    // SAFETY: 呼び出し側は `target` に `count * channels` バイトを書けることと、`pixel` が重ならない読み取り可能な画素を指すことを保証する。
    unsafe {
        std::ptr::copy_nonoverlapping(pixel, target, channels);
        let mut filled = 1;
        while filled < count {
            let copy = (count - filled).min(filled);
            // SAFETY: `target` の先頭 `filled` 画素は初期化済みで、その範囲と次の範囲は重ならない。
            std::ptr::copy_nonoverlapping(target, target.add(filled * channels), copy * channels);
            filled += copy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reflected_index_stays_inside() {
        assert_eq!(reflect101(-1, 5), 1);
        assert_eq!(reflect101(-2, 5), 2);
        assert_eq!(reflect101(5, 5), 3);
        assert_eq!(reflect101(6, 5), 2);
    }
}
