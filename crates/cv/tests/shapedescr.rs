//! 手で数えた面積と外接円を確かめる。

use cardsim_cv::Point;
use cardsim_cv::imgproc::{Circle, contour_area, min_enclosing_circle};

#[test]
fn a_unit_square_has_area_one() {
    let square = [
        Point::new(0, 0),
        Point::new(1, 0),
        Point::new(1, 1),
        Point::new(0, 1),
    ];
    assert_eq!(contour_area(&square), 1.0);
    assert_eq!(contour_area(&[]), 0.0);
}

#[test]
fn a_polygon_uses_the_shoelace_formula() {
    // 靴紐の公式の和は `0 + 8 + 10 + 0 = 18` なので、面積は9。
    let polygon = [
        Point::new(0, 0),
        Point::new(4, 0),
        Point::new(4, 2),
        Point::new(1, 3),
    ];
    assert_eq!(contour_area(&polygon), 9.0);
    // 頂点の順序を逆にしても面積は9。
    let reversed: Vec<Point> = polygon.iter().rev().copied().collect();
    assert_eq!(contour_area(&reversed), 9.0);
}

#[test]
fn a_right_triangle_has_its_hypotenuse_circle() {
    let triangle = [Point::new(0, 0), Point::new(2, 0), Point::new(0, 2)];
    let circle = min_enclosing_circle(&triangle);
    assert!((circle.radius - (2.0f32.sqrt() + 1.0e-4)).abs() < 1.0e-6);
    assert!((circle.center[0] - 1.0).abs() < 1.0e-6);
    assert!((circle.center[1] - 1.0).abs() < 1.0e-6);
}

#[test]
fn a_square_has_its_centre_circle() {
    let square = [
        Point::new(0, 0),
        Point::new(2, 0),
        Point::new(2, 2),
        Point::new(0, 2),
    ];
    let circle = min_enclosing_circle(&square);
    assert!((circle.radius - (2.0f32.sqrt() + 1.0e-4)).abs() < 1.0e-6);
    assert!((circle.center[0] - 1.0).abs() < 1.0e-6);
    assert!((circle.center[1] - 1.0).abs() < 1.0e-6);
}

#[test]
fn one_point_gets_a_tiny_radius_and_none_is_zero() {
    assert_eq!(
        min_enclosing_circle(&[Point::new(3, -4)]),
        Circle {
            center: [3.0, -4.0],
            radius: 1.0e-4,
        }
    );
    assert_eq!(
        min_enclosing_circle(&[]),
        Circle {
            center: [0.0, 0.0],
            radius: 0.0,
        }
    );
}

#[test]
fn extreme_coordinates_do_not_overflow() {
    let line = [Point::new(i32::MAX, 0), Point::new(1, 0)];
    let circle = min_enclosing_circle(&line);
    assert!(circle.center[0].is_finite() && circle.center[1].is_finite());
    assert!(circle.radius.is_finite());
    // x座標の和は `i32` に収まらない。差は `f32` で2147483648に丸まり、半径はその半分。
    assert!((circle.center[0] - 1_073_741_824.0).abs() <= 1.0);
    assert!((circle.radius - 1_073_741_824.0).abs() <= 2.0);
    assert!(contour_area(&line).is_finite());
    // 差も `i32` に収まらない。差は `f32` で4294967296に丸まり、半径はその半分。
    // 円を広げる段はどれも差を取るので、3点の並べ方を全部試し、x軸とy軸の両方で確かめる。
    let (low, high, middle) = (i32::MIN, i32::MAX, 0);
    for order in [
        &[low, high][..],
        &[low, high, middle],
        &[low, middle, high],
        &[high, low, middle],
        &[high, middle, low],
        &[middle, low, high],
        &[middle, high, low],
    ] {
        let horizontal: Vec<Point> = order.iter().map(|&x| Point::new(x, 0)).collect();
        let vertical: Vec<Point> = order.iter().map(|&y| Point::new(0, y)).collect();
        for points in [horizontal, vertical] {
            let circle = min_enclosing_circle(&points);
            assert!(
                circle.center[0].abs() <= 1.0 && circle.center[1].abs() <= 1.0,
                "{points:?} {circle:?}"
            );
            assert!(
                (circle.radius - 2_147_483_648.0).abs() <= 512.0,
                "{points:?} {circle:?}"
            );
        }
    }
}
