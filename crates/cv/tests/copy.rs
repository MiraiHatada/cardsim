//! 2×2の画像に余白を付け、手で求めた画素値と照らし合わせる。

use cardsim_cv::core::{Border, copy_make_border};
use cardsim_cv::{Channels, Image8};

#[test]
fn replicate_repeats_the_edge_pixels() {
    let pixels = [1u8, 2, 3, 4];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    let result = copy_make_border(image, 1, 1, 1, 1, Border::Replicate).expect("cv pads");
    assert_eq!(
        result.data(),
        &[
            1, 1, 2, 2, //
            1, 1, 2, 2, //
            3, 3, 4, 4, //
            3, 3, 4, 4,
        ]
    );
}

#[test]
fn the_constant_border_is_zero() {
    let pixels = [1u8, 2, 3, 4];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    let result = copy_make_border(image, 1, 1, 1, 1, Border::ConstantZero).expect("cv pads");
    assert_eq!(
        result.data(),
        &[
            0, 0, 0, 0, //
            0, 1, 2, 0, //
            0, 3, 4, 0, //
            0, 0, 0, 0,
        ]
    );
}

#[test]
fn borders_too_large_to_allocate_are_refused() {
    let pixels = [1u8, 2, 3];
    let image = Image8::new(&pixels, 1, 1, Channels::Three).expect("a valid image");
    assert!(copy_make_border(image, 0, 0, 1 << 61, 1 << 61, Border::Replicate).is_none());
    assert!(copy_make_border(image, 1 << 62, 1 << 62, 0, 0, Border::ConstantZero).is_none());
}

#[test]
fn three_channels_are_copied_together() {
    let pixels = [1u8, 2, 3, 4, 5, 6];
    let image = Image8::new(&pixels, 2, 1, Channels::Three).expect("a valid image");
    let result = copy_make_border(image, 1, 0, 1, 0, Border::Replicate).expect("cv pads");
    assert_eq!(
        result.data(),
        &[
            1, 2, 3, 1, 2, 3, 4, 5, 6, //
            1, 2, 3, 1, 2, 3, 4, 5, 6,
        ]
    );
}
