use cardsim_vision::hud::{join_groups, join_numbers};

#[test]
fn test_join_numbers_empty() {
    let empty: &[(u32, u32, u8)] = &[];
    assert_eq!(join_numbers(empty, 15), Vec::<u8>::new());
}

#[test]
fn test_join_numbers_single_digits() {
    let digits = [(10, 20, 5)];
    assert_eq!(join_numbers(&digits, 10), vec![5]);
}

#[test]
fn test_join_numbers_multi_digit() {
    // 隙間 = 25 - 20 = 5 <= 10 -> 19にまとめる。
    let digits = [(10, 20, 1), (25, 35, 9)];
    assert_eq!(join_numbers(&digits, 10), vec![19]);
}

#[test]
fn test_join_numbers_split_by_gap() {
    // 隙間 = 35 - 20 = 15 > 10 -> [1, 9] に分ける。
    let digits = [(10, 20, 1), (35, 45, 9)];
    assert_eq!(join_numbers(&digits, 10), vec![1, 9]);
}

#[test]
fn test_join_numbers_multiple_groups() {
    // [19, 0, 20]
    let digits = [
        (10, 20, 1),
        (25, 35, 9),
        (60, 70, 0),
        (90, 100, 2),
        (105, 115, 0),
    ];
    assert_eq!(join_numbers(&digits, 10), vec![19, 0, 20]);
}

#[test]
fn test_join_groups_matches_join_numbers() {
    let digits = [
        (10, 20, 1),
        (25, 35, 9),
        (60, 70, 0),
        (90, 100, 2),
        (105, 115, 0),
    ];
    assert_eq!(
        join_groups(&digits, 10),
        vec![vec![0, 1], vec![2], vec![3, 4]]
    );
    assert_eq!(
        join_groups(&digits, 10).len(),
        join_numbers(&digits, 10).len()
    );
    assert_eq!(join_numbers(&digits, 10), vec![19, 0, 20]);
    let empty: &[(u32, u32, u8)] = &[];
    assert!(join_groups(empty, 10).is_empty());
}
