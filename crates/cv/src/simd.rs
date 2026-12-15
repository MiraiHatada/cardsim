//! ベクトル命令の実行時選択と、SIMD経路で共有する処理。
//!
//! `Simd::available` は入力画像を参照せず、CPUの機能だけで候補の経路を選ぶ。
//! リリースビルドは `target-cpu` を指定せず自動ベクトル化はSSE2までなので、AVX2を使う関数に `#[target_feature]` を指定する。
//! SIMD経路はAVX2とFMAまでとする。AVX-512非対応のCPUが多く、経路を増やして `unsafe` コードとテストを保守する手間に見合わない。
//! OpenCVがAVX-512経路を選ぶ環境では、少ない命令で同じ処理を済ませるOpenCVのほうが速いことがある。

/// ベクトル命令の経路。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "paths"),
    expect(unreachable_pub, reason = "外へ出すのは `paths` feature のときだけ")
)]
pub enum Simd {
    /// 素の経路だけ。
    None,
    /// x86_64の基準命令であるSSE2を使う経路。
    Sse2,
    /// AVX2とFMAを実行時に検出した場合の経路。
    Avx2,
}

impl Simd {
    /// このCPUで使える経路をAVX2、SSE2、スカラーの順に選ぶ。
    pub(crate) fn available() -> Self {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
        {
            return Self::Avx2;
        }
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("sse2") {
            return Self::Sse2;
        }
        Self::None
    }

    /// この機械でその経路を使えるか。
    #[cfg(feature = "paths")]
    pub fn supported(self) -> bool {
        self.supported_inner()
    }

    /// この機械でその経路を使えるか。
    #[cfg(not(feature = "paths"))]
    #[cfg(test)]
    pub(crate) fn supported(self) -> bool {
        self.supported_inner()
    }

    #[cfg(any(test, feature = "paths"))]
    fn supported_inner(self) -> bool {
        match self {
            Self::None => true,
            #[cfg(target_arch = "x86_64")]
            Self::Sse2 => std::arch::is_x86_feature_detected!("sse2"),
            #[cfg(target_arch = "x86_64")]
            Self::Avx2 => {
                std::arch::is_x86_feature_detected!("avx2")
                    && std::arch::is_x86_feature_detected!("fma")
            }
            #[cfg(not(target_arch = "x86_64"))]
            Self::Sse2 | Self::Avx2 => false,
        }
    }
}

/// 指定された経路をCPUがサポートしていなければパニックする。
#[cfg(feature = "paths")]
pub(crate) fn assert_supported(path: Simd) {
    assert!(path.supported(), "{path:?} is not supported on this CPU");
}

/// 経路ごとのテストで回す並び。この機械で使えない経路は各テストが飛ばす。
#[cfg(feature = "paths")]
pub const PATHS: [Simd; 3] = [Simd::None, Simd::Sse2, Simd::Avx2];

/// 経路ごとのテストで回す並び。この機械で使えない経路は各テストが飛ばす。
#[cfg(all(not(feature = "paths"), test))]
pub(crate) const PATHS: [Simd; 3] = [Simd::None, Simd::Sse2, Simd::Avx2];

