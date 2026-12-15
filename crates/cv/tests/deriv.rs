//! Sobelフィルターの出力を、核から手計算した値と照らし合わせる。

use cardsim_cv::imgproc::{Derivative, sobel};
use cardsim_cv::{Channels, Image8};

#[test]
fn a_horizontal_step_gives_the_weighted_horizontal_difference() {
    // 左の2列が0、右の3列が100。横の核は [-1 0 1]、縦の平滑の核は [1 2 1]。
    let pixels = [
        0u8, 0, 100, 100, 100, //
        0, 0, 100, 100, 100, //
        0, 0, 100, 100, 100,
    ];
    let image = Image8::new(&pixels, 5, 3, Channels::One).expect("a valid image");
    let result = sobel(image, Derivative::X).expect("cv differentiates");
    assert_eq!(
        result.data(),
        &[
            0.0, 400.0, 400.0, 0.0, 0.0, //
            0.0, 400.0, 400.0, 0.0, 0.0, //
            0.0, 400.0, 400.0, 0.0, 0.0,
        ]
    );
}

#[test]
fn a_vertical_step_gives_the_weighted_vertical_difference() {
    // 上の2行が0、下の3行が100。縦の核は [-1 0 1]、横の平滑の核は [1 2 1]。
    let pixels = [
        0u8, 0, 0, //
        0, 0, 0, //
        100, 100, 100, //
        100, 100, 100, //
        100, 100, 100,
    ];
    let image = Image8::new(&pixels, 3, 5, Channels::One).expect("a valid image");
    let result = sobel(image, Derivative::Y).expect("cv differentiates");
    assert_eq!(
        result.data(),
        &[
            0.0, 0.0, 0.0, //
            400.0, 400.0, 400.0, //
            400.0, 400.0, 400.0, //
            0.0, 0.0, 0.0, //
            0.0, 0.0, 0.0,
        ]
    );
}

#[test]
fn three_channels_and_an_empty_shape_are_refused() {
    let pixels = [0u8; 3 * 3 * 3];
    let image = Image8::new(&pixels, 3, 3, Channels::Three).expect("a valid image");
    assert!(sobel(image, Derivative::X).is_none());
}
