//! `absdiff` と `inRange` の、手で数えられる値。

use cardsim_cv::core::{absdiff, in_range};
use cardsim_cv::{Channels, Image8};

#[test]
fn absdiff_takes_the_size_of_the_difference() {
    let left = [10u8, 200, 5];
    let right = [3u8, 250, 5];
    let out = absdiff(
        Image8::new(&left, 3, 1, Channels::One).expect("the size matches"),
        Image8::new(&right, 3, 1, Channels::One).expect("the size matches"),
    )
    .expect("the shapes match");
    assert_eq!(out.data(), &[7, 50, 0]);
}

#[test]
fn inrange_keeps_the_pixels_inside_the_bounds_and_makes_255_or_0() {
    let data = [
        10, 20, 30, // ちょうど下限
        60, 70, 80, // 中
        100, 110, 120, // ちょうど上限
        101, 110, 120, // 上限の外
        9, 20, 30, // 下限の外
    ];
    let image = Image8::new(&data, 5, 1, Channels::Three).expect("the size matches");
    let out = in_range(image, [10, 20, 30], [100, 110, 120]).expect("three channels");
    assert_eq!(out.data(), &[255, 255, 255, 0, 0]);
    assert_eq!(out.channels(), Channels::One);
}

#[test]
fn a_different_shape_or_a_one_channel_image_is_refused() {
    let four = [0u8; 4];
    let six = [0u8; 6];
    assert!(
        absdiff(
            Image8::new(&four, 2, 2, Channels::One).expect("the size matches"),
            Image8::new(&six, 3, 2, Channels::One).expect("the size matches"),
        )
        .is_none()
    );
    let six_three = [0u8; 12];
    assert!(
        absdiff(
            Image8::new(&four, 2, 2, Channels::One).expect("the size matches"),
            Image8::new(&six_three, 2, 2, Channels::Three).expect("the size matches"),
        )
        .is_none()
    );
    assert!(
        in_range(
            Image8::new(&four, 2, 2, Channels::One).expect("x"),
            [0; 3],
            [0; 3]
        )
        .is_none()
    );
}
