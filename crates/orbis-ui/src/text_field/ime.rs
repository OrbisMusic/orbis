use super::with;
use crate::search::ime::{apply_ime_mark, apply_ime_replace, range_utf8_to_utf16, range_utf16_to_utf8, utf8_to_utf16, valid_utf8_range};
use crate::search::text_edit::{index_for_window_x, move_cursor, word_range_at};
use gpui::{Bounds, MouseDownEvent, Pixels, UTF16Selection};
use std::ops::Range;

// ---- IME (EntityInputHandler on OrbisApp forwards here for the active field) ----

pub fn ime_text_for_range(buf: &str, range: Range<usize>, adjusted: &mut Option<Range<usize>>) -> String {
    let r = range_utf16_to_utf8(buf, range);
    *adjusted = Some(range_utf8_to_utf16(buf, r.clone()));
    buf[r].to_string()
}

pub fn ime_selection(buf: &str) -> UTF16Selection {
    with(|st| UTF16Selection { range: range_utf8_to_utf16(buf, st.sel(buf)), reversed: st.reversed })
}

/// Marked range (UTF-16) of the active field as of its last edit (the IME asks through `&self`, without the buffer).
pub fn ime_marked_any() -> Option<Range<usize>> {
    with(|st| st.marked_u16.clone())
}

pub fn ime_marked(buf: &str) -> Option<Range<usize>> {
    with(|st| st.marked.clone().and_then(|r| valid_utf8_range(buf, r)).map(|r| range_utf8_to_utf16(buf, r)))
}

pub fn ime_unmark() -> bool {
    with(|st| {
        st.marked_u16 = None;
        st.marked.take().is_some()
    })
}

/// `mark`: composition update (`setMarkedText:`) instead of a commit (`insertText:`).
pub fn ime_replace(buf: &mut String, range: Option<Range<usize>>, text: &str, mark: bool) {
    with(|st| {
        let mut sel = st.sel(buf);
        let mut rev = st.reversed;
        if mark {
            apply_ime_mark(buf, &mut sel, &mut rev, &mut st.marked, range, text);
        } else {
            apply_ime_replace(buf, &mut sel, &mut rev, &mut st.marked, range, text);
        }
        st.sel = Some(sel);
        st.reversed = rev;
        st.marked_u16 = st.marked.clone().map(|r| range_utf8_to_utf16(buf, r));
    });
}

pub fn ime_bounds() -> Bounds<Pixels> {
    with(|st| st.layout.bounds)
}

pub fn ime_index_for_x(buf: &str, x: Pixels) -> usize {
    with(|st| utf8_to_utf16(buf, index_for_window_x(&st.layout, x)))
}

// ---- Mouse ----

pub(super) fn mouse_down(ev: &MouseDownEvent) {
    with(|st| {
        let len = st.layout.line.as_ref().map_or(0, |l| l.len);
        let idx = index_for_window_x(&st.layout, ev.position.x).min(len);
        let text = st.layout.line.as_ref().map(|l| l.text.to_string()).unwrap_or_default();
        let mut sel = st.sel.clone().unwrap_or(len..len);
        st.marked = None;
        st.marked_u16 = None;
        match ev.click_count {
            0 | 1 => {
                move_cursor(&mut sel, &mut st.reversed, len, idx, ev.modifiers.shift);
                st.selecting = true;
            }
            2 => {
                sel = word_range_at(&text, idx);
                st.reversed = false;
            }
            _ => {
                sel = 0..len;
                st.reversed = false;
            }
        }
        st.sel = Some(sel);
    });
}

/// Root mouse-move hook while a drag-selection is in progress.
pub fn drag_to(x: Pixels) -> bool {
    with(|st| {
        if !st.selecting {
            return false;
        }
        let len = st.layout.line.as_ref().map_or(0, |l| l.len);
        let idx = index_for_window_x(&st.layout, x).min(len);
        let mut sel = st.sel.clone().unwrap_or(len..len);
        move_cursor(&mut sel, &mut st.reversed, len, idx, true);
        st.sel = Some(sel);
        true
    })
}

pub fn end_drag() {
    with(|st| st.selecting = false);
}
