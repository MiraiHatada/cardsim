// OpenCV 4.14.0の `modules/imgproc/src/color_rgb.simd.hpp`・`color_hsv.simd.hpp`・
// `color.simd_helpers.hpp` をRustへ移し、変更を加えたもの。OpenCVの部分の条件はApache-2.0。
// 元のファイルの表示：
// This file is part of OpenCV project.
// It is subject to the license terms in the LICENSE file found in the top-level directory
// of this distribution and at http://opencv.org/license.html
//! RGBから灰色とHSVへの変換（OpenCVの `cvtColor`）。
//!
//! 8ビットのRGB画像をグレースケールまたはHSVに変換する。

use crate::simd::Simd;
use crate::{Channels, Image8, Image8Buf};

/// 灰色への変換のシフト（`gray_shift`）と、BT.601の係数を15ビットで表したもの。
const GRAY_SHIFT: i32 = 15;
const R2Y: i32 = 9798;
const G2Y: i32 = 19235;
const B2Y: i32 = 3735;

/// HSVへの変換のシフト（`hsv_shift`）と、Hの値域の幅（`COLOR_RGB2HSV` の180）。
const HSV_SHIFT: i32 = 12;
const H_RANGE: i32 = 180;

/// RGB（8ビット、行優先）を、OpenCVの `cvtColor`（`COLOR_RGB2GRAY` の `RGB2Gray<uchar>`）と同じ
/// RGB順の3チャンネル画像を15ビットの係数で1チャンネルのグレースケール画像に変換する。
/// 入力が3チャンネルでなければ `None`。
///
/// 係数はBT.601の0.299・0.587・0.114を15ビットで表したもの（R=9798・G=19235・B=3735）。
pub fn rgb_to_gray(image: Image8<'_>) -> Option<Image8Buf> {
    rgb_to_gray_path(image, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn rgb_to_gray_path(image: Image8<'_>, path: Simd) -> Option<Image8Buf> {
    if image.channels() != Channels::Three {
        return None;
    }
    let rgb = image.data();
    let pixels = image.width().checked_mul(image.height())?;
    #[cfg(target_arch = "x86_64")]
    let data = if path == Simd::Avx2 && rgb.len() >= 32 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        unsafe { rgb_to_gray_avx2(rgb, pixels) }
    } else {
        let _ = path;
        rgb_to_gray_scalar(rgb, pixels)
    };
    #[cfg(not(target_arch = "x86_64"))]
    let data = {
        let _ = path;
        rgb_to_gray_scalar(rgb, pixels)
    };
    Image8Buf::from_vec(data, image.width(), image.height(), Channels::One)
}

fn rgb_to_gray_scalar(rgb: &[u8], pixels: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels);
    for pixel in rgb.as_chunks::<3>().0 {
        let value = i32::from(pixel[0]) * R2Y
            + i32::from(pixel[1]) * G2Y
            + i32::from(pixel[2]) * B2Y
            + (1 << (GRAY_SHIFT - 1));
        out.push((value >> GRAY_SHIFT) as u8);
    }
    out
}

