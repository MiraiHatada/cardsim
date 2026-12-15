//! 無効な問い合わせと近傍が見つからない場合を区別する。

use cardsim_cv::features::DESCRIPTOR_DIM;
use cardsim_cv::flann::{DescriptorIndex, IndexConfig, brute_force_knn2};

fn one_descriptor() -> Vec<f32> {
    (0..DESCRIPTOR_DIM)
        .map(|index| ((index * 7 + 3) % 251) as f32)
        .collect()
}

#[test]
fn building_refuses_empty_bad_lengths_non_finite_values_and_no_trees() {
    let descriptor = one_descriptor();
    assert!(DescriptorIndex::build(Vec::new(), IndexConfig::default()).is_none());
    let mut bad_length = descriptor.clone();
    bad_length.push(1.0);
    assert!(DescriptorIndex::build(bad_length, IndexConfig::default()).is_none());
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut data = descriptor.clone();
        data[17] = value;
        assert!(DescriptorIndex::build(data, IndexConfig::default()).is_none());
    }
    let no_trees = IndexConfig {
        trees: 0,
        ..IndexConfig::default()
    };
    assert!(DescriptorIndex::build(descriptor, no_trees).is_none());
}

#[test]
fn queries_with_bad_lengths_or_non_finite_values_are_refused() {
    let descriptor = one_descriptor();
    let index =
        DescriptorIndex::build(descriptor.clone(), IndexConfig::default()).expect("a valid index");
    let mut bad_length = descriptor.clone();
    bad_length.push(0.0);
    assert!(index.knn2(&bad_length).is_none());
    assert!(brute_force_knn2(&descriptor, &bad_length).is_none());
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut bad_query = descriptor.clone();
        bad_query[0] = value;
        let mut bad_train = descriptor.clone();
        bad_train[DESCRIPTOR_DIM - 1] = value;
        assert!(index.knn2(&bad_query).is_none());
        assert!(brute_force_knn2(&descriptor, &bad_query).is_none());
        assert!(brute_force_knn2(&bad_train, &descriptor).is_none());
    }
    let mut bad_train = descriptor.clone();
    bad_train.push(0.0);
    assert!(brute_force_knn2(&bad_train, &descriptor).is_none());
}

#[test]
fn an_empty_query_is_an_empty_answer_not_a_failure() {
    let descriptor = one_descriptor();
    let index =
        DescriptorIndex::build(descriptor.clone(), IndexConfig::default()).expect("a valid index");
    assert_eq!(index.knn2(&[]), Some(Vec::new()));
    assert_eq!(brute_force_knn2(&descriptor, &[]), Some(Vec::new()));
    assert_eq!(brute_force_knn2(&[], &[]), Some(Vec::new()));
}

#[test]
fn an_empty_train_has_no_neighbours_for_each_query() {
    let query: Vec<f32> = one_descriptor()
        .into_iter()
        .chain(one_descriptor())
        .collect();
    let found = brute_force_knn2(&[], &query).expect("the query is valid");
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|pair| pair[0].is_none() && pair[1].is_none())
    );
}

#[test]
fn a_single_train_row_does_not_fill_the_second_neighbour() {
    let train = one_descriptor();
    let found = brute_force_knn2(&train, &train).expect("the query is valid");
    assert_eq!(found.len(), 1);
    let first = found[0][0].as_ref().expect("the nearest neighbour");
    assert_eq!(first.index, 0);
    assert!(first.distance < 1.0e-3);
    assert!(found[0][1].is_none());
}

#[test]
fn values_whose_squared_distance_overflows_are_refused_and_the_largest_pair_is_found() {
    // 2の59乗。符号が逆の2行の差の2乗の合計は、128 × 2の120乗で2の127乗になる。
    let limit = 576_460_752_303_423_488.0f32;
    let train = vec![-limit; DESCRIPTOR_DIM];
    let query = vec![limit; DESCRIPTOR_DIM];
    let index = DescriptorIndex::build(train.clone(), IndexConfig::default()).expect("it fits");
    for found in [index.knn2(&query), brute_force_knn2(&train, &query)] {
        let nearest = found.expect("the query fits")[0][0].expect("the row is found");
        assert_eq!(nearest.index, 0);
        assert!(nearest.distance.is_finite());
    }
    let mut over = vec![0.0f32; DESCRIPTOR_DIM];
    over[0] = -limit.next_up();
    assert!(DescriptorIndex::build(over.clone(), IndexConfig::default()).is_none());
    assert!(index.knn2(&over).is_none());
    assert!(brute_force_knn2(&train, &over).is_none());
    assert!(brute_force_knn2(&over, &query).is_none());
}
