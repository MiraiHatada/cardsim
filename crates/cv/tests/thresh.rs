//! 既知の画素値から、二値化の結果と返される閾値を確かめる。

use cardsim_cv::imgproc::{ThresholdKind, threshold};
use cardsim_cv::{Channels, Image8};

#[test]
fn otsu_splits_two_humps_at_the_lower_hump() {
    // 40が4画素、200が4画素。閾値が40から199までならクラス間分散は等しく最大になり、最小の閾値40を選ぶ。
    let pixels = [40u8, 40, 40, 40, 200, 200, 200, 200];
    let image = Image8::new(&pixels, 4, 2, Channels::One).expect("a valid image");
    let result = threshold(image, 0.0, 255.0, ThresholdKind::Binary, true).expect("cv thresholds");
    assert_eq!(result.threshold, 40.0);
    assert_eq!(result.image.data(), &[0, 0, 0, 0, 255, 255, 255, 255]);
}

#[test]
fn the_threshold_is_inclusive_for_the_inverse() {
    // 閾値127に等しい画素は `Binary` では0、`BinaryInv` では指定した最大値200になる。
    let pixels = [0u8, 127, 128, 127];
    let image = Image8::new(&pixels, 4, 1, Channels::One).expect("a valid image");
    let binary =
        threshold(image, 127.0, 255.0, ThresholdKind::Binary, false).expect("cv thresholds");
    assert_eq!(binary.threshold, 127.0);
    assert_eq!(binary.image.data(), &[0, 0, 255, 0]);
    let inverse =
        threshold(image, 127.0, 200.0, ThresholdKind::BinaryInv, false).expect("cv thresholds");
    assert_eq!(inverse.image.data(), &[200, 200, 0, 200]);
}

#[test]
fn a_threshold_outside_the_values_sets_the_whole_image() {
    let pixels = [0u8, 1, 2, 3];
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    let below = threshold(image, -1.0, 100.0, ThresholdKind::Binary, false).expect("cv thresholds");
    assert_eq!(below.image.data(), &[100, 100, 100, 100]);
    let above =
        threshold(image, 255.0, 100.0, ThresholdKind::Binary, false).expect("cv thresholds");
    assert_eq!(above.image.data(), &[0, 0, 0, 0]);
}

#[test]
fn values_that_do_not_round_into_an_int_are_refused() {
    // OpenCVは閾値と最大値を `int` に丸める。変換できない値は受け付けない。
    let pixels = [0u8, 127, 128, 255];
    let image = Image8::new(&pixels, 4, 1, Channels::One).expect("a valid image");
    for (value, max) in [
        (f64::INFINITY, 255.0),
        (f64::NAN, 255.0),
        (1e300, 255.0),
        (127.0, 1e300),
        (127.0, f64::NEG_INFINITY),
    ] {
        assert!(
            threshold(image, value, max, ThresholdKind::Binary, false).is_none(),
            "{value} {max}"
        );
    }
    assert!(threshold(image, 127.0, 255.0, ThresholdKind::Binary, false).is_some());
}

#[test]
fn a_three_channel_image_is_refused() {
    let pixels = [0u8; 12];
    let image = Image8::new(&pixels, 2, 2, Channels::Three).expect("a valid image");
    assert!(threshold(image, 127.0, 255.0, ThresholdKind::Binary, false).is_none());
}

#[test]
fn otsu_ignores_the_threshold_it_does_not_use() {
    // Otsuのときは渡した閾値を使わないので、最大値だけを確かめる。
    let pixels = [40u8, 40, 40, 40, 200, 200, 200, 200];
    let image = Image8::new(&pixels, 4, 2, Channels::One).expect("a valid image");
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
        let result = threshold(image, value, 255.0, ThresholdKind::Binary, true)
            .expect("Otsu does not look at the threshold");
        assert_eq!(result.threshold, 40.0, "{value}");
    }
    // 最大値はOtsuでも使うので、丸められない値は受け付けない。
    assert!(threshold(image, f64::NAN, 1e300, ThresholdKind::Binary, true).is_none());
    assert!(threshold(image, 0.0, f64::NAN, ThresholdKind::Binary, true).is_none());
}