/// RGB順の8画素（24バイト）をチャンネルごとに分け、それぞれ8個の `i32` に変換する。
///
/// 24バイトだけでは足りない。未使用分も含め `rgb` から32バイトを読み取れることが前提。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
#[expect(clippy::cast_ptr_alignment, reason = "`u8` の並びを16バイトずつ読む")]
pub(crate) unsafe fn rgb8_to_i32(
    rgb: &[u8],
) -> (
    std::arch::x86_64::__m256i,
    std::arch::x86_64::__m256i,
    std::arch::x86_64::__m256i,
) {
    use std::arch::x86_64::{
        __m128i, _mm_loadu_si128, _mm_or_si128, _mm_setr_epi8, _mm_shuffle_epi8, _mm_slli_si128,
        _mm256_cvtepu8_epi32,
    };
    debug_assert!(rgb.len() >= 32, "rgb8_to_i32 reads 32 bytes");
    // SAFETY: 呼び出し側が `rgb` を32バイト以上渡す。デバッグビルドではここでも長さを検査する。
    unsafe {
        // 画素0〜4とR5が最初の16バイトに、画素5〜7が続く16バイトにある。
        // チャンネルの8バイトを下位に集め、残りは0にする。
        let first = _mm_loadu_si128(rgb.as_ptr().cast::<__m128i>());
        let second = _mm_loadu_si128(rgb.as_ptr().add(16).cast::<__m128i>());
        let zero = -128i8;
        let mask = |index: [i8; 8]| {
            _mm_setr_epi8(
                index[0], index[1], index[2], index[3], index[4], index[5], index[6], index[7],
                zero, zero, zero, zero, zero, zero, zero, zero,
            )
        };
        let r = _mm_or_si128(
            _mm_shuffle_epi8(first, mask([0, 3, 6, 9, 12, 15, zero, zero])),
            _mm_slli_si128(
                _mm_shuffle_epi8(second, mask([2, 5, zero, zero, zero, zero, zero, zero])),
                6,
            ),
        );
        let g = _mm_or_si128(
            _mm_shuffle_epi8(first, mask([1, 4, 7, 10, 13, zero, zero, zero])),
            _mm_slli_si128(
                _mm_shuffle_epi8(second, mask([0, 3, 6, zero, zero, zero, zero, zero])),
                5,
            ),
        );
        let b = _mm_or_si128(
            _mm_shuffle_epi8(first, mask([2, 5, 8, 11, 14, zero, zero, zero])),
            _mm_slli_si128(
                _mm_shuffle_epi8(second, mask([1, 4, 7, zero, zero, zero, zero, zero])),
                5,
            ),
        );
        (
            _mm256_cvtepu8_epi32(r),
            _mm256_cvtepu8_epi32(g),
            _mm256_cvtepu8_epi32(b),
        )
    }
}

/// RGB順の32画素（96バイト）をチャンネルごとに分け、それぞれ32個の `u8` として返す。
///
/// `rgb` から96バイトを読んでよいこと（画素の並びが続いていること）が前提。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
pub(crate) unsafe fn rgb32_to_u8(
    rgb: &[u8],
) -> (
    std::arch::x86_64::__m256i,
    std::arch::x86_64::__m256i,
    std::arch::x86_64::__m256i,
) {
    use std::arch::x86_64::{
        _mm256_blendv_epi8, _mm256_loadu_si256, _mm256_permute2x128_si256, _mm256_setr_epi8,
        _mm256_shuffle_epi8,
    };
    debug_assert!(rgb.len() >= 96, "rgb32_to_u8 reads 96 bytes");
    unsafe {
        // SAFETY: 呼び出し側が `rgb` を96バイト以上渡す。デバッグビルドではここでも長さを検査する。
        let first = _mm256_loadu_si256(rgb.as_ptr().cast());
        let second = _mm256_loadu_si256(rgb.as_ptr().add(32).cast());
        let third = _mm256_loadu_si256(rgb.as_ptr().add(64).cast());
        let low = _mm256_permute2x128_si256(first, third, 0x20);
        let high = _mm256_permute2x128_si256(first, third, 0x31);
        let mask0 = _mm256_setr_epi8(
            0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0,
            -1, 0, 0, -1, 0, 0,
        );
        let mask1 = _mm256_setr_epi8(
            0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1,
            0, 0, -1, 0, 0, -1,
        );
        let channel0 = _mm256_blendv_epi8(_mm256_blendv_epi8(low, high, mask0), second, mask1);
        let channel1 = _mm256_blendv_epi8(_mm256_blendv_epi8(high, low, mask1), second, mask0);
        let channel2 = _mm256_blendv_epi8(_mm256_blendv_epi8(second, low, mask0), high, mask1);
        let shuffle0 = _mm256_setr_epi8(
            0, 3, 6, 9, 12, 15, 2, 5, 8, 11, 14, 1, 4, 7, 10, 13, 0, 3, 6, 9, 12, 15, 2, 5, 8, 11,
            14, 1, 4, 7, 10, 13,
        );
        let shuffle1 = _mm256_setr_epi8(
            1, 4, 7, 10, 13, 0, 3, 6, 9, 12, 15, 2, 5, 8, 11, 14, 1, 4, 7, 10, 13, 0, 3, 6, 9, 12,
            15, 2, 5, 8, 11, 14,
        );
        let shuffle2 = _mm256_setr_epi8(
            2, 5, 8, 11, 14, 1, 4, 7, 10, 13, 0, 3, 6, 9, 12, 15, 2, 5, 8, 11, 14, 1, 4, 7, 10, 13,
            0, 3, 6, 9, 12, 15,
        );
        (
            _mm256_shuffle_epi8(channel0, shuffle0),
            _mm256_shuffle_epi8(channel1, shuffle1),
            _mm256_shuffle_epi8(channel2, shuffle2),
        )
    }
}

