//! 手で数えた凸包の頂点を確かめる。

use cardsim_cv::Point;
use cardsim_cv::imgproc::convex_hull;

#[test]
fn a_square_with_an_inside_point_returns_the_four_corners() {
    let points = [
        Point::new(0, 0),
        Point::new(2, 0),
        Point::new(2, 2),
        Point::new(0, 2),
        Point::new(1, 1),
    ];
    let hull = convex_hull(&points);
    assert_eq!(hull.len(), 4, "{hull:?}");
    let mut corners = hull.clone();
    corners.sort_by_key(|point| (point.y, point.x));
    assert_eq!(
        corners,
        vec![
            Point::new(0, 0),
            Point::new(2, 0),
            Point::new(0, 2),
            Point::new(2, 2),
        ]
    );
}

#[test]
fn a_single_point_is_its_own_hull_and_empty_stays_empty() {
    assert_eq!(convex_hull(&[Point::new(7, -3)]), vec![Point::new(7, -3)]);
    assert!(convex_hull(&[]).is_empty());
}

#[test]
fn duplicate_points_collapse_to_one() {
    let points = [Point::new(4, 4), Point::new(4, 4), Point::new(4, 4)];
    assert_eq!(convex_hull(&points), vec![Point::new(4, 4)]);
}

#[test]
fn a_collinear_set_keeps_the_two_ends() {
    let points = [
        Point::new(0, 0),
        Point::new(1, 1),
        Point::new(2, 2),
        Point::new(3, 3),
    ];
    let hull = convex_hull(&points);
    assert_eq!(hull.len(), 2, "{hull:?}");
    let mut ends = hull;
    ends.sort_by_key(|point| point.x);
    assert_eq!(ends, vec![Point::new(0, 0), Point::new(3, 3)]);
}

#[test]
fn extreme_coordinates_do_not_overflow() {
    let points = [
        Point::new(i32::MIN, i32::MIN),
        Point::new(i32::MAX, i32::MIN),
        Point::new(i32::MAX, i32::MAX),
        Point::new(i32::MIN, i32::MAX),
        Point::new(0, 0),
    ];
    let hull = convex_hull(&points);
    assert_eq!(hull.len(), 4, "{hull:?}");
    let mut corners = hull;
    corners.sort_by_key(|point| (point.x, point.y));
    let mut expected = points[..4].to_vec();
    expected.sort_by_key(|point| (point.x, point.y));
    assert_eq!(corners, expected);
}
