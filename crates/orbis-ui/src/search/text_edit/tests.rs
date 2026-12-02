use super::{delete_backward, move_cursor, next_word_boundary, prev_word_boundary, word_range_at};

#[test]
fn double_click_word_selection_handles_vietnamese_and_spaces() {
    let s = "nhạc cổ điển Bach";
    // Clicking inside "điển" selects the whole Vietnamese word
    let idx = s.find("điển").unwrap() + 2;
    assert_eq!(&s[word_range_at(s, idx)], "điển");
    // Clicking past end selects last word
    assert_eq!(&s[word_range_at(s, s.len())], "Bach");
}

#[test]
fn selection_delete_and_shift_move_preserve_utf8() {
    let mut s = "tiếng việt".to_string();
    let mut sel = s.len()..s.len();
    let mut rev = false;
    let word_start = s.find("việt").unwrap();
    move_cursor(&mut sel, &mut rev, s.len(), word_start, true);
    assert!(rev);
    assert_eq!(&s[sel.clone()], "việt");
    assert!(delete_backward(&mut s, &mut sel, &mut rev));
    assert_eq!(s, "tiếng ");
    assert_eq!(sel, s.len()..s.len());
}

#[test]
fn word_jumps_step_over_punctuation() {
    let s = "AC/DC";
    assert_eq!(prev_word_boundary(s, 3), 2);
    assert_eq!(prev_word_boundary(s, 2), 0);
    assert_eq!(next_word_boundary(s, 2), 3);
    assert_eq!(next_word_boundary(s, 3), 5);
    assert_eq!(next_word_boundary(s, 0), 2);
}

#[test]
fn caret_at_end_does_not_panic() {
    let s = "nhạc  cổ";
    assert_eq!(next_word_boundary(s, s.len()), s.len());
    assert_eq!(next_word_boundary(s, s.len() + 3), s.len());
    assert_eq!(next_word_boundary("", 0), 0);
    assert_eq!(next_word_boundary(s, s.find(' ').unwrap()), s.len());
}