/// 8個の `i32`（0〜255）を、下位8バイトの `u8` に詰める。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
pub(crate) unsafe fn narrow_i32_to_u8(
    value: std::arch::x86_64::__m256i,
) -> std::arch::x86_64::__m128i {
    use std::arch::x86_64::{
        _mm_packus_epi16, _mm256_castsi256_si128, _mm256_packus_epi32, _mm256_permute4x64_epi64,
    };
    // SAFETY: AVX2の検出をした関数から呼ばれるので、AVX2の組み込み関数を呼べる。
    // パックは128ビット単位で行われるので、64ビット単位で並べ替えて `v0..v7` を連続させる。
    let packed = _mm256_permute4x64_epi64(_mm256_packus_epi32(value, value), 0b10_00_10_00);
    let low = _mm256_castsi256_si128(packed);
    _mm_packus_epi16(low, low)
}

/// 4本のベクトルの32ビット値（0〜255）を、並び順を保って32バイトに詰める。
/// OpenCVの `v_pack` を4本分つなげた形。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
pub(crate) unsafe fn pack_u32_to_u8(
    value: [std::arch::x86_64::__m256i; 4],
) -> std::arch::x86_64::__m256i {
    use std::arch::x86_64::{_mm256_packus_epi16, _mm256_packus_epi32, _mm256_permute4x64_epi64};
    // パックは128ビット単位で行われるので、64ビット単位で並べ替えて順序を戻す。
    let low = _mm256_permute4x64_epi64(_mm256_packus_epi32(value[0], value[1]), 0xd8);
    let high = _mm256_permute4x64_epi64(_mm256_packus_epi32(value[2], value[3]), 0xd8);
    _mm256_permute4x64_epi64(_mm256_packus_epi16(low, high), 0xd8)
}

