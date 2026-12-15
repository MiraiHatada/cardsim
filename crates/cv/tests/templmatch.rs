//! `matchTemplate` の `TM_CCOEFF_NORMED` の、手で数えられる値。

use cardsim_cv::core::min_max_loc_f32;
use cardsim_cv::imgproc::{match_template, match_template_f32};
use cardsim_cv::{Channels, Image8, ImageF32};

fn gray(data: &[u8], width: usize, height: usize) -> Image8<'_> {
    Image8::new(data, width, height, Channels::One).expect("the size matches the pixels")
}

#[test]
fn a_template_cut_from_the_image_scores_one_at_that_place() {
    // 窓ごとに偏差が変わる画像にする。等差列だとどの窓も同じ偏差になり、
    // 切り出した位置を取り違えても1になる。見本は (x=2, y=0) から切り出した3×1。
    #[rustfmt::skip]
    let data: [u8; 36] = [
        10, 200,  40, 250,  90, 130,
       220,  30, 210,  60, 240,  80,
        50, 180,  70, 230,  20, 160,
       170,  60, 190,  10, 200, 100,
        30, 150, 110, 220,  40, 250,
       210,  90, 160,  50, 230, 120,
    ];
    let image = gray(&data, 6, 6);
    let template = gray(&data[2..5], 3, 1);
    let scores = match_template(image, template).expect("the template fits");
    assert_eq!((scores.width(), scores.height()), (4, 6));
    let score = |x: usize, y: usize| scores.data()[y * scores.width() + x];
    assert!((score(2, 0) - 1.0).abs() < 1e-6, "{}", score(2, 0));
    // xとyを取り違えると、見本を切り出した `(2, 0)` のスコアを読んでしまう。
    assert!((score(0, 2) - 1.0).abs() > 1e-3, "{}", score(0, 2));
}

#[test]
fn a_template_with_no_variance_scores_one_everywhere() {
    let data: Vec<u8> = (0..20).map(|value| value * 12).collect();
    let template = [40u8; 4];
    let scores = match_template(gray(&data, 5, 4), gray(&template, 2, 2)).expect("it fits");
    assert!(scores.data().iter().all(|&score| score == 1.0));
}

#[test]
fn a_flat_image_scores_zero_for_a_varied_template() {
    let data = [100u8; 20];
    let template = [0u8, 50, 100, 200];
    let scores = match_template(gray(&data, 5, 4), gray(&template, 2, 2)).expect("it fits");
    assert!(scores.data().iter().all(|&score| score == 0.0));
}

#[test]
fn the_same_input_gives_the_same_scores() {
    let data: Vec<u8> = (0..48).map(|value| (value * 13 % 253) as u8).collect();
    let template = gray(&data[7..13], 3, 2);
    let first = match_template(gray(&data, 8, 6), template).expect("it fits");
    let second = match_template(gray(&data, 8, 6), template).expect("it fits");
    assert_eq!(first, second);
}

#[test]
fn a_template_larger_than_the_image_is_refused() {
    let data = [0u8; 16];
    let larger = [0u8; 20];
    let tall = [0u8; 18];
    assert!(match_template(gray(&data, 4, 4), gray(&larger, 5, 4)).is_none());
    assert!(match_template(gray(&data, 4, 4), gray(&tall, 2, 9)).is_none());
    let three = [0u8; 4 * 4 * 3];
    let rgb = Image8::new(&three, 4, 4, Channels::Three).expect("a valid image");
    assert!(match_template(rgb, gray(&data[..4], 2, 2)).is_none());
    let floats = [0.0f32; 16];
    let template = [0.0f32; 10];
    assert!(
        match_template_f32(
            ImageF32::new(&floats, 4, 4).expect("a valid image"),
            ImageF32::new(&template, 5, 2).expect("a valid template")
        )
        .is_none()
    );
}

#[test]
fn the_best_score_is_the_position_of_the_embedded_template() {
    #[rustfmt::skip]
    let data: [u8; 36] = [
        10, 200,  40, 250,  90, 130,
       220,  30, 210,  60, 240,  80,
        50, 180,  70, 230,  20, 160,
       170,  60, 190,  10, 200, 100,
        30, 150, 110, 220,  40, 250,
       210,  90, 160,  50, 230, 120,
    ];
    let scores =
        match_template(gray(&data, 6, 6), gray(&data[2..5], 3, 1)).expect("the template fits");
    let best = min_max_loc_f32(scores.view()).expect("cv finds the extremes");
    assert_eq!((best.max_x, best.max_y), (2, 0));
    assert!((best.max - 1.0).abs() < 1e-6, "{}", best.max);
}
