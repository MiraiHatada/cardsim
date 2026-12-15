//! 既知の画素の並びから、最小値と最大値およびその位置を確かめる。

use cardsim_cv::core::{min_max_loc, min_max_loc_f32};
use cardsim_cv::{Channels, Image8, ImageF32};

#[test]
fn the_first_of_equal_extremes_wins() {
    // 最大値9は `(1, 0)` と `(1, 1)` にある。行優先で先に見つかるのは `(1, 0)`。
    let pixels = [
        1u8, 9, 2, //
        3, 9, 5, //
        4, 0, 6,
    ];
    let image = Image8::new(&pixels, 3, 3, Channels::One).expect("a valid image");
    let result = min_max_loc(image).expect("cv finds the extremes");
    assert_eq!((result.min, result.min_x, result.min_y), (0.0, 1, 2));
    assert_eq!((result.max, result.max_x, result.max_y), (9.0, 1, 0));
}

#[test]
fn a_single_pixel_is_both_extremes() {
    let pixels = [42u8];
    let image = Image8::new(&pixels, 1, 1, Channels::One).expect("a valid image");
    let result = min_max_loc(image).expect("cv finds the extremes");
    assert_eq!((result.min, result.min_x, result.min_y), (42.0, 0, 0));
    assert_eq!((result.max, result.max_x, result.max_y), (42.0, 0, 0));
}

#[test]
fn float_values_keep_the_first_position() {
    let pixels = [-1.5f32, 2.0, 2.0, -3.0];
    let image = ImageF32::new(&pixels, 2, 2).expect("a valid image");
    let result = min_max_loc_f32(image).expect("cv finds the extremes");
    assert_eq!((result.min, result.min_x, result.min_y), (-3.0, 1, 1));
    assert_eq!((result.max, result.max_x, result.max_y), (2.0, 1, 0));
}

#[test]
fn three_channels_are_refused() {
    let pixels = [0u8; 12];
    let image = Image8::new(&pixels, 2, 2, Channels::Three).expect("a valid image");
    assert!(min_max_loc(image).is_none());
}
