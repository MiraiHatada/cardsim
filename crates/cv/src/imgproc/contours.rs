// OpenCV 4.14.0の `modules/imgproc/src/contours_new.cpp`・`contours_common.cpp`・`contours_common.hpp` を
// Rustへ移し、変更を加えたもの。移したのは `cv::findContours` の `RETR_EXTERNAL`・
// `CHAIN_APPROX_SIMPLE`・`offset` 0の経路（前処理の `copyMakeBorder`・`threshold` を含む）と、
// `ContourScanner_` の `create`・`findNext`・`contourScan`・`findNextX`・`icvFetchContourEx`。
// `hierarchy` と `RETR_LIST` の速い経路、`LINK_RUNS`、TC89は移していない。
// OpenCVの部分の条件はApache-2.0。元の表示：
//
// // This file is part of OpenCV project.
// // It is subject to the license terms in the LICENSE file found in the top-level directory
// // of this distribution and at http://opencv.org/license.html
//! 輪郭（OpenCVの `findContours` の `RETR_EXTERNAL`・`CHAIN_APPROX_SIMPLE`）。
//!
//! 8ビットの1チャンネル画像で、値が0でない画素を前景とみなし、外側の輪郭を抽出する。
//! 輪郭の点は元の画像の座標で、輪郭どうしはOpenCVと同じく検出順の逆順で返す。`hierarchy` は返さない。

use crate::core::{Border, copy_make_border};
use crate::simd::Simd;
use crate::{Image8, Point};

/// 右端の印（`MASK8_RIGHT`）。最上位ビット。
const MASK8_RIGHT: u8 = 0x80;
/// 新しい輪郭の印（`MASK8_NEW`）。
const MASK8_NEW: u8 = 2;
/// 右端または輪郭の印が付いているか調べるマスク（`MASK8_FLAGS`）。
const MASK8_FLAGS: u8 = 0xFE;
/// 前景の画素（`MASK8_BLACK`）。
const MASK8_BLACK: u8 = 1;
/// 近傍を探すときに使う向きの番号の上限（`MAX_SIZE`、上限を含まない）。
const MAX_SIZE: i32 = 16;
/// 向きごとの隣接画素への変位（`chainCodeDeltas`）。右を0とし、反時計回りに45度刻み。
const CHAIN_CODE_DELTAS: [(i32, i32); 8] = [
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// 輪郭を返す。3チャンネルの画像と、余白を付けた幅か高さが `i32` に収まらない画像は `None`。
///
/// `hierarchy` と4近傍、ほかの `RETR_*`・`CHAIN_APPROX_*` は扱わない。
pub fn find_contours(image: Image8<'_>) -> Option<Vec<Vec<Point>>> {
    find_contours_path(image, Simd::available())
}

/// 経路を指定して輪郭を返す。
pub(crate) fn find_contours_path(image: Image8<'_>, path: Simd) -> Option<Vec<Vec<Point>>> {
    if image.channels_count() != 1 {
        return None;
    }
    if !contour_dimensions_fit(image.width(), image.height()) {
        return None;
    }
    let mut binary = copy_make_border(image, 1, 1, 1, 1, Border::ConstantZero)?;
    let width = binary.width();
    let height = binary.height();
    bin_in_place(binary.data_mut(), path);
    let mut scanner = Scanner {
        image: binary.data_mut(),
        width,
        height,
        pt: Point::new(1, 1),
        lnbd: Point::new(0, 1),
        path,
    };
    let mut contours = Vec::new();
    while scanner.find_next(&mut contours) {}
    contours.reverse();
    Some(contours)
}

/// 輪郭をたどる走査（`ContourScanner_` の `RETR_EXTERNAL` の経路）。
struct Scanner<'a> {
    image: &'a mut [u8],
    width: usize,
    height: usize,
    /// 次の走査を始める位置（`pt`）。
    pt: Point,
    /// 直前に見つけた輪郭の位置（`lnbd`）。
    lnbd: Point,
    /// 走査の経路。
    path: Simd,
}

