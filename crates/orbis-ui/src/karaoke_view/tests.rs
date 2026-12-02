use super::glide_progress;
use super::synced::word_highlights;
use gpui::Rgba;

#[test]
fn glide_holds_then_eases_and_lands_on_the_flip() {
    assert_eq!(glide_progress(5.0, 0.0, 10.0), 0.0); // mid-line: still
    assert!((glide_progress(9.7, 0.0, 10.0) - 0.5).abs() < 1e-4); // halfway through the 0.6s glide
    assert_eq!(glide_progress(10.0, 0.0, 10.0), 1.0); // lands as the next line activates
    // A 0.6s line glides over its second half only.
    assert_eq!(glide_progress(0.25, 0.0, 0.6), 0.0);
    assert!(glide_progress(0.45, 0.0, 0.6) > 0.0 && glide_progress(0.45, 0.0, 0.6) < 1.0);
}

#[test]
fn word_highlights_are_sorted_and_non_overlapping() {
    let text = "Em ơi em ở lại";
    let words = vec![("Em".into(), 1.0), ("".into(), 0.5), ("em".into(), 0.5), ("lại".into(), 0.0)];
    let dim = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.5 };
    let accent = Rgba { r: 0.2, g: 0.8, b: 1.0, a: 1.0 };
    let ranges: Vec<_> = word_highlights(text, &words, dim, accent).into_iter().map(|(r, _)| r).collect();
    assert_eq!(ranges, vec![0..2, 7..9, 13..16]);
    for r in &ranges {
        assert!(text.is_char_boundary(r.start) && text.is_char_boundary(r.end));
    }
}
