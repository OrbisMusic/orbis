use super::glide_progress;
use super::synced::{inactive_alpha, trailing_state, word_intensity};

#[test]
fn glide_holds_then_eases_and_lands_on_the_flip() {
    assert_eq!(glide_progress(5.0, 0.0, 10.0), 0.0); // mid-line: still
    assert!((glide_progress(9.575, 0.0, 10.0) - 0.5).abs() < 1e-4); // halfway through the 0.85s glide
    assert_eq!(glide_progress(10.0, 0.0, 10.0), 1.0); // lands as the next line activates
    // A 0.6s line glides over its last 60% (0.36s) only.
    assert_eq!(glide_progress(0.2, 0.0, 0.6), 0.0);
    assert!(glide_progress(0.42, 0.0, 0.6) > 0.0 && glide_progress(0.42, 0.0, 0.6) < 1.0);
}

#[test]
fn long_line_fades_leading_words_past_window() {
    // Head at word 8 (head = 8.0): words 3..=7 stay fully lit, word 2 fades halfway, words 0..=1 return to dim.
    assert_eq!(word_intensity(7, 8.0, 1.0), 1.0);
    assert_eq!(word_intensity(3, 8.0, 1.0), 1.0);
    assert_eq!(word_intensity(2, 8.0, 1.0), 0.5);
    assert_eq!(word_intensity(1, 8.0, 1.0), 0.0);
    assert_eq!(word_intensity(0, 8.0, 1.0), 0.0);
    // Short line (<= 5 words) never fades its start.
    assert_eq!(word_intensity(0, 5.0, 1.0), 1.0);
}

#[test]
fn past_line_trails_out_smoothly_and_clears_after_window() {
    assert_eq!(trailing_state(10.0, Some(10.0)), Some((1.0, 0.0)));
    let (fade_mid, adv_mid) = trailing_state(10.275, Some(10.0)).unwrap();
    assert!((fade_mid - 0.5).abs() < 1e-4 && (adv_mid - 3.0).abs() < 1e-4);
    assert_eq!(trailing_state(10.6, Some(10.0)), None);
    assert_eq!(trailing_state(9.5, Some(10.0)), None);
}

#[test]
fn spotlight_alpha_falls_off_with_distance_from_active_line() {
    assert!(inactive_alpha(6, Some(5), false) > inactive_alpha(7, Some(5), false));
    assert!(inactive_alpha(7, Some(5), false) > inactive_alpha(9, Some(5), false));
    assert!(inactive_alpha(4, Some(5), true) > inactive_alpha(2, Some(5), true));
}