/// [`rgb_to_gray_path`] のAVX2経路。32画素ずつRGBの加重和からグレースケール値を求める。
///
/// 計測した内側のループは32画素あたり59命令。OpenCVのDLLではAVX2経路が92命令、AVX-512-SKX経路が44命令だった。
/// IPPを無効にした比較ではOpenCVのAVX2経路より速く、AVX-512-SKX経路より遅かった。
/// AVX-512-SKX経路との差はキャッシュに収まる画像で数%、1080p・1440pで1%前後だった。
/// AVX2までに限る理由は `simd.rs` のモジュールコメントに記す。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn rgb_to_gray_avx2(rgb: &[u8], pixels: usize) -> Vec<u8> {
    use std::arch::x86_64::{
        _mm_storel_epi64, _mm256_add_epi32, _mm256_castsi256_si128, _mm256_cvtepu8_epi16,
        _mm256_extracti128_si256, _mm256_madd_epi16, _mm256_mullo_epi32, _mm256_packus_epi16,
        _mm256_packus_epi32, _mm256_permute4x64_epi64, _mm256_set1_epi16, _mm256_set1_epi32,
        _mm256_srli_epi32, _mm256_storeu_si256, _mm256_unpackhi_epi16, _mm256_unpacklo_epi16,
    };
    let mut out = crate::OutputBuffer::new(pixels);
    let output: *mut u8 = out.as_mut_ptr();
    let mut x = 0;
    let weights_rg = _mm256_set1_epi32(((G2Y as u32) << 16 | R2Y as u32) as i32);
    let weights_b1 = _mm256_set1_epi32((((1 << (GRAY_SHIFT - 1)) << 16) | B2Y as u32) as i32);
    let ones = _mm256_set1_epi16(1);
    // SAFETY: `rgb` の長さは画素数の3倍。各ループは96バイトまたは32バイトを読める範囲で32画素または8画素を書き込む。
    unsafe {
        while x * 3 + 96 <= rgb.len() {
            let (r, g, b) = crate::simd::rgb32_to_u8(&rgb[x * 3..]);
            let mut values = [_mm256_set1_epi32(0); 4];
            for (half, value) in values.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let (r, g, b) = if half == 0 {
                    (
                        _mm256_cvtepu8_epi16(_mm256_castsi256_si128(r)),
                        _mm256_cvtepu8_epi16(_mm256_castsi256_si128(g)),
                        _mm256_cvtepu8_epi16(_mm256_castsi256_si128(b)),
                    )
                } else {
                    (
                        _mm256_cvtepu8_epi16(_mm256_extracti128_si256(r, 1)),
                        _mm256_cvtepu8_epi16(_mm256_extracti128_si256(g, 1)),
                        _mm256_cvtepu8_epi16(_mm256_extracti128_si256(b, 1)),
                    )
                };
                value[0] = _mm256_srli_epi32(
                    _mm256_add_epi32(
                        _mm256_madd_epi16(_mm256_unpacklo_epi16(r, g), weights_rg),
                        _mm256_madd_epi16(_mm256_unpacklo_epi16(b, ones), weights_b1),
                    ),
                    GRAY_SHIFT,
                );
                value[1] = _mm256_srli_epi32(
                    _mm256_add_epi32(
                        _mm256_madd_epi16(_mm256_unpackhi_epi16(r, g), weights_rg),
                        _mm256_madd_epi16(_mm256_unpackhi_epi16(b, ones), weights_b1),
                    ),
                    GRAY_SHIFT,
                );
            }
            // 4本のベクトルの32ビット値を32バイトに詰めて一度に書き込む。
            let low = _mm256_packus_epi32(values[0], values[1]);
            let high = _mm256_packus_epi32(values[2], values[3]);
            let packed = _mm256_permute4x64_epi64(_mm256_packus_epi16(low, high), 0xd8);
            _mm256_storeu_si256(output.add(x).cast(), packed);
            x += 32;
        }
        while x * 3 + 32 <= rgb.len() {
            let (r, g, b) = crate::simd::rgb8_to_i32(&rgb[x * 3..]);
            let value = _mm256_add_epi32(
                _mm256_add_epi32(
                    _mm256_mullo_epi32(r, _mm256_set1_epi32(R2Y)),
                    _mm256_mullo_epi32(g, _mm256_set1_epi32(G2Y)),
                ),
                _mm256_add_epi32(
                    _mm256_mullo_epi32(b, _mm256_set1_epi32(B2Y)),
                    _mm256_set1_epi32(1 << (GRAY_SHIFT - 1)),
                ),
            );
            let value = _mm256_srli_epi32(value, GRAY_SHIFT);
            let packed = crate::simd::narrow_i32_to_u8(value);
            _mm_storel_epi64(output.add(x).cast(), packed);
            x += 8;
        }
    }
    // SAFETY: 残りの画素は `pixels` 個までで、`x + index` はその範囲にある。
    unsafe {
        for (index, pixel) in rgb.as_chunks::<3>().0[x..].iter().enumerate() {
            let value = i32::from(pixel[0]) * R2Y
                + i32::from(pixel[1]) * G2Y
                + i32::from(pixel[2]) * B2Y
                + (1 << (GRAY_SHIFT - 1));
            output.add(x + index).write((value >> GRAY_SHIFT) as u8);
        }
    }
    // SAFETY: 上のベクトルのループが `x` までを書き、残りを添字のループが `pixels` まで書く。
    unsafe { out.into_vec() }
}

/// RGB（8ビット、行優先）を、OpenCVの `cvtColor`（`COLOR_RGB2HSV`）と同じ手順でHSVにする。
/// RGB順の3チャンネル画像をHSV順の3チャンネル画像に変換する。入力が3チャンネルでなければ `None`。
///
/// Hは0以上180未満（`_FULL` ではない）、SとVは0〜255。画素はH・S・Vの順に並べる。
pub fn rgb_to_hsv(image: Image8<'_>) -> Option<Image8Buf> {
    rgb_to_hsv_path(image, Simd::available())
}

