use super::icon::cubic_bezier;

#[test]
fn bezier_curves_match_react_hot_toast_overshoot_and_bounds() {
    assert_eq!(cubic_bezier(0.21, 1.02, 0.73, 1.0, 0.0), 0.0);
    assert_eq!(cubic_bezier(0.21, 1.02, 0.73, 1.0, 1.0), 1.0);
    assert!(cubic_bezier(0.175, 0.885, 0.32, 1.275, 0.65) > 1.0);
    let exit_mid = cubic_bezier(0.06, 0.71, 0.55, 1.0, 0.5);
    assert!(exit_mid > 0.6 && exit_mid < 0.99);
}
