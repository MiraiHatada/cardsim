//! `cvtColor` のRGBから灰色（`COLOR_RGB2GRAY`）とHSV（`COLOR_RGB2HSV`）の、手で数えた値。
//!
//! 期待値はOpenCVの固定小数点の係数（灰色はBT.601の15ビット、HSVは12ビットの除算表）から手で計算した。

use cardsim_cv::Image8;
use cardsim_cv::imgproc::{rgb_to_gray, rgb_to_hsv};

#[test]
fn the_three_primaries_become_the_bt601_gray_values() {
    // R: (9798*255 + 16384) >> 15 = 76、G: (19235*255 + 16384) >> 15 = 150、
    // B: (3735*255 + 16384) >> 15 = 29。
    let pixels = [255, 0, 0, 0, 255, 0, 0, 0, 255];
    let gray =
        rgb_to_gray(Image8::rgb(&pixels, 3, 1).expect("three pixels")).expect("three channels");
    assert_eq!(gray.data(), &[76, 150, 29]);
    // 3つの係数の和は `1 << 15`。128は128.5の切り捨てで128。
    let gray = rgb_to_gray(Image8::rgb(&[128, 128, 128], 1, 1).expect("one pixel"))
        .expect("three channels");
    assert_eq!(gray.data(), &[128]);
    let gray = rgb_to_gray(Image8::rgb(&[0, 0, 0, 255, 255, 255], 2, 1).expect("two pixels"))
        .expect("three channels");
    assert_eq!(gray.data(), &[0, 255]);
}

#[test]
fn the_fifteen_bit_blue_end_differs_from_the_fourteen_bit_value() {
    // 14ビットの係数 (1868*250 + 8192) >> 14 = 29、15ビットの係数 (3735*250 + 16384) >> 15 = 28。
    let gray =
        rgb_to_gray(Image8::rgb(&[0, 0, 250], 1, 1).expect("one pixel")).expect("three channels");
    assert_eq!(gray.data(), &[28]);
}

#[test]
fn the_primaries_and_the_ends_of_value_become_hsv() {
    let pixels = [
        255, 0, 0, // 赤
        0, 255, 0, // 緑
        0, 0, 255, // 青
        255, 255, 255, // 白
        0, 0, 0, // 黒
    ];
    let hsv = rgb_to_hsv(Image8::rgb(&pixels, 5, 1).expect("five pixels")).expect("three channels");
    assert_eq!(
        hsv.data(),
        &[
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
    let hsv =
        rgb_to_hsv(Image8::rgb(&[128, 64, 32], 1, 1).expect("one pixel")).expect("three channels");
    assert_eq!(hsv.data(), &[10, 191, 128]);
}

#[test]
fn a_shape_that_does_not_match_the_size_is_refused() {
    let gray = Image8::gray(&[1, 2, 3], 3, 1).expect("three pixels");
    assert!(rgb_to_gray(gray).is_none());
    assert!(rgb_to_hsv(gray).is_none());
    assert!(Image8::rgb(&[], 0, 0).is_none());
}