#[cfg_attr(
    target_arch = "x86_64",
    expect(unsafe_code, reason = "AVX2の経路の呼び出しに unsafe を使う")
)]
fn rgb_to_hsv_path(image: Image8<'_>, path: Simd) -> Option<Image8Buf> {
    if image.channels() != Channels::Three {
        return None;
    }
    let rgb = image.data();
    let pixels = image.width().checked_mul(image.height())?;
    let sdiv = sdiv_table();
    let hdiv = hdiv_table();
    #[cfg(target_arch = "x86_64")]
    let data = if path == Simd::Avx2 && rgb.len() >= 32 {
        // SAFETY: AVX2の検出を `Simd::available` が確かめて選んだ。
        unsafe { rgb_to_hsv_avx2(rgb, pixels, sdiv, hdiv) }
    } else {
        let _ = path;
        rgb_to_hsv_scalar(rgb, pixels, sdiv, hdiv)
    };
    #[cfg(not(target_arch = "x86_64"))]
    let data = {
        let _ = path;
        rgb_to_hsv_scalar(rgb, pixels, sdiv, hdiv)
    };
    Image8Buf::from_vec(data, image.width(), image.height(), Channels::Three)
}

fn rgb_to_hsv_scalar(rgb: &[u8], pixels: usize, sdiv: &[i32; 256], hdiv: &[i32; 256]) -> Vec<u8> {
    let rounding = 1 << (HSV_SHIFT - 1);
    let mut out = Vec::with_capacity(pixels * 3);
    for pixel in rgb.as_chunks::<3>().0 {
        let (r, g, b) = (
            i32::from(pixel[0]),
            i32::from(pixel[1]),
            i32::from(pixel[2]),
        );
        let v = r.max(g).max(b);
        let diff = v - r.min(g).min(b);
        let s = (diff * sdiv[v as usize] + rounding) >> HSV_SHIFT;
        let mut h = if v == r {
            g - b
        } else if v == g {
            b - r + 2 * diff
        } else {
            r - g + 4 * diff
        };
        h = (h * hdiv[diff as usize] + rounding) >> HSV_SHIFT;
        if h < 0 {
            h += H_RANGE;
        }
        out.extend_from_slice(&[h as u8, s as u8, v as u8]);
    }
    out
}