impl Scanner<'_> {
    /// 走査用画像の座標 `(x, y)` にある画素。
    fn at(&self, y: i32, x: i32) -> u8 {
        self.image[y as usize * self.width + x as usize]
    }

    /// 次の輪郭を探し、見つけたら `contours` に足して真を返す（`findNext`）。
    fn find_next(&mut self, contours: &mut Vec<Vec<Point>>) -> bool {
        let mut x = self.pt.x;
        let mut y = self.pt.y;
        let width = self.width as i32 - 1;
        let height = self.height as i32 - 1;
        let mut last_pos = self.lnbd;
        let mut prev = self.at(y, x - 1);
        while y < height {
            let mut p = 0u8;
            while x < width {
                x = self.find_next_x(x, y, &mut prev, &mut p);
                if x >= width {
                    break;
                }
                if let Some(points) = self.contour_scan(prev, p, &mut last_pos, x, y) {
                    self.lnbd = last_pos;
                    contours.push(points);
                    return true;
                }
                prev = p;
                if prev & MASK8_FLAGS != 0 {
                    last_pos.x = x;
                }
                x += 1;
            }
            last_pos = Point::new(0, y + 1);
            x = 1;
            prev = 0;
            y += 1;
        }
        false
    }

    /// `x` から右へ、`prev` と違う画素を探す（`findNextX`）。見つけた画素を `p` に入れる。
    #[cfg_attr(
        target_arch = "x86_64",
        expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
    )]
    fn find_next_x(&self, mut x: i32, y: i32, prev: &mut u8, p: &mut u8) -> i32 {
        let width = self.width as i32 - 1;
        #[cfg(target_arch = "x86_64")]
        if self.path == Simd::Avx2 {
            if x >= width {
                return x;
            }
            let start = x as usize;
            let row = y as usize * self.width;
            let end = width as usize;
            let first = self.image[row + start];
            if first != *prev {
                *p = first;
                return x;
            }
            // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
            match unsafe { find_difference_avx2(self.image, row, start + 1, end, *prev) } {
                Some(found) => {
                    x = found as i32;
                    *p = self.image[row + found];
                }
                None => {
                    *p = self.image[row + end - 1];
                    x = width;
                }
            }
            return x;
        }
        while x < width {
            let value = self.at(y, x);
            *p = value;
            if value != *prev {
                break;
            }
            x += 1;
        }
        x
    }

    /// `(x, y)` が外側の輪郭の始点なら、境界をたどって点の並びを返す（`contourScan`）。
    fn contour_scan(
        &mut self,
        prev: u8,
        p: u8,
        last_pos: &mut Point,
        x: i32,
        y: i32,
    ) -> Option<Vec<Point>> {
        let mut is_hole = false;
        if !(prev == 0 && p == 1) {
            if p != 0 || prev == 0 || prev & MASK8_RIGHT != 0 {
                return None;
            }
            if prev & MASK8_FLAGS != 0 {
                last_pos.x = x - 1;
            }
            is_hole = true;
        }
        // `RETR_EXTERNAL` は穴と内側の輪郭を除く。
        // 直前に記録した境界の画素を符号付きで判定するため、右端の印が付いた値は正とみなさない。
        if is_hole || is_positive(self.at(last_pos.y, last_pos.x)) {
            return None;
        }
        last_pos.x = x;
        let start = Point::new(x, y);
        let points = self.fetch_contour(start, MASK8_NEW, Point::new(-1, -1));
        self.pt = Point::new(x + 1, y);
        Some(points)
    }

    /// 始点から境界をたどり、進む向きが変わる点を返す（`icvFetchContourEx` の `CHAIN_APPROX_SIMPLE`）。
    ///
    /// 外接矩形は階層を返す経路だけが使うので作らない。
    #[expect(
        unsafe_code,
        reason = "境界の添字が1画素の余白を持つ走査用画像の中にあるため、境界の検査を省く"
    )]
    fn fetch_contour(&mut self, start: Point, nbd: u8, offset: Point) -> Vec<Point> {
        let step = self.width as isize;
        let start_index = start.y as isize * step + start.x as isize;
        let mut pt = Point::new(start.x + offset.x, start.y + offset.y);
        let mut points = Vec::new();
        let s_end = 4i32;
        let mut s = s_end;
        let image = self.image.as_mut_ptr();
        // SAFETY: 輪郭は上下左右に1画素ずつ付けた余白の内側にある。隣接画素は余白までの範囲に収まる。
        unsafe {
            loop {
                s = (s - 1) & 7;
                let index = (start_index + delta(s, step)) as usize;
                if *image.add(index) != 0 || s == s_end {
                    break;
                }
            }
            let i0 = start_index;
            let i1 = i0 + delta(s, step);
            if s == s_end {
                *image.add(i0 as usize) = nbd | MASK8_RIGHT;
                points.push(pt);
                return points;
            }
            let mut i3 = i0;
            let mut prev_s = s ^ 4;
            loop {
                let previous_end = s;
                s = s.min(MAX_SIZE - 1);
                let mut i4;
                loop {
                    s += 1;
                    i4 = i3 + delta(s, step);
                    if *image.add(i4 as usize) != 0 {
                        break;
                    }
                }
                // 向きが16に達することはない（`MAX_SIZE - 1` まで進んだら必ず前景に当たる）。
                debug_assert!(s < MAX_SIZE);
                s &= 7;
                if s != 0 && s - 1 < previous_end {
                    *image.add(i3 as usize) = nbd | MASK8_RIGHT;
                } else if *image.add(i3 as usize) == MASK8_BLACK {
                    *image.add(i3 as usize) = nbd;
                }
                if s != prev_s {
                    points.push(pt);
                }
                prev_s = s;
                let (dx, dy) = CHAIN_CODE_DELTAS[s as usize];
                pt = Point::new(pt.x + dx, pt.y + dy);
                if i4 == i0 && i3 == i1 {
                    break;
                }
                i3 = i4;
                s = (s + 4) & 7;
            }
        }
        points
    }
}

