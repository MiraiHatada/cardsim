//! `resize` の、OpenCVなしで手で数えられる値。
//!
//! 期待値はOpenCVの手順（面積の平均、2×2は和に2を足して2ビット右へずらす丸め、3次畳み込みは4つの画素の重み）から
//! 手で計算した。

use cardsim_cv::imgproc::{Interpolation, resize};
use cardsim_cv::{Channels, Image8};

fn gray(data: &[u8], width: usize, height: usize) -> Image8<'_> {
    Image8::new(data, width, height, Channels::One).expect("the size matches the pixels")
}

#[test]
fn a_flat_image_stays_flat_under_every_resize() {
    for (width, height) in [(1, 1), (7, 5), (64, 48)] {
        let data = vec![93u8; width * height];
        for (to_width, to_height) in [(1, 1), (3, 2), (16, 16), (width * 2, height * 3), (5, 9)] {
            for interpolation in [Interpolation::Area, Interpolation::Cubic] {
                let out = resize(
                    gray(&data, width, height),
                    to_width,
                    to_height,
                    interpolation,
                )
                .expect("the size is not empty");
                assert!(
                    out.data().iter().all(|&value| value == 93),
                    "{width}x{height} -> {to_width}x{to_height} {interpolation:?}"
                );
            }
        }
    }
}

#[test]
fn a_two_by_two_block_is_averaged_with_the_opencv_rounding() {
    // 2×2の和に2を足して2ビット右へずらす。和5は (5+2)>>2 = 1、和10は (10+2)>>2 = 3。
    let data = [0u8, 1, 1, 3];
    let out = resize(gray(&data, 2, 2), 1, 1, Interpolation::Area).expect("one pixel");
    assert_eq!(out.data(), &[1]);
    let data = [1u8, 2, 3, 4];
    let out = resize(gray(&data, 2, 2), 1, 1, Interpolation::Area).expect("one pixel");
    assert_eq!(out.data(), &[3]);
}

#[test]
fn a_three_by_three_block_divides_by_nine() {
    // 和45、面積9、45 * (1/9) = 5。
    let data: [u8; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    let out = resize(gray(&data, 3, 3), 1, 1, Interpolation::Area).expect("one pixel");
    assert_eq!(out.data(), &[5]);
}

#[test]
fn a_half_size_area_resize_averages_each_block() {
    // 4×4を2×2に。各2×2の和は2で、(2+2)>>2 = 1。
    let mut data = [0u8; 16];
    for (index, value) in data.iter_mut().enumerate() {
        *value = (index % 2) as u8;
    }
    let out = resize(gray(&data, 4, 4), 2, 2, Interpolation::Area).expect("four pixels");
    assert_eq!(out.data(), &[1, 1, 1, 1]);
}

#[test]
fn the_cubic_weights_spread_one_bright_pixel() {
    // 8画素を半分に縮める。位置は `2dx + 0.5` なので、端数はいつも0.5。
    // 端数0.5の重みは[-0.09375, 0.59375, 0.59375, -0.09375]。
    // 明るい画素は添字2に置く。第2の重みで読む出力は0.59375*100 = 59.375で59になり、負の重みで読む出力は0になる。
    let mut data = [0u8; 8];
    data[2] = 100;
    let out = resize(gray(&data, 8, 1), 4, 1, Interpolation::Cubic).expect("four pixels");
    assert_eq!(out.data(), &[0, 59, 0, 0]);
}

#[test]
fn the_output_keeps_the_size_and_the_channels() {
    let data = vec![7u8; 4 * 3 * 3];
    let image = Image8::new(&data, 4, 3, Channels::Three).expect("the size matches");
    let out = resize(image, 2, 5, Interpolation::Area).expect("the size is not empty");
    assert_eq!((out.width(), out.height(), out.channels_count()), (2, 5, 3));
    assert_eq!(out.data().len(), 2 * 5 * 3);
    assert!(out.data().iter().all(|&value| value == 7));
}

#[test]
fn a_size_of_zero_or_a_mismatched_shape_is_refused() {
    let data = [0u8; 4];
    assert!(resize(gray(&data, 2, 2), 0, 2, Interpolation::Area).is_none());
    assert!(resize(gray(&data, 2, 2), 2, 0, Interpolation::Cubic).is_none());
    assert!(resize(gray(&data, 2, 2), usize::MAX, 2, Interpolation::Area).is_none());
    assert!(
        resize(
            gray(&data, 2, 2),
            2,
            isize::MAX as usize / 2,
            Interpolation::Cubic
        )
        .is_none()
    );
    assert!(Image8::new(&data, 3, 2, Channels::One).is_none());
}

#[test]
fn averaging_a_block_too_large_for_an_i32_sum_keeps_the_value() {
    // 2903×2903画素の255を足すと2,148,989,295で、`i32` に収まらない。
    let side = 2903;
    let white = vec![255u8; side * side];
    let resized = resize(gray(&white, side, side), 1, 1, Interpolation::Area).expect("cv resizes");
    assert_eq!(resized.data(), &[255]);
}
