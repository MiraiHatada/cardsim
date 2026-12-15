//! 相似変換の行列と `warp_affine` で写した画素の位置を手計算した値と照合する。

use cardsim_cv::geometry::{AffineConfig, estimate_affine_partial};
use cardsim_cv::imgproc::warp_affine;
use cardsim_cv::{Channels, Image8};

fn estimate(from: [[f32; 2]; 2], to: [[f32; 2]; 2]) -> cardsim_cv::geometry::SimilarityTransform {
    estimate_affine_partial(&from, &to, AffineConfig::default())
        .expect("two points give a model")
        .transform
}

#[test]
fn a_scaling_and_translation_moves_the_pixel_to_the_mapped_point() {
    // (0, 0) -> (3, 2)、(1, 0) -> (5, 2)：縦横2倍して (3, 2) だけ動かす。
    // 点 (1, 1) は (2*1+3, 2*1+2) = (5, 4) へ動く。
    let transform = estimate([[0.0, 0.0], [1.0, 0.0]], [[3.0, 2.0], [5.0, 2.0]]);
    let matrix = transform.matrix();
    assert_eq!(matrix, [2.0, 0.0, 3.0, 0.0, 2.0, 2.0]);
    assert_eq!(transform.apply([1.0, 1.0]), [5.0, 4.0]);
    let mut pixels = [0u8; 8 * 6];
    pixels[9] = 200;
    let image = Image8::new(&pixels, 8, 6, Channels::One).expect("a valid image");
    let warped = warp_affine(image, &matrix, 8, 6).expect("the matrix is finite");
    assert_eq!(warped.data()[4 * 8 + 5], 200);
}

#[test]
fn a_quarter_turn_and_translation_moves_the_pixel_to_the_mapped_point() {
    // (0, 0) -> (4, 1)、(1, 0) -> (4, 2)：行列 [0, -1, 4, 1, 0, 1]。
    // 点 (1, 2) は (0*1 - 2 + 4, 1*1 + 0*2 + 1) = (2, 2) へ動く。
    let transform = estimate([[0.0, 0.0], [1.0, 0.0]], [[4.0, 1.0], [4.0, 2.0]]);
    let matrix = transform.matrix();
    assert_eq!(matrix, [0.0, -1.0, 4.0, 1.0, 0.0, 1.0]);
    assert_eq!(transform.apply([1.0, 2.0]), [2.0, 2.0]);
    let mut pixels = [0u8; 6 * 5];
    pixels[2 * 6 + 1] = 180;
    let image = Image8::new(&pixels, 6, 5, Channels::One).expect("a valid image");
    let warped = warp_affine(image, &matrix, 6, 5).expect("the matrix is finite");
    assert_eq!(warped.data()[2 * 6 + 2], 180);
    for (index, &value) in warped.data().iter().enumerate() {
        if index != 2 * 6 + 2 {
            assert_eq!(value, 0, "pixel {index}");
        }
    }
}

#[test]
fn unusable_points_and_configurations_are_refused() {
    let good_from = [[0.0, 0.0], [1.0, 0.0]];
    let good_to = [[1.0, 0.0], [2.0, 0.0]];
    let config = AffineConfig::default();
    assert!(estimate_affine_partial(&good_from[..1], &good_to[..1], config).is_none());
    assert!(estimate_affine_partial(&good_from, &good_to[..1], config).is_none());
    assert!(estimate_affine_partial(&[[f32::NAN, 0.0], [1.0, 0.0]], &good_to, config).is_none());
    assert!(
        estimate_affine_partial(&good_from, &[[1.0, f32::INFINITY], [2.0, 0.0]], config).is_none()
    );
    for threshold in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        assert!(
            estimate_affine_partial(
                &good_from,
                &good_to,
                AffineConfig {
                    reproj_threshold: threshold,
                    ..config
                }
            )
            .is_none()
        );
    }
    for confidence in [f64::NAN, 0.0, 1.0, -0.5, 1.5, f64::INFINITY] {
        assert!(
            estimate_affine_partial(
                &good_from,
                &good_to,
                AffineConfig {
                    confidence,
                    ..config
                }
            )
            .is_none()
        );
    }
    // 入力の点がすべて同じ位置なら、どの2組からもモデルを求められない。
    let same = [[2.0, 3.0]; 3];
    let apart = [[0.0, 0.0], [5.0, 0.0], [0.0, 5.0]];
    assert!(estimate_affine_partial(&same[..2], &apart[..2], config).is_none());
    assert!(estimate_affine_partial(&same, &apart, config).is_none());
    // 異なる入力点が同じ出力点へ写ると倍率は0。
    assert!(estimate_affine_partial(&apart, &same, config).is_none());
    assert!(estimate_affine_partial(&good_from, &[[3.0, 4.0], [3.0, 4.0]], config).is_none());
}
