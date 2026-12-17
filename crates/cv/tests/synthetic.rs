//! 合成の絵で、特徴の対応・既知の相似変換の復元・決定性を確かめる。
//!
//! 絵は手で決めたガボールの斑点の和で、変換も手で決める。実装の手順から期待値を作らない。

use cardsim_cv::Image8;
use cardsim_cv::features::{Config, Features, extract};
use cardsim_cv::flann::brute_force_knn2;
use cardsim_cv::geometry::{AffineConfig, SimilarityTransform, estimate_affine_partial};

const SIZE: usize = 220;
const RATIO: f32 = 0.78;

/// 斑点1つ（向きのある縞をガウスで包んだもの）。
struct Patch {
    x: f32,
    y: f32,
    sigma: f32,
    frequency: f32,
    orientation: f32,
    phase: f32,
    amplitude: f32,
}

/// 決まった種の斑点の並び。
fn patches(seed: u64) -> Vec<Patch> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f32 / (1u64 << 53) as f32
    };
    (0..36)
        .map(|_| Patch {
            x: 18.0 + next() * (SIZE as f32 - 36.0),
            y: 18.0 + next() * (SIZE as f32 - 36.0),
            sigma: 4.0 + next() * 8.0,
            frequency: 0.25 + next() * 0.7,
            orientation: next() * std::f32::consts::TAU,
            phase: next() * std::f32::consts::TAU,
            amplitude: 35.0 + next() * 55.0,
        })
        .collect()
}

fn scene(patches: &[Patch], x: f32, y: f32) -> f32 {
    let mut value = 128.0f32;
    for patch in patches {
        let dx = x - patch.x;
        let dy = y - patch.y;
        let envelope = (-(dx * dx + dy * dy) / (2.0 * patch.sigma * patch.sigma)).exp();
        let along = dx * patch.orientation.cos() + dy * patch.orientation.sin();
        value += patch.amplitude * envelope * (patch.frequency * along + patch.phase).cos();
    }
    value.clamp(0.0, 255.0)
}

/// 元の絵（`transform` なし）か、相似変換で写した絵を描く。
///
/// `transform` は元の点をこの絵の点へ写す `(拡大率, 回転, 平行移動)`。
fn render(patches: &[Patch], transform: Option<(f32, f32, f32, f32)>) -> Vec<f32> {
    let mut data = Vec::with_capacity(SIZE * SIZE);
    for row in 0..SIZE {
        for col in 0..SIZE {
            let (x, y) = (col as f32, row as f32);
            let (source_x, source_y) = match transform {
                None => (x, y),
                Some((scale, angle, tx, ty)) => {
                    let (sin, cos) = angle.sin_cos();
                    let dx = x - tx;
                    let dy = y - ty;
                    (
                        (cos * dx + sin * dy) / scale,
                        (-sin * dx + cos * dy) / scale,
                    )
                }
            };
            data.push(scene(patches, source_x, source_y));
        }
    }
    data
}

/// 変換した絵の点を、元の絵の点へ戻す（手で決めた変換の逆）。
fn back_to_original(point: [f32; 2], transform: (f32, f32, f32, f32)) -> [f32; 2] {
    let (scale, angle, tx, ty) = transform;
    let (sin, cos) = angle.sin_cos();
    let dx = point[0] - tx;
    let dy = point[1] - ty;
    [
        (cos * dx + sin * dy) / scale,
        (-sin * dx + cos * dy) / scale,
    ]
}

fn features(data: &[f32]) -> Features {
    let gray: Vec<u8> = data
        .iter()
        .map(|&value| value.round().clamp(0.0, 255.0) as u8)
        .collect();
    let image = Image8::gray(&gray, SIZE, SIZE).expect("the size matches");
    extract(
        image,
        Config {
            features: 800,
            contrast_threshold: 0.01,
            edge_threshold: 12.0,
            ..Config::default()
        },
    )
    .expect("the config is valid")
}

/// 比の検定に通った対応（問い合わせの点, 見本の点）を返す。
fn correspondences(query: &Features, train: &Features) -> Vec<([f32; 2], [f32; 2])> {
    let pairs = brute_force_knn2(&train.descriptors, &query.descriptors)
        .expect("the descriptors have whole rows");
    let query_points = query.points();
    let train_points = train.points();
    pairs
        .iter()
        .enumerate()
        .filter_map(|(i, pair)| {
            let best = pair[0].as_ref()?;
            let second = pair[1].as_ref()?;
            if best.distance >= RATIO * second.distance {
                return None;
            }
            Some((query_points[i], train_points[best.index]))
        })
        .collect()
}