/// 余白付き画像を別のバッファに写さず二値化する。0の画素はそのまま、ほかは1にする。
#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn bin_in_place(data: &mut [u8], path: Simd) {
    #[cfg(target_arch = "x86_64")]
    if path == Simd::Avx2 {
        // SAFETY: 呼び出し側は `Simd::available` で経路を選ぶか、指定した経路を `assert_supported` で検査する。
        unsafe {
            bin_in_place_avx2(data);
        }
        return;
    }
    let _ = path;
    for value in data.iter_mut() {
        *value = u8::from(*value != 0);
    }
}

/// [`bin_in_place`] のAVX2経路。32画素ずつ0でない画素を1にする。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn bin_in_place_avx2(data: &mut [u8]) {
    use std::arch::x86_64::{
        _mm256_andnot_si256, _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_set1_epi8,
        _mm256_storeu_si256,
    };
    let zero = _mm256_set1_epi8(0);
    let one = _mm256_set1_epi8(1);
    let length = data.len();
    let mut offset = 0;
    // SAFETY: `offset + 32 <= length` なので、32バイトの読み書きはバッファの中。
    unsafe {
        let pointer = data.as_mut_ptr();
        while offset + 32 <= length {
            let bytes = _mm256_loadu_si256(pointer.add(offset).cast());
            let zeros = _mm256_cmpeq_epi8(bytes, zero);
            let values = _mm256_andnot_si256(zeros, one);
            _mm256_storeu_si256(pointer.add(offset).cast(), values);
            offset += 32;
        }
    }
    for value in &mut data[offset..] {
        *value = u8::from(*value != 0);
    }
}

/// 行の `start..end` から `prev` と違う最初の画素を32バイトずつ探す（`v_ne` と `v_scan_forward` の形）。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn find_difference_avx2(
    image: &[u8],
    row_start: usize,
    start: usize,
    end: usize,
    prev: u8,
) -> Option<usize> {
    use std::arch::x86_64::{
        _mm256_cmpeq_epi8, _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_set1_epi8,
    };
    let row = &image[row_start..];
    let expected = _mm256_set1_epi8(prev as i8);
    let mut x = start;
    // SAFETY: `x + 32 <= end` なので、読み込む32バイトは行の探索範囲内。
    unsafe {
        while x + 32 <= end {
            let bytes = _mm256_loadu_si256(row.as_ptr().add(x).cast());
            let mask = !(_mm256_movemask_epi8(_mm256_cmpeq_epi8(bytes, expected)) as u32);
            if mask != 0 {
                return Some(x + mask.trailing_zeros() as usize);
            }
            x += 32;
        }
    }
    while x < end && row[x] == prev {
        x += 1;
    }
    if x < end { Some(x) } else { None }
}

/// OpenCVの `schar` で正の値か。右端の印（最上位ビット）が付いた値は負になる。
fn is_positive(value: u8) -> bool {
    value != 0 && value & MASK8_RIGHT == 0
}

/// 幅 `step` の画像で、向き `s` の隣接画素までの添字の差を返す（`getDelta`）。
fn delta(s: i32, step: isize) -> isize {
    let (x, y) = CHAIN_CODE_DELTAS[(s % 8) as usize];
    x as isize + y as isize * step
}

/// 余白を付けた幅と高さが `Point` の `i32` に収まるか。
fn contour_dimensions_fit(width: usize, height: usize) -> bool {
    let fits = |side: usize| {
        side.checked_add(2)
            .is_some_and(|padded| i32::try_from(padded).is_ok())
    };
    fits(width) && fits(height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channels;
    use crate::simd::PATHS;

    #[test]
    fn an_image_too_wide_for_point_coordinates_is_refused() {
        let largest = i32::MAX as usize - 2;
        assert!(contour_dimensions_fit(largest, 1));
        assert!(!contour_dimensions_fit(largest + 1, 1));
        assert!(!contour_dimensions_fit(1, largest + 1));
    }

    #[test]
    fn the_contour_paths_agree() {
        for &(width, height) in &[(1usize, 1usize), (7, 3), (32, 17), (64, 48), (75, 41)] {
            let mut seed = width as u64 * 73 + height as u64;
            let mut next = || {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                seed >> 33
            };
            let data: Vec<u8> = (0..width * height)
                .map(|_| if next() % 3 == 0 { 255 } else { 0 })
                .collect();
            let image = Image8::new(&data, width, height, Channels::One).expect("a valid image");
            let expected = find_contours_path(image, Simd::None).expect("cv finds contours");
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                let actual = find_contours_path(image, path).expect("cv finds contours");
                assert_eq!(actual, expected, "{width}x{height} {path:?}");
            }
        }
    }
}