/// [`rgb_to_hsv_path`] のAVX2経路。32画素ずつ8ビットで最大値と差を求め、8画素ずつ除算用の表を引く。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn rgb_to_hsv_avx2(
    rgb: &[u8],
    pixels: usize,
    sdiv: &[i32; 256],
    hdiv: &[i32; 256],
) -> Vec<u8> {
    use std::arch::x86_64::{
        _mm256_add_epi32, _mm256_and_si256, _mm256_blendv_epi8, _mm256_cmpeq_epi32,
        _mm256_cmpgt_epi32, _mm256_i32gather_epi32, _mm256_max_epi32, _mm256_min_epi32,
        _mm256_mullo_epi32, _mm256_set1_epi32, _mm256_setzero_si256, _mm256_slli_epi32,
        _mm256_srai_epi32, _mm256_sub_epi32,
    };
    let rounding = _mm256_set1_epi32(1 << (HSV_SHIFT - 1));
    let mut out = crate::OutputBuffer::new(pixels * 3);
    let out_pointer: *mut u8 = out.as_mut_ptr();
    let process = |r: std::arch::x86_64::__m256i,
                   g: std::arch::x86_64::__m256i,
                   b: std::arch::x86_64::__m256i,
                   offset: usize| {
        // SAFETY: AVX2の組み込み関数を呼ぶ。8画素分の範囲は呼び出し側が確かめている。
        unsafe {
            let v = _mm256_max_epi32(r, _mm256_max_epi32(g, b));
            let vmin = _mm256_min_epi32(r, _mm256_min_epi32(g, b));
            let diff = _mm256_sub_epi32(v, vmin);
            let sdiv_value = _mm256_i32gather_epi32::<4>(sdiv.as_ptr(), v);
            let hdiv_value = _mm256_i32gather_epi32::<4>(hdiv.as_ptr(), diff);
            let s = _mm256_srai_epi32(
                _mm256_add_epi32(_mm256_mullo_epi32(diff, sdiv_value), rounding),
                HSV_SHIFT,
            );
            let gb = _mm256_sub_epi32(g, b);
            let br = _mm256_add_epi32(_mm256_sub_epi32(b, r), _mm256_add_epi32(diff, diff));
            let rg = _mm256_add_epi32(_mm256_sub_epi32(r, g), _mm256_slli_epi32(diff, 2));
            let vr = _mm256_cmpeq_epi32(v, r);
            let vg = _mm256_cmpeq_epi32(v, g);
            let h = _mm256_blendv_epi8(_mm256_blendv_epi8(rg, br, vg), gb, vr);
            let h = _mm256_srai_epi32(
                _mm256_add_epi32(_mm256_mullo_epi32(h, hdiv_value), rounding),
                HSV_SHIFT,
            );
            let negative = _mm256_cmpgt_epi32(_mm256_setzero_si256(), h);
            let h = _mm256_add_epi32(h, _mm256_and_si256(negative, _mm256_set1_epi32(H_RANGE)));
            crate::simd::store_rgb8(h, s, v, out_pointer.add(offset * 3));
        }
    };
    let mut x = 0;
    // SAFETY: 入出力はともに1画素3バイト。各ループは96バイトまたは32バイトを読める範囲で32画素または8画素を書き込む。
    unsafe {
        while x * 3 + 96 <= rgb.len() {
            hsv32_avx2(&rgb[x * 3..], out_pointer.add(x * 3), sdiv, hdiv);
            x += 32;
        }
        while x * 3 + 32 <= rgb.len() {
            let (r, g, b) = crate::simd::rgb8_to_i32(&rgb[x * 3..]);
            process(r, g, b, x);
            x += 8;
        }
    }
    // SAFETY: 残りの画素は `pixels` 個までで、`x + index` はその範囲にある。
    unsafe {
        for (index, pixel) in rgb.as_chunks::<3>().0[x..].iter().enumerate() {
            let (r, g, b) = (
                i32::from(pixel[0]),
                i32::from(pixel[1]),
                i32::from(pixel[2]),
            );
            let v = r.max(g).max(b);
            let diff = v - r.min(g).min(b);
            let s = (diff * sdiv[v as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
            let mut h = if v == r {
                g - b
            } else if v == g {
                b - r + 2 * diff
            } else {
                r - g + 4 * diff
            };
            h = (h * hdiv[diff as usize] + (1 << (HSV_SHIFT - 1))) >> HSV_SHIFT;
            if h < 0 {
                h += H_RANGE;
            }
            out_pointer.add((x + index) * 3).write(h as u8);
            out_pointer.add((x + index) * 3 + 1).write(s as u8);
            out_pointer.add((x + index) * 3 + 2).write(v as u8);
        }
    }
    // SAFETY: 上のベクトルのループと `process` が `x` 画素までの3チャンネルを書き、
    // 残りを添字のループが `pixels` 画素まで書く。
    unsafe { out.into_vec() }
}

/// 32画素分のH・S・Vを求め、H・S・Vの順に96バイトを書く。
///
/// OpenCVの `RGB2HSV_b` と同じく、8ビットで最大値・差・選ぶチャンネルを求め、
/// 色相の分子だけ16ビットで作り、8画素ずつ除算用の表を引く。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数と生のポインタの呼び出しに unsafe を使う"
)]
unsafe fn hsv32_avx2(rgb: &[u8], out: *mut u8, sdiv: &[i32; 256], hdiv: &[i32; 256]) {
    use std::arch::x86_64::{
        _mm_srli_si128, _mm256_add_epi32, _mm256_and_si256, _mm256_castsi256_si128,
        _mm256_cmpeq_epi8, _mm256_cmpgt_epi32, _mm256_cvtepi16_epi32, _mm256_cvtepu8_epi32,
        _mm256_extracti128_si256, _mm256_i32gather_epi32, _mm256_max_epu8, _mm256_min_epu8,
        _mm256_mullo_epi32, _mm256_set1_epi32, _mm256_setzero_si256, _mm256_srai_epi32,
        _mm256_sub_epi8,
    };
    // SAFETY: 呼び出し側が `rgb` から96バイトを読み、`out` に96バイトを書けることを確かめている。
    unsafe {
        let (r, g, b) = crate::simd::rgb32_to_u8(rgb);
        let v = _mm256_max_epu8(r, _mm256_max_epu8(g, b));
        let vmin = _mm256_min_epu8(r, _mm256_min_epu8(g, b));
        let diff = _mm256_sub_epi8(v, vmin);
        let vr = _mm256_cmpeq_epi8(v, r);
        let vg = _mm256_cmpeq_epi8(v, g);
        let r_low = _mm256_castsi256_si128(r);
        let r_high = _mm256_extracti128_si256(r, 1);
        let g_low = _mm256_castsi256_si128(g);
        let g_high = _mm256_extracti128_si256(g, 1);
        let b_low = _mm256_castsi256_si128(b);
        let b_high = _mm256_extracti128_si256(b, 1);
        let diff_low = _mm256_castsi256_si128(diff);
        let diff_high = _mm256_extracti128_si256(diff, 1);
        let h0 = hue16(
            r_low,
            g_low,
            b_low,
            diff_low,
            _mm256_castsi256_si128(vr),
            _mm256_castsi256_si128(vg),
        );
        let h1 = hue16(
            r_high,
            g_high,
            b_high,
            diff_high,
            _mm256_extracti128_si256(vr, 1),
            _mm256_extracti128_si256(vg, 1),
        );
        let v_low = _mm256_castsi256_si128(v);
        let v_high = _mm256_extracti128_si256(v, 1);
        let values = [
            _mm256_cvtepu8_epi32(v_low),
            _mm256_cvtepu8_epi32(_mm_srli_si128(v_low, 8)),
            _mm256_cvtepu8_epi32(v_high),
            _mm256_cvtepu8_epi32(_mm_srli_si128(v_high, 8)),
        ];
        let diffs = [
            _mm256_cvtepu8_epi32(diff_low),
            _mm256_cvtepu8_epi32(_mm_srli_si128(diff_low, 8)),
            _mm256_cvtepu8_epi32(diff_high),
            _mm256_cvtepu8_epi32(_mm_srli_si128(diff_high, 8)),
        ];
        let hues = [
            _mm256_cvtepi16_epi32(_mm256_castsi256_si128(h0)),
            _mm256_cvtepi16_epi32(_mm256_extracti128_si256(h0, 1)),
            _mm256_cvtepi16_epi32(_mm256_castsi256_si128(h1)),
            _mm256_cvtepi16_epi32(_mm256_extracti128_si256(h1, 1)),
        ];
        let rounding = _mm256_set1_epi32(1 << (HSV_SHIFT - 1));
        let mut saturation = [_mm256_setzero_si256(); 4];
        let mut hue = [_mm256_setzero_si256(); 4];
        for index in 0..4 {
            let sdiv_value = _mm256_i32gather_epi32::<4>(sdiv.as_ptr(), values[index]);
            let hdiv_value = _mm256_i32gather_epi32::<4>(hdiv.as_ptr(), diffs[index]);
            saturation[index] = _mm256_srai_epi32(
                _mm256_add_epi32(_mm256_mullo_epi32(diffs[index], sdiv_value), rounding),
                HSV_SHIFT,
            );
            let value = _mm256_srai_epi32(
                _mm256_add_epi32(_mm256_mullo_epi32(hues[index], hdiv_value), rounding),
                HSV_SHIFT,
            );
            let negative = _mm256_cmpgt_epi32(_mm256_setzero_si256(), value);
            hue[index] = _mm256_add_epi32(
                value,
                _mm256_and_si256(negative, _mm256_set1_epi32(H_RANGE)),
            );
        }
        crate::simd::store_rgb32(
            crate::simd::pack_u32_to_u8(hue),
            crate::simd::pack_u32_to_u8(saturation),
            v,
            out,
        );
    }
}

