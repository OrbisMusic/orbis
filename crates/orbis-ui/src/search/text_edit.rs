use gpui::{Bounds, Pixels, ShapedLine, px};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone, Default)]
pub struct InputLayoutSnapshot {
    pub bounds: Bounds<Pixels>,
    pub line: Option<ShapedLine>,
    pub scroll_x: Pixels,
}

pub type SharedInputLayout = Rc<RefCell<InputLayoutSnapshot>>;

pub fn clamp_utf8_offset(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

pub fn clamp_utf8_range(s: &str, r: Range<usize>) -> Range<usize> {
    let start = clamp_utf8_offset(s, r.start);
    let end = clamp_utf8_offset(s, r.end).max(start);
    start..end
}

pub fn cursor_offset(sel: &Range<usize>, reversed: bool, len: usize) -> usize {
    let raw = if reversed { sel.start } else { sel.end };
    raw.min(len)
}

pub fn prev_char_boundary(s: &str, offset: usize) -> usize {
    let cur = clamp_utf8_offset(s, offset);
    s[..cur].char_indices().next_back().map(|(i, _)| i).unwrap_or(0)
}

pub fn next_char_boundary(s: &str, offset: usize) -> usize {
    let cur = clamp_utf8_offset(s, offset);
    s[cur..].chars().next().map(|c| cur + c.len_utf8()).unwrap_or(s.len())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Word,
    Space,
    Punct,
}

fn char_class(c: char) -> CharClass {
    if c.is_alphanumeric() || c == '_' {
        CharClass::Word
    } else if c.is_whitespace() {
        CharClass::Space
    } else {
        CharClass::Punct
    }
}

/// Returns the UTF-8 byte range of the word/token at `offset` for macOS double-click selection.
pub fn word_range_at(s: &str, offset: usize) -> Range<usize> {
    if s.is_empty() {
        return 0..0;
    }
    let idx = clamp_utf8_offset(s, offset);
    let probe = if idx < s.len() { idx } else { prev_char_boundary(s, s.len()) };
    let target = s[probe..].chars().next().map(char_class).unwrap_or(CharClass::Word);

    let mut start = probe;
    for (i, ch) in s[..probe].char_indices().rev() {
        if char_class(ch) == target {
            start = i;
        } else {
            break;
        }
    }
    let mut end = probe;
    for (rel, ch) in s[probe..].char_indices() {
        if char_class(ch) == target {
            end = probe + rel + ch.len_utf8();
        } else {
            break;
        }
    }
    start..end
}

pub fn prev_word_boundary(s: &str, offset: usize) -> usize {
    let start = clamp_utf8_offset(s, offset);
    let mut idx = start;
    while idx > 0 {
        let prev = prev_char_boundary(s, idx);
        if s[prev..].chars().next().is_some_and(|c| !c.is_whitespace()) {
            break;
        }
        idx = prev;
    }
    while idx > 0 {
        let prev = prev_char_boundary(s, idx);
        if s[prev..].chars().next().is_some_and(|c| char_class(c) == CharClass::Word) {
            idx = prev;
        } else {
            break;
        }
    }
    // Punctuation ("AC/DC"): neither loop moved, so step over one char instead of sticking.
    if idx == start && idx > 0 { prev_char_boundary(s, idx) } else { idx }
}

pub fn next_word_boundary(s: &str, offset: usize) -> usize {
    let start = clamp_utf8_offset(s, offset);
    let mut idx = start;
    while let Some(ch) = s[idx..].chars().next() {
        if !ch.is_whitespace() {
            break;
        }
        idx += ch.len_utf8();
    }
    while let Some(ch) = s[idx..].chars().next() {
        if char_class(ch) == CharClass::Word {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    match s[idx..].chars().next() {
        Some(ch) if idx == start => idx + ch.len_utf8(),
        _ => idx,
    }
}

pub fn select_to(sel: &mut Range<usize>, reversed: &mut bool, anchor: usize, head: usize) {
    if head < anchor {
        *sel = head..anchor;
        *reversed = true;
    } else {
        *sel = anchor..head;
        *reversed = false;
    }
}

pub fn move_cursor(sel: &mut Range<usize>, reversed: &mut bool, len: usize, target: usize, extend: bool) {
    let clamped = target.min(len);
    if extend {
        let cur = clamp_utf8_range_len(sel, len);
        let anchor = if *reversed { cur.end } else { cur.start };
        select_to(sel, reversed, anchor, clamped);
    } else {
        *sel = clamped..clamped;
        *reversed = false;
    }
}

fn clamp_utf8_range_len(sel: &Range<usize>, len: usize) -> Range<usize> {
    let s = sel.start.min(len);
    let e = sel.end.min(len).max(s);
    s..e
}

pub fn delete_backward(buf: &mut String, sel: &mut Range<usize>, reversed: &mut bool) -> bool {
    let cur = clamp_utf8_range(buf, sel.clone());
    if !cur.is_empty() {
        let pos = cur.start;
        buf.replace_range(cur, "");
        *sel = pos..pos;
        *reversed = false;
        return true;
    }
    if cur.start == 0 {
        return false;
    }
    let prev = prev_char_boundary(buf, cur.start);
    buf.replace_range(prev..cur.start, "");
    *sel = prev..prev;
    *reversed = false;
    true
}

pub fn delete_forward(buf: &mut String, sel: &mut Range<usize>, reversed: &mut bool) -> bool {
    let cur = clamp_utf8_range(buf, sel.clone());
    if !cur.is_empty() {
        let pos = cur.start;
        buf.replace_range(cur, "");
        *sel = pos..pos;
        *reversed = false;
        return true;
    }
    if cur.end >= buf.len() {
        return false;
    }
    let next = next_char_boundary(buf, cur.end);
    buf.replace_range(cur.end..next, "");
    *sel = cur.end..cur.end;
    *reversed = false;
    true
}

pub fn index_for_window_x(snap: &InputLayoutSnapshot, x: Pixels) -> usize {
    let Some(ref line) = snap.line else {
        return 0;
    };
    let local_x = (x - snap.bounds.left() + snap.scroll_x).max(px(0.0));
    line.closest_index_for_x(local_x)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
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
}
