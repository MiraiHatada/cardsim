//! 公式の絵の代わりに使う合成の模様。

use image::{Rgb, RgbImage};

/// 公式画像と同じ大きさ。
pub(crate) const OFFICIAL: (u32, u32) = (530, 687);

/// `seed` で決まる模様。大きさと濃さの違う矩形を重ね、特徴点がたくさん取れるようにする。
pub(crate) fn pattern(seed: u64) -> RgbImage {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = move |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % bound
    };
    let mut image = RgbImage::from_pixel(OFFICIAL.0, OFFICIAL.1, Rgb([128, 128, 128]));
    for _ in 0..900 {
        let (w, h) = (6 + next(40) as u32, 6 + next(40) as u32);
        let (x0, y0) = (next(520) as u32, next(680) as u32);
        let colour = Rgb([next(256) as u8, next(256) as u8, next(256) as u8]);
        for y in y0..(y0 + h).min(OFFICIAL.1) {
            for x in x0..(x0 + w).min(OFFICIAL.0) {
                image.put_pixel(x, y, colour);
            }
        }
    }
    image
}