/// 16画素分の色相の分子を16ビットで求める（OpenCVの `RGB2HSV_b` と同じ形）。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
unsafe fn hue16(
    r: std::arch::x86_64::__m128i,
    g: std::arch::x86_64::__m128i,
    b: std::arch::x86_64::__m128i,
    diff: std::arch::x86_64::__m128i,
    vr: std::arch::x86_64::__m128i,
    vg: std::arch::x86_64::__m128i,
) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{
        _mm256_add_epi16, _mm256_and_si256, _mm256_andnot_si256, _mm256_cvtepi8_epi16,
        _mm256_cvtepu8_epi16, _mm256_slli_epi16, _mm256_sub_epi16,
    };
    let r16 = _mm256_cvtepu8_epi16(r);
    let g16 = _mm256_cvtepu8_epi16(g);
    let b16 = _mm256_cvtepu8_epi16(b);
    let diff16 = _mm256_cvtepu8_epi16(diff);
    let vr16 = _mm256_cvtepi8_epi16(vr);
    let vg16 = _mm256_cvtepi8_epi16(vg);
    let gb = _mm256_sub_epi16(g16, b16);
    let br = _mm256_add_epi16(_mm256_sub_epi16(b16, r16), _mm256_slli_epi16(diff16, 1));
    let rg = _mm256_add_epi16(_mm256_sub_epi16(r16, g16), _mm256_slli_epi16(diff16, 2));
    _mm256_add_epi16(
        _mm256_and_si256(vr16, gb),
        _mm256_andnot_si256(
            vr16,
            _mm256_add_epi16(_mm256_and_si256(vg16, br), _mm256_andnot_si256(vg16, rg)),
        ),
    )
}

