//! 手で数えた輪郭の点と、輪郭の並びを確かめる。

use cardsim_cv::imgproc::find_contours;
use cardsim_cv::{Channels, Image8, Point};

fn image(pixels: &[u8], width: usize, height: usize) -> Image8<'_> {
    Image8::new(pixels, width, height, Channels::One).expect("a valid image")
}

#[test]
fn a_square_has_its_four_corners() {
    let mut pixels = [0u8; 25];
    for y in 1..4 {
        for x in 1..4 {
            pixels[y * 5 + x] = 255;
        }
    }
    let contours = find_contours(image(&pixels, 5, 5)).expect("cv finds contours");
    assert_eq!(contours.len(), 1);
    let points = &contours[0];
    assert_eq!(points.len(), 4, "{points:?}");
    let mut corners = points.clone();
    corners.sort_by_key(|point| (point.y, point.x));
    assert_eq!(
        corners,
        vec![
            Point::new(1, 1),
            Point::new(3, 1),
            Point::new(1, 3),
            Point::new(3, 3),
        ]
    );
}

#[test]
fn two_blocks_are_returned_in_reverse_discovery_order() {
    let mut pixels = [0u8; 100];
    for y in 1..3 {
        for x in 1..3 {
            pixels[y * 10 + x] = 1;
        }
    }
    for y in 4..6 {
        for x in 4..6 {
            pixels[y * 10 + x] = 1;
        }
    }
    let contours = find_contours(image(&pixels, 10, 10)).expect("cv finds contours");
    assert_eq!(contours.len(), 2);
    let top_left = &contours[1];
    let bottom_right = &contours[0];
    assert!(top_left.iter().all(|point| point.x < 3 && point.y < 3));
    assert!(
        bottom_right
            .iter()
            .all(|point| point.x >= 4 && point.y >= 4)
    );
    assert_eq!(top_left.len(), 4);
    assert_eq!(bottom_right.len(), 4);
}

#[test]
fn a_single_pixel_is_a_one_point_contour() {
    let mut pixels = [0u8; 9];
    pixels[4] = 1;
    let contours = find_contours(image(&pixels, 3, 3)).expect("cv finds contours");
    assert_eq!(contours, vec![vec![Point::new(1, 1)]]);
}

#[test]
fn a_three_channel_image_is_refused() {
    let pixels = [0u8; 12];
    let image = Image8::new(&pixels, 2, 2, Channels::Three).expect("a valid image");
    assert!(find_contours(image).is_none());
}
