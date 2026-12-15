//! 既知の2枚の画像から、画素ごとのベクトルの大きさを確かめる。

use cardsim_cv::ImageF32;
use cardsim_cv::core::magnitude;

#[test]
fn the_magnitude_is_the_length_of_each_vector() {
    // (3, 4) と (-3, -4) の長さは5、(0, 0) は0、(1.5, 2) は2.5。
    let x = [3.0f32, 0.0, -3.0, 1.5];
    let y = [4.0, 0.0, -4.0, 2.0];
    let image = magnitude(
        ImageF32::new(&x, 2, 2).expect("a valid image"),
        ImageF32::new(&y, 2, 2).expect("a valid image"),
    )
    .expect("cv takes the magnitude");
    assert_eq!(image.data(), &[5.0, 0.0, 5.0, 2.5]);
}

#[test]
fn different_shapes_are_refused() {
    let x = [0.0f32; 4];
    let y = [0.0f32; 3];
    assert!(
        magnitude(
            ImageF32::new(&x, 2, 2).expect("a valid image"),
            ImageF32::new(&y, 3, 1).expect("a valid image"),
        )
        .is_none()
    );
}
