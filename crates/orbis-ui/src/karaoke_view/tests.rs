use super::glide_progress;

#[test]
fn glide_holds_then_eases_and_lands_on_the_flip() {
    assert_eq!(glide_progress(5.0, 0.0, 10.0), 0.0); // mid-line: still
    assert!((glide_progress(9.7, 0.0, 10.0) - 0.5).abs() < 1e-4); // halfway through the 0.6s glide
    assert_eq!(glide_progress(10.0, 0.0, 10.0), 1.0); // lands as the next line activates
    // A 0.6s line glides over its second half only.
    assert_eq!(glide_progress(0.25, 0.0, 0.6), 0.0);
    assert!(glide_progress(0.45, 0.0, 0.6) > 0.0 && glide_progress(0.45, 0.0, 0.6) < 1.0);
}