/// `sdiv_table[i]` = `round((255 << 12) / i)`。OpenCVと同じく、最初の呼び出しで1回だけ作る。
fn sdiv_table() -> &'static [i32; 256] {
    static TABLE: std::sync::LazyLock<[i32; 256]> = std::sync::LazyLock::new(|| {
        let mut table = [0; 256];
        for i in 1..256u32 {
            table[i as usize] =
                (f64::from(255 << HSV_SHIFT) / f64::from(i)).round_ties_even() as i32;
        }
        table
    });
    &TABLE
}

/// `hdiv_table[i]` = `round((180 << 12) / (6 * i))`。OpenCVと同じく、最初の呼び出しで1回だけ作る。
fn hdiv_table() -> &'static [i32; 256] {
    static TABLE: std::sync::LazyLock<[i32; 256]> = std::sync::LazyLock::new(|| {
        let mut table = [0; 256];
        for i in 1..256u32 {
            table[i as usize] =
                (f64::from(H_RANGE << HSV_SHIFT) / (6.0 * f64::from(i))).round_ties_even() as i32;
        }
        table
    });
    &TABLE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simd::PATHS;

    fn picture(width: usize, height: usize) -> Vec<u8> {
        (0..width * height)
            .flat_map(|index| {
                [
                    (index % 256) as u8,
                    ((index * 7 + 13) % 256) as u8,
                    ((index * 131 + 61) % 256) as u8,
                ]
            })
            .collect()
    }

    #[test]
    fn the_gray_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let rgb = picture(width, height);
            let image = Image8::rgb(&rgb, width, height).expect("a valid image");
            let expected = rgb_to_gray_path(image, Simd::None);
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                assert_eq!(
                    rgb_to_gray_path(image, path),
                    expected,
                    "{width}x{height} {path:?}"
                );
            }
        }
    }

    #[test]
    fn the_hsv_paths_agree() {
        for (width, height) in [(1, 1), (5, 3), (16, 9), (37, 23)] {
            let rgb = picture(width, height);
            let image = Image8::rgb(&rgb, width, height).expect("a valid image");
            let expected = rgb_to_hsv_path(image, Simd::None);
            for path in PATHS {
                if !path.supported() {
                    continue;
                }
                assert_eq!(
                    rgb_to_hsv_path(image, path),
                    expected,
                    "{width}x{height} {path:?}"
                );
            }
        }
    }

    #[test]
    fn the_narrow_gray_images_agree_on_the_avx2_path() {
        if !Simd::Avx2.supported() {
            return;
        }
        for width in 1..=40 {
            let rgb = picture(width, 1);
            assert_eq!(rgb.len(), width * 3);
            let image = Image8::rgb(&rgb, width, 1).expect("a valid image");
            let expected = rgb_to_gray_path(image, Simd::None);
            assert_eq!(rgb_to_gray_path(image, Simd::Avx2), expected, "{width}x1");
        }
    }

    #[test]
    fn the_narrow_hsv_images_agree_on_the_avx2_path() {
        if !Simd::Avx2.supported() {
            return;
        }
        for width in 1..=40 {
            let rgb = picture(width, 1);
            assert_eq!(rgb.len(), width * 3);
            let image = Image8::rgb(&rgb, width, 1).expect("a valid image");
            let expected = rgb_to_hsv_path(image, Simd::None);
            assert_eq!(rgb_to_hsv_path(image, Simd::Avx2), expected, "{width}x1");
        }
    }
}
