//! `remap`（`INTER_LINEAR`、端は複製）の、手で数えられる値。

use cardsim_cv::imgproc::remap;
use cardsim_cv::{Channels, Image8, ImageF32};

/// 3×2のRGB。画素 `(x, y)` の赤は `y*30 + x*10`、緑は赤 + 1、青は赤 + 2。
fn picture() -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..2u8 {
        for x in 0..3u8 {
            let red = y * 30 + x * 10;
            data.extend([red, red + 1, red + 2]);
        }
    }
    data
}

fn pull(points: &[(f32, f32)]) -> Vec<u8> {
    let data = picture();
    let image = Image8::rgb(&data, 3, 2).expect("the size matches the pixels");
    let (xs, ys): (Vec<f32>, Vec<f32>) = points.iter().copied().unzip();
    let out = remap(
        image,
        ImageF32::new(&xs, points.len(), 1).expect("one row"),
        ImageF32::new(&ys, points.len(), 1).expect("one row"),
    )
    .expect("the maps are the same size");
    out.data().as_chunks::<3>().0.iter().map(|p| p[0]).collect()
}

#[test]
fn a_point_on_a_pixel_takes_that_pixel() {
    assert_eq!(pull(&[(0.0, 0.0), (2.0, 0.0), (1.0, 1.0)]), [0, 20, 40]);
}

#[test]
fn a_point_between_pixels_is_a_bilinear_mix() {
    // `(0.5, 0.5)` は4画素の値0・10・30・40の平均で20。
    // `(0.25, 0.0)` は0と10を3:1で補間した2.5。偶数丸めではなく四捨五入なので3。
    assert_eq!(pull(&[(0.5, 0.5), (0.25, 0.0)]), [20, 3]);
}

#[test]
fn a_point_outside_the_image_takes_the_edge() {
    assert_eq!(
        pull(&[
            (-5.0, 0.0),
            (10.0, 0.0),
            (1.0, 7.0),
            (-1.0, -1.0),
            (1e4, 1e4)
        ]),
        [0, 20, 40, 0, 50]
    );
}

#[test]
fn a_point_that_does_not_fit_the_fixed_point_takes_the_top_left_pixel() {
    // 32倍が `i32` に収まらない座標と有限でない座標は、右下の外でも左上の画素になる（OpenCVと同じ）。
    assert_eq!(pull(&[(f32::NAN, f32::INFINITY), (1e9, 1e9)]), [0, 0]);
}

#[test]
fn a_gray_image_or_mismatched_maps_are_refused() {
    let data = picture();
    let image = Image8::rgb(&data, 3, 2).expect("the size matches");
    let gray = Image8::new(&data[..6], 3, 2, Channels::One).expect("the size matches");
    let one = [0.0f32];
    let two = [0.0f32; 2];
    let single = ImageF32::new(&one, 1, 1).expect("one value");
    let pair = ImageF32::new(&two, 2, 1).expect("two values");
    assert!(remap(gray, single, single).is_none());
    assert!(remap(image, single, pair).is_none());
    let wide = vec![0.0f32; 40_000];
    let huge = ImageF32::new(&wide, 40_000, 1).expect("a wide row");
    assert!(remap(image, huge, huge).is_none());
}

#[test]
fn a_one_pixel_image_is_copied_everywhere() {
    let data = [7u8, 8, 9];
    let image = Image8::rgb(&data, 1, 1).expect("one pixel");
    let xs = [-3.0f32, 0.5, 100.0];
    let ys = [0.0f32, 0.5, -100.0];
    let out = remap(
        image,
        ImageF32::new(&xs, 3, 1).expect("a row"),
        ImageF32::new(&ys, 3, 1).expect("a row"),
    )
    .expect("the maps match");
    assert_eq!(out.data(), &[7, 8, 9, 7, 8, 9, 7, 8, 9]);
}
