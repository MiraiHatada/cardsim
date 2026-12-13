//! `cvtColor` のRGBから灰色（`COLOR_RGB2GRAY`）とHSV（`COLOR_RGB2HSV`）の、手で数えた値。
//!
//! 期待値はOpenCVの固定小数点の係数（灰色はBT.601の15ビットと14ビット、HSVは12ビットの除算表）から手で計算した。

use cardsim_cv::imgproc::{gray_from_rgb8, rgb_to_gray8, rgb_to_hsv8};

#[test]
fn the_three_primaries_become_the_bt601_gray_values() {
    // R: (9798*255 + 16384) >> 15 = 76、G: (19235*255 + 16384) >> 15 = 150、
    // B: (3735*255 + 16384) >> 15 = 29。
    let gray = rgb_to_gray8(&[255, 0, 0, 0, 255, 0, 0, 0, 255], 3, 1).expect("three pixels");
    assert_eq!(gray, vec![76, 150, 29]);
    // 3つの係数の和は `1 << 15`。128は128.5の切り捨てで128。
    let gray = rgb_to_gray8(&[128, 128, 128], 1, 1).expect("one pixel");
    assert_eq!(gray, vec![128]);
    let gray = rgb_to_gray8(&[0, 0, 0, 255, 255, 255], 2, 1).expect("two pixels");
    assert_eq!(gray, vec![0, 255]);
}

#[test]
fn the_primaries_become_the_fourteen_bit_gray_values() {
    // R: (4899*255 + 8192) >> 14 = 76、G: (9617*255 + 8192) >> 14 = 150、
    // B: (1868*255 + 8192) >> 14 = 29。
    let gray = gray_from_rgb8(&[255, 0, 0, 0, 255, 0, 0, 0, 255], 3, 1).expect("three pixels");
    assert_eq!(gray, vec![76.0, 150.0, 29.0]);
}

#[test]
fn the_primaries_and_the_ends_of_value_become_hsv() {
    let hsv = rgb_to_hsv8(
        &[
            255, 0, 0, // 赤
            0, 255, 0, // 緑
            0, 0, 255, // 青
            255, 255, 255, // 白
            0, 0, 0, // 黒
        ],
        5,
        1,
    )
    .expect("five pixels");
    assert_eq!(
        hsv,
        vec![
            0, 255, 255, // 赤：H 0、S 255、V 255
            60, 255, 255, // 緑：H 60
            120, 255, 255, // 青：H 120
            0, 0, 255, // 白：S 0
            0, 0, 0, // 黒
        ]
    );
}

#[test]
fn a_mixed_color_uses_the_division_tables() {
    // V 128、S = (96*8160 + 2048) >> 12 = 191、H = (32*1280 + 2048) >> 12 = 10。
    let hsv = rgb_to_hsv8(&[128, 64, 32], 1, 1).expect("one pixel");
    assert_eq!(hsv, vec![10, 191, 128]);
}

#[test]
fn a_shape_that_does_not_match_the_size_is_refused() {
    assert!(rgb_to_gray8(&[0, 0, 0], 2, 1).is_none());
    assert!(rgb_to_hsv8(&[0, 0], 1, 1).is_none());
    assert!(rgb_to_gray8(&[], 0, 0).is_none());
    assert!(gray_from_rgb8(&[0, 0, 0], 2, 1).is_none());
}