/// 32画素分の3チャンネルの `u8` を、チャンネルを交互に並べて96バイトに書く。
/// OpenCVの `v_store_interleave` と同じ形。
///
/// `output` は96バイトを書けること。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
pub(crate) unsafe fn store_rgb32(
    first: std::arch::x86_64::__m256i,
    second: std::arch::x86_64::__m256i,
    third: std::arch::x86_64::__m256i,
    output: *mut u8,
) {
    use std::arch::x86_64::{
        _mm256_blendv_epi8, _mm256_permute2x128_si256, _mm256_setr_epi8, _mm256_shuffle_epi8,
        _mm256_storeu_si256,
    };
    // SAFETY: `output` は96バイトを書けることを呼び出し側が確かめている。
    unsafe {
        let shuffle0 = _mm256_setr_epi8(
            0, 11, 6, 1, 12, 7, 2, 13, 8, 3, 14, 9, 4, 15, 10, 5, 0, 11, 6, 1, 12, 7, 2, 13, 8, 3,
            14, 9, 4, 15, 10, 5,
        );
        let shuffle1 = _mm256_setr_epi8(
            5, 0, 11, 6, 1, 12, 7, 2, 13, 8, 3, 14, 9, 4, 15, 10, 5, 0, 11, 6, 1, 12, 7, 2, 13, 8,
            3, 14, 9, 4, 15, 10,
        );
        let shuffle2 = _mm256_setr_epi8(
            10, 5, 0, 11, 6, 1, 12, 7, 2, 13, 8, 3, 14, 9, 4, 15, 10, 5, 0, 11, 6, 1, 12, 7, 2, 13,
            8, 3, 14, 9, 4, 15,
        );
        let a = _mm256_shuffle_epi8(first, shuffle0);
        let b = _mm256_shuffle_epi8(second, shuffle1);
        let c = _mm256_shuffle_epi8(third, shuffle2);
        let mask0 = _mm256_setr_epi8(
            0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0,
            -1, 0, 0, -1, 0, 0,
        );
        let mask1 = _mm256_setr_epi8(
            0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0,
            0, -1, 0, 0, -1, 0,
        );
        let p0 = _mm256_blendv_epi8(_mm256_blendv_epi8(a, b, mask0), c, mask1);
        let p1 = _mm256_blendv_epi8(_mm256_blendv_epi8(b, c, mask0), a, mask1);
        let p2 = _mm256_blendv_epi8(_mm256_blendv_epi8(c, a, mask0), b, mask1);
        let out0 = _mm256_permute2x128_si256(p0, p1, 0x20);
        let out1 = _mm256_permute2x128_si256(p2, p0, 0x30);
        let out2 = _mm256_permute2x128_si256(p1, p2, 0x31);
        _mm256_storeu_si256(output.cast(), out0);
        _mm256_storeu_si256(output.add(32).cast(), out1);
        _mm256_storeu_si256(output.add(64).cast(), out2);
    }
}

