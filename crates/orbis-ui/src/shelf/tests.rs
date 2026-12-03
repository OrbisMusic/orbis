use super::{horizontal_steps, shelf_col_count, shelf_col_range};

#[test]
fn horizontal_steps_accumulates_and_keeps_remainder() {
    let mut acc = 0.0;
    assert_eq!(horizontal_steps(-40.0, &mut acc), 0);
    assert_eq!(horizontal_steps(-40.0, &mut acc), 1);
    assert_eq!(horizontal_steps(130.0, &mut acc), -1);
    assert_eq!(acc, -50.0);
}

#[test]
fn shelf_fills_row_one_before_wrapping_to_row_two() {
    assert_eq!(shelf_col_count(4, 5, 2), 4);
    assert_eq!((0..4).map(|c| shelf_col_range(c, 4, 5, 2)).collect::<Vec<_>>(), vec![vec![0], vec![1], vec![2], vec![3]]);

    assert_eq!(shelf_col_count(7, 5, 2), 5);
    assert_eq!((0..5).map(|c| shelf_col_range(c, 7, 5, 2)).collect::<Vec<_>>(), vec![vec![0, 5], vec![1, 6], vec![2], vec![3], vec![4]]);

    assert_eq!(shelf_col_count(11, 5, 2), 6);
    assert_eq!(shelf_col_range(0, 11, 5, 2), vec![0, 1]);
    assert_eq!(shelf_col_range(5, 11, 5, 2), vec![10]);

    assert_eq!(shelf_col_count(7, 5, 1), 7);
    assert_eq!(shelf_col_range(0, 7, 5, 1), vec![0]);
    assert_eq!(shelf_col_count(12, 5, 3), 5);
    assert_eq!(shelf_col_range(1, 12, 5, 3), vec![1, 6, 11]);
}
