//! 手で数えた塊のラベル・外接矩形・面積・重心を確かめる。

use cardsim_cv::imgproc::connected_components_with_stats;
use cardsim_cv::{Channels, Image8};

#[test]
fn pixels_touching_only_at_a_corner_form_one_component() {
    let mut pixels = [0u8; 4];
    pixels[0] = 1;
    pixels[3] = 1;
    let image = Image8::new(&pixels, 2, 2, Channels::One).expect("a valid image");
    let components = connected_components_with_stats(image).expect("cv labels the image");
    assert_eq!(components.labels, vec![1, 0, 0, 1]);
    assert_eq!(components.count(), 2);
    let foreground = components.stats[1];
    assert_eq!(foreground.left, 0);
    assert_eq!(foreground.top, 0);
    assert_eq!(foreground.width, 2);
    assert_eq!(foreground.height, 2);
    assert_eq!(foreground.area, 2);
    assert_eq!(components.centroids[1], [0.5, 0.5]);
    let background = components.stats[0];
    assert_eq!(background.area, 2);
    assert_eq!(components.centroids[0], [0.5, 0.5]);
}

#[test]
fn a_block_has_its_box_area_and_centre() {
    let mut pixels = [0u8; 25];
    for y in 1..4 {
        for x in 1..4 {
            pixels[y * 5 + x] = 255;
        }
    }
    let image = Image8::new(&pixels, 5, 5, Channels::One).expect("a valid image");
    let components = connected_components_with_stats(image).expect("cv labels the image");
    assert_eq!(components.count(), 2);
    let block = components.stats[1];
    assert_eq!(
        (block.left, block.top, block.width, block.height, block.area),
        (1, 1, 3, 3, 9)
    );
    assert_eq!(components.centroids[1], [2.0, 2.0]);
    let background = components.stats[0];
    assert_eq!(background.area, 16);
    assert_eq!(
        (
            background.left,
            background.top,
            background.width,
            background.height
        ),
        (0, 0, 5, 5)
    );
    assert_eq!(components.centroids[0], [2.0, 2.0]);
    for y in 1..4 {
        for x in 1..4 {
            assert_eq!(components.labels[y * 5 + x], 1, "label at ({x}, {y})");
        }
    }
}

#[test]
fn all_background_is_one_component_with_no_centre() {
    let pixels = [0u8; 6];
    let image = Image8::new(&pixels, 3, 2, Channels::One).expect("a valid image");
    let components = connected_components_with_stats(image).expect("cv labels the image");
    assert_eq!(components.count(), 1);
    assert_eq!(components.stats[0].area, 6);
    assert_eq!(components.centroids[0], [1.0, 0.5]);
}

#[test]
fn all_foreground_leaves_the_background_without_pixels() {
    let pixels = [7u8; 6];
    let image = Image8::new(&pixels, 3, 2, Channels::One).expect("a valid image");
    let components = connected_components_with_stats(image).expect("cv labels the image");
    assert_eq!(components.count(), 2);
    let background = components.stats[0];
    assert_eq!(background.left, -1);
    assert_eq!(background.area, 0);
    assert!(components.centroids[0][0].is_nan());
    assert!(components.centroids[0][1].is_nan());
    assert_eq!(components.stats[1].area, 6);
    assert_eq!(components.centroids[1], [1.0, 0.5]);
}

#[test]
fn separated_blocks_get_increasing_labels_in_reading_order() {
    let mut pixels = [0u8; 12];
    for (index, value) in pixels.iter_mut().enumerate() {
        if matches!(index, 0 | 2 | 8 | 10) {
            *value = 1;
        }
    }
    let image = Image8::new(&pixels, 4, 3, Channels::One).expect("a valid image");
    let components = connected_components_with_stats(image).expect("cv labels the image");
    assert_eq!(components.labels[0], 1);
    assert_eq!(components.labels[2], 2);
    assert_eq!(components.labels[8], 3);
    assert_eq!(components.labels[10], 4);
    assert_eq!(components.count(), 5);
}

#[test]
fn a_three_channel_image_is_refused() {
    let pixels = [0u8; 12];
    let image = Image8::new(&pixels, 2, 2, Channels::Three).expect("a valid image");
    assert!(connected_components_with_stats(image).is_none());
}
