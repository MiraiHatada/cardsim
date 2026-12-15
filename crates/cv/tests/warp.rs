//! `warpAffine`（`INTER_LINEAR`、端は0）の、手で数えられる値。

use cardsim_cv::imgproc::warp_affine;
use cardsim_cv::{Channels, Image8};

fn gray(data: &[u8], width: usize, height: usize) -> Image8<'_> {
    Image8::new(data, width, height, Channels::One).expect("the size matches the pixels")
}

#[test]
fn the_identity_matrix_copies_the_pixels() {
    let data = [0u8, 10, 20, 30, 40, 50];
    let out = warp_affine(gray(&data, 3, 2), &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0], 3, 2)
        .expect("the matrix is finite");
    assert_eq!(out.data(), &data);
}

#[test]
fn a_one_pixel_shift_leaves_the_edge_black() {
    // 元の点を右へ1画素ずらす。出力の `(0, y)` は元の画像の外なので0、`x >= 1` は元の `x-1`。
    let data = [0u8, 10, 20, 30, 40, 50, 60, 70, 80];
    let out = warp_affine(gray(&data, 3, 3), &[1.0, 0.0, 1.0, 0.0, 1.0, 0.0], 3, 3)
        .expect("the matrix is finite");
    assert_eq!(out.data(), &[0, 0, 10, 0, 30, 40, 0, 60, 70]);
}

#[test]
fn a_three_channel_image_keeps_its_channels() {
    let data = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let image = Image8::new(&data, 2, 2, Channels::Three).expect("the size matches");
    let out =
        warp_affine(image, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0], 2, 2).expect("the matrix is finite");
    assert_eq!(out.data(), &data);
    assert_eq!((out.width(), out.height(), out.channels_count()), (2, 2, 3));
}

#[test]
fn a_matrix_that_is_not_finite_or_an_empty_size_is_refused() {
    let data = [0u8; 4];
    assert!(
        warp_affine(
            gray(&data, 2, 2),
            &[f64::NAN, 0.0, 0.0, 0.0, 1.0, 0.0],
            2,
            2
        )
        .is_none()
    );
    assert!(
        warp_affine(
            gray(&data, 2, 2),
            &[f64::INFINITY, 0.0, 0.0, 0.0, 1.0, 0.0],
            2,
            2
        )
        .is_none()
    );
    assert!(warp_affine(gray(&data, 2, 2), &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 2).is_none());
    assert!(
        warp_affine(
            gray(&data, 2, 2),
            &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            usize::MAX,
            2
        )
        .is_none()
    );
}
