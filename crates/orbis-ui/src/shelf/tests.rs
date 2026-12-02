use super::horizontal_steps;

#[test]
fn horizontal_steps_accumulates_and_keeps_remainder() {
    let mut acc = 0.0;
    assert_eq!(horizontal_steps(-40.0, &mut acc), 0);
    assert_eq!(horizontal_steps(-40.0, &mut acc), 1);
    assert_eq!(horizontal_steps(130.0, &mut acc), -1);
    assert_eq!(acc, -50.0);
}