fn check_transform(model: &SimilarityTransform, transform: (f32, f32, f32, f32)) {
    let (scale, angle, _, _) = transform;
    assert!(
        (model.scale() - 1.0 / f64::from(scale)).abs() < 0.02,
        "scale {}",
        model.scale()
    );
    assert!(
        (model.rotation_degrees() - f64::from(-angle.to_degrees())).abs() < 1.5,
        "rotation {}",
        model.rotation_degrees()
    );
    for point in [
        [40.0f32, 50.0f32],
        [180.0, 90.0],
        [110.0, 195.0],
        [30.0, 170.0],
    ] {
        let expected = back_to_original(point, transform);
        let found = model.apply(point);
        let error = ((found[0] - expected[0]).powi(2) + (found[1] - expected[1]).powi(2)).sqrt();
        assert!(error < 2.0, "{point:?} -> {found:?}, expected {expected:?}");
    }
}

#[test]
fn a_rotated_and_scaled_picture_has_matching_features() {
    let transform = (0.8f32, 25.0f32.to_radians(), 30.0, 20.0);
    let patches = patches(1);
    let original = features(&render(&patches, None));
    let transformed = features(&render(&patches, Some(transform)));
    assert!(original.len() > 100, "{}", original.len());
    assert!(transformed.len() > 100, "{}", transformed.len());

    let pairs = correspondences(&transformed, &original);
    assert!(pairs.len() >= 40, "{} correspondences", pairs.len());
    let (from, to): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let estimate =
        estimate_affine_partial(&from, &to, AffineConfig::default()).expect("a similarity");
    assert!(estimate.inliers >= 30, "{} inliers", estimate.inliers);
    check_transform(&estimate.transform, transform);
}

#[test]
fn a_different_picture_does_not_fit_the_transform() {
    let transform = (0.8f32, 25.0f32.to_radians(), 30.0, 20.0);
    let original = features(&render(&patches(1), None));
    let other = features(&render(&patches(2), Some(transform)));
    let pairs = correspondences(&other, &original);
    let (from, to): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let inliers = estimate_affine_partial(&from, &to, AffineConfig::default())
        .map_or(0, |found| found.inliers);
    assert!(inliers < 15, "{inliers} inliers");
}

/// RANSACの再投影の閾値が、雑音の入った対応を緩い閾値では受け、厳しい閾値では捨てる。
#[test]
fn the_ransac_threshold_separates_noisy_correspondences() {
    let from: Vec<[f32; 2]> = (0..100)
        .map(|i| [(i % 10) as f32 * 20.0, (i / 10) as f32 * 20.0])
        .collect();
    let (angle, scale) = (0.3f32, 1.1f32);
    let (sin, cos) = angle.sin_cos();
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut noise = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 11) as f32 / (1u64 << 53) as f32 - 0.5) * 1.5
    };
    let to: Vec<[f32; 2]> = from
        .iter()
        .map(|point| {
            let (x, y) = (point[0], point[1]);
            [
                scale * (cos * x - sin * y) + 30.0 + noise(),
                scale * (sin * x + cos * y) - 12.0 + noise(),
            ]
        })
        .collect();
    let loose = estimate_affine_partial(&from, &to, AffineConfig::default())
        .expect("a model")
        .inliers;
    assert!(loose >= 90, "{loose} inliers");
    let tight = estimate_affine_partial(
        &from,
        &to,
        AffineConfig {
            reproj_threshold: 0.01,
            ..AffineConfig::default()
        },
    )
    .map_or(0, |found| found.inliers);
    assert!(tight < 20, "{tight} inliers");
}

#[test]
fn the_same_picture_gives_the_same_features_and_answer() {
    let patches = patches(3);
    let original = render(&patches, None);
    let transformed = render(&patches, Some((0.9, 10.0f32.to_radians(), 15.0, 8.0)));
    let a = features(&original);
    let b = features(&original);
    assert_eq!(a.keypoints, b.keypoints);
    assert_eq!(a.descriptors, b.descriptors);
    let c = features(&transformed);
    assert_eq!(c.descriptors, features(&transformed).descriptors);
    // 対応付けとRANSAC（固定の種）を2回回し、同じ変換と同じインライア数が出る。
    let answer = || {
        let pairs = correspondences(&c, &a);
        let from: Vec<[f32; 2]> = pairs.iter().map(|(query, _)| *query).collect();
        let to: Vec<[f32; 2]> = pairs.iter().map(|(_, train)| *train).collect();
        estimate_affine_partial(&from, &to, AffineConfig::default()).expect("a model")
    };
    let first = answer();
    assert!(first.inliers >= 30, "{} inliers", first.inliers);
    assert_eq!(first, answer());
}