/// 8画素分のR・G・B（各 `i32`、0〜255）を、R・G・Bの順に並んだ24バイトへ詰める。
///
/// `output` は24バイトを書けること。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[expect(
    unsafe_code,
    reason = "AVX2の組み込み関数の呼び出しだけに unsafe を使う"
)]
#[expect(
    clippy::cast_ptr_alignment,
    reason = "`u8` の並びを16バイトずつ読むことを呼び出し側が確かめている"
)]
pub(crate) unsafe fn store_rgb8(
    r: std::arch::x86_64::__m256i,
    g: std::arch::x86_64::__m256i,
    b: std::arch::x86_64::__m256i,
    output: *mut u8,
) {
    use std::arch::x86_64::{
        __m128i, _mm_cvtsi64_si128, _mm_cvtsi128_si64, _mm_or_si128, _mm_setr_epi8,
        _mm_shuffle_epi8, _mm_slli_si128, _mm_storel_epi64, _mm_storeu_si128,
    };
    // SAFETY: `output` は24バイトを書けることを呼び出し側が確かめている。
    unsafe {
        let h = narrow_i32_to_u8(r);
        let s = narrow_i32_to_u8(g);
        let v = narrow_i32_to_u8(b);
        // `narrow_i32_to_u8` は上位8バイトにも同じ値を複製するので、各チャンネルの下位8バイトだけを使う。
        let h = _mm_cvtsi64_si128(_mm_cvtsi128_si64(h));
        let hs = _mm_or_si128(h, _mm_slli_si128(s, 8));
        let zero = -128i8;
        let out0 = _mm_or_si128(
            _mm_shuffle_epi8(
                hs,
                _mm_setr_epi8(
                    0, 8, zero, 1, 9, zero, 2, 10, zero, 3, 11, zero, 4, 12, zero, 5,
                ),
            ),
            _mm_shuffle_epi8(
                v,
                _mm_setr_epi8(
                    zero, zero, 0, zero, zero, 1, zero, zero, 2, zero, zero, 3, zero, zero, 4, zero,
                ),
            ),
        );
        _mm_storeu_si128(output.cast::<__m128i>(), out0);
        let hs1 = _mm_shuffle_epi8(
            hs,
            _mm_setr_epi8(
                13, zero, 6, 14, zero, 7, 15, zero, zero, zero, zero, zero, zero, zero, zero, zero,
            ),
        );
        let v1 = _mm_shuffle_epi8(
            v,
            _mm_setr_epi8(
                zero, 5, zero, zero, 6, zero, zero, 7, zero, zero, zero, zero, zero, zero, zero,
                zero,
            ),
        );
        // SAFETY: `output` は24バイトを書けることを呼び出し側が確かめている。
        _mm_storel_epi64(output.add(16).cast::<__m128i>(), _mm_or_si128(hs1, v1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    #[expect(unsafe_code, reason = "AVX2の経路を検出してから呼ぶ")]
    fn the_rgb_group_of_32_is_split_into_three_channels() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut rgb = [0u8; 96];
        for k in 0..32 {
            rgb[k * 3] = k as u8;
            rgb[k * 3 + 1] = 100 + k as u8;
            rgb[k * 3 + 2] = 200 + k as u8;
        }
        // SAFETY: `rgb` は96バイトある。
        let (r, g, b) = unsafe { rgb32_to_u8(&rgb) };
        let mut channels = [[0u8; 32]; 3];
        // SAFETY: 各ベクトルは32バイトを持ち、書き込み先も32バイトある。
        unsafe {
            use std::arch::x86_64::_mm256_storeu_si256;
            _mm256_storeu_si256(channels[0].as_mut_ptr().cast(), r);
            _mm256_storeu_si256(channels[1].as_mut_ptr().cast(), g);
            _mm256_storeu_si256(channels[2].as_mut_ptr().cast(), b);
        }
        for k in 0..32 {
            assert_eq!(
                [channels[0][k], channels[1][k], channels[2][k]],
                [k as u8, 100 + k as u8, 200 + k as u8],
                "pixel {k}"
            );
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    #[expect(unsafe_code, reason = "AVX2の経路を検出してから呼ぶ")]
    fn the_rgb_group_is_split_into_three_channels() {
        if !std::arch::is_x86_feature_detected!("avx2") {
            return;
        }
        // 画素kにはチャンネルごとに異なる値 `(10*k, 10*k+1, 10*k+2)` を与える。
        let mut rgb = [0u8; 32];
        for k in 0..8 {
            rgb[k * 3] = (10 * k) as u8;
            rgb[k * 3 + 1] = (10 * k + 1) as u8;
            rgb[k * 3 + 2] = (10 * k + 2) as u8;
        }
        // SAFETY: `rgb` は32バイトある。
        let (r, g, b) = unsafe { rgb8_to_i32(&rgb) };
        let mut channels = [[0i32; 8]; 3];
        // SAFETY: 各ベクトルは8個の `i32` を持ち、書き込み先も8個ある。
        unsafe {
            use std::arch::x86_64::_mm256_storeu_si256;
            _mm256_storeu_si256(channels[0].as_mut_ptr().cast(), r);
            _mm256_storeu_si256(channels[1].as_mut_ptr().cast(), g);
            _mm256_storeu_si256(channels[2].as_mut_ptr().cast(), b);
        }
        for k in 0..8 {
            let expected = [10 * k as i32, 10 * k as i32 + 1, 10 * k as i32 + 2];
            let actual = [channels[0][k], channels[1][k], channels[2][k]];
            assert_eq!(actual, expected, "pixel {k}");
        }
    }
}
