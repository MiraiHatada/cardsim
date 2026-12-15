//! 手で求めた核の形と、収縮・膨張・クロージングの結果を確かめる。

use cardsim_cv::imgproc::{
    Kernel, Morphology, StructuringShape, dilate, erode, get_structuring_element, morphology_ex,
};
use cardsim_cv::{Channels, Image8};

#[test]
fn a_point_becomes_the_kernel_and_disappears_again() {
    let mut pixels = [0u8; 25];
    pixels[12] = 255;
    let image = Image8::new(&pixels, 5, 5, Channels::One).expect("a valid image");
    let kernel = Kernel::rect(3, 3).expect("a valid kernel");
    let grown = dilate(image, &kernel).expect("cv dilates");
    for y in 1..4 {
        for x in 1..4 {
            assert_eq!(grown.data()[y * 5 + x], 255, "dilate at ({x}, {y})");
        }
    }
    assert_eq!(grown.data()[0], 0);
    let shrunk = erode(grown.view(), &kernel).expect("cv erodes");
    for (index, &value) in shrunk.data().iter().enumerate() {
        let expected = if index == 12 { 255 } else { 0 };
        assert_eq!(value, expected, "erode at {index}");
    }
}

#[test]
fn closing_fills_a_one_pixel_hole() {
    let mut pixels = [255u8; 25];
    pixels[12] = 0;
    let image = Image8::new(&pixels, 5, 5, Channels::One).expect("a valid image");
    let kernel = Kernel::rect(3, 3).expect("a valid kernel");
    let closed = morphology_ex(image, &kernel, Morphology::Close).expect("cv closes");
    assert!(closed.data().iter().all(|&value| value == 255));
}

#[test]
fn the_ellipses_have_the_hand_counted_rows() {
    let five = get_structuring_element(StructuringShape::Ellipse, 5, 5).expect("a valid element");
    assert_eq!(
        five.values(),
        &[
            0, 0, 1, 0, 0, //
            1, 1, 1, 1, 1, //
            1, 1, 1, 1, 1, //
            1, 1, 1, 1, 1, //
            0, 0, 1, 0, 0,
        ]
    );
    let seven = get_structuring_element(StructuringShape::Ellipse, 7, 7).expect("a valid element");
    assert_eq!(
        seven.values(),
        &[
            0, 0, 0, 1, 0, 0, 0, //
            0, 1, 1, 1, 1, 1, 0, //
            1, 1, 1, 1, 1, 1, 1, //
            1, 1, 1, 1, 1, 1, 1, //
            1, 1, 1, 1, 1, 1, 1, //
            0, 1, 1, 1, 1, 1, 0, //
            0, 0, 0, 1, 0, 0, 0,
        ]
    );
}

#[test]
fn kernels_too_large_to_allocate_are_refused() {
    assert!(Kernel::rect(usize::MAX, 1).is_none());
    assert!(Kernel::rect(1 << 40, 1 << 40).is_none());
    assert!(get_structuring_element(StructuringShape::Rect, usize::MAX, 1).is_none());
    assert!(get_structuring_element(StructuringShape::Ellipse, usize::MAX, 1).is_none());
}

#[test]
fn elements_beyond_the_opencv_int_range_are_refused() {
    // 半径の二乗が64ビットの `usize` に収まらない大きさ（`height / 2 = 2^32`）。
    assert!(get_structuring_element(StructuringShape::Ellipse, 1, (1usize << 33) + 1).is_none());
    // 画素数が `i32::MAX` を超える大きさ（`46_341 * 46_341 = 2_147_488_281`）。
    assert!(get_structuring_element(StructuringShape::Rect, 46_341, 46_341).is_none());
    assert!(get_structuring_element(StructuringShape::Ellipse, 46_341, 46_341).is_none());
    // 画素数は収まるが、OpenCV の `int` の半径の二乗（`46_341 * 46_341`）が収まらない縦長の楕円。
    assert!(get_structuring_element(StructuringShape::Ellipse, 3, 92_683).is_none());
    // 同じ大きさでも矩形は半径を使わないので作れ、半径の二乗が収まる楕円も作れる。
    assert!(get_structuring_element(StructuringShape::Rect, 3, 92_683).is_some());
    assert!(get_structuring_element(StructuringShape::Ellipse, 3, 92_681).is_some());
}

#[test]
fn rectangles_are_all_ones_and_even_sizes_are_refused() {
    let kernel = get_structuring_element(StructuringShape::Rect, 3, 5).expect("a valid element");
    assert_eq!(kernel.values(), &[1; 15]);
    assert!(get_structuring_element(StructuringShape::Rect, 4, 3).is_none());
    assert!(get_structuring_element(StructuringShape::Rect, 0, 3).is_none());
    assert!(Kernel::rect(0, 3).is_none());
}

#[test]
fn morphological_filters_refuse_a_three_channel_image() {
    let pixels = [0u8; 12];
    let image = Image8::new(&pixels, 2, 2, Channels::Three).expect("a valid image");
    let kernel = Kernel::rect(1, 1).expect("a valid kernel");
    assert!(erode(image, &kernel).is_none());
    assert!(dilate(image, &kernel).is_none());
    assert!(morphology_ex(image, &kernel, Morphology::Close).is_none());
}
