//! Shared editing + rendering for the app's single-line text fields (a `String` buffer each).
//!
//! Only one field takes keys at a time (`OrbisApp::active_text_buf`), so its caret, selection, IME
//! composition and hit-test layout live here once. The root render calls [`sync_field`] every frame:
//! when the active buffer changes, that state resets (caret at the end). Text input arrives two ways:
//! typed characters through the macOS input method (`EntityInputHandler` on `OrbisApp`, so Vietnamese
//! Telex/VNI compose correctly), everything else (arrows, delete, shortcuts) through [`apply_text_key`].

use crate::search::ime::{apply_ime_replace, range_utf8_to_utf16};
use crate::search::text_edit::{
    InputLayoutSnapshot, clamp_utf8_range, cursor_offset, delete_backward, delete_forward, move_cursor, next_char_boundary, next_word_boundary,
    prev_char_boundary, prev_word_boundary,
};
use gpui::{App, ClipboardItem, KeyDownEvent};
use std::cell::RefCell;
use std::ops::Range;

mod ime;
mod render;
#[cfg(test)]
mod tests;

pub use ime::{drag_to, end_drag, ime_bounds, ime_index_for_x, ime_marked, ime_marked_any, ime_replace, ime_selection, ime_text_for_range, ime_unmark};
pub use render::field_text;

#[derive(Default)]
pub(super) struct EditState {
    /// Address of the active `String` — identifies the field.
    field: usize,
    /// `None` = caret at the end of the text.
    pub(super) sel: Option<Range<usize>>,
    pub(super) reversed: bool,
    pub(super) marked: Option<Range<usize>>,
    /// `marked` in UTF-16 units, refreshed on every edit.
    pub(super) marked_u16: Option<Range<usize>>,
    pub(super) selecting: bool,
    /// The OrbisApp input handler is registered for this field (typed text then comes via the IME).
    ime_ready: bool,
    pub(super) layout: InputLayoutSnapshot,
}

impl EditState {
    pub(super) fn sel(&self, s: &str) -> Range<usize> {
        clamp_utf8_range(s, self.sel.clone().unwrap_or(s.len()..s.len()))
    }
}

thread_local! {
    static EDIT: RefCell<EditState> = RefCell::new(EditState::default());
}

pub(super) fn with<R>(f: impl FnOnce(&mut EditState) -> R) -> R {
    EDIT.with(|e| f(&mut e.borrow_mut()))
}

/// Called once per frame with the active field's buffer (or `None`). A different field resets caret/selection.
pub fn sync_field(buf: Option<&String>) {
    let addr = buf.map_or(0, |b| b as *const String as usize);
    with(|st| {
        if st.field != addr {
            *st = EditState { field: addr, ..EditState::default() };
        }
        st.ime_ready = addr != 0;
    });
}

pub fn is_selecting() -> bool {
    with(|st| st.selecting)
}

/// Typed characters are left to the input method (it inserts them via `ime_replace`).
pub fn passes_to_ime(ev: &KeyDownEvent) -> bool {
    let m = &ev.keystroke.modifiers;
    with(|st| st.ime_ready) && !m.platform && !m.control && ev.keystroke.key_char.as_deref().is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control))
}

/// Edits `buf` for one key: caret/selection moves (Shift extends, Alt = word, Cmd = line), Backspace/Delete
/// (Alt = word, Cmd = to line edge), Cmd+A/C/X/V. Typed text is inserted here only when no IME handler is up.
pub fn apply_text_key(buf: &mut String, ev: &KeyDownEvent, cx: &mut App) -> bool {
    let (changed, copied) = edit(buf, ev, || cx.read_from_clipboard().and_then(|c| c.text()));
    if let Some(text) = copied {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
    changed
}

/// Pure editing step; `paste` is only called for Cmd+V. Returns (handled, text for the clipboard).
pub(super) fn edit(buf: &mut String, ev: &KeyDownEvent, paste: impl FnOnce() -> Option<String>) -> (bool, Option<String>) {
    let key = ev.keystroke.key.as_str();
    let m = &ev.keystroke.modifiers;
    let ime_types = passes_to_ime(ev);
    with(|st| {
        let addr = buf as *const String as usize;
        if st.field != addr {
            *st = EditState { field: addr, ime_ready: st.ime_ready, ..EditState::default() };
        }
        let mut sel = st.sel(buf);
        let mut rev = st.reversed;
        let len = buf.len();
        let cur = cursor_offset(&sel, rev, len);
        let mut copied = None;
        let handled = if m.platform && key.eq_ignore_ascii_case("a") {
            sel = 0..len;
            rev = false;
            true
        } else if m.platform && (key.eq_ignore_ascii_case("c") || key.eq_ignore_ascii_case("x")) {
            if !sel.is_empty() {
                copied = Some(buf[sel.clone()].to_string());
                if key.eq_ignore_ascii_case("x") {
                    delete_backward(buf, &mut sel, &mut rev);
                }
            }
            true
        } else if m.platform && key.eq_ignore_ascii_case("v") {
            if let Some(text) = paste() {
                apply_ime_replace(buf, &mut sel, &mut rev, &mut st.marked, None, text.trim());
            }
            true
        } else {
            match key {
                "left" | "right" | "home" | "end" | "up" | "down" => {
                    let target = match key {
                        "left" if m.platform => 0,
                        "right" if m.platform => len,
                        "home" | "up" => 0,
                        "end" | "down" => len,
                        "left" if m.alt => prev_word_boundary(buf, cur),
                        "right" if m.alt => next_word_boundary(buf, cur),
                        "left" if !sel.is_empty() && !m.shift => sel.start,
                        "right" if !sel.is_empty() && !m.shift => sel.end,
                        "left" => prev_char_boundary(buf, cur),
                        _ => next_char_boundary(buf, cur),
                    };
                    move_cursor(&mut sel, &mut rev, len, target, m.shift);
                    true
                }
                "backspace" | "delete" => {
                    // Alt/Cmd first widen an empty selection to the word / line edge before (or after) the caret.
                    if sel.is_empty() {
                        let back = key == "backspace";
                        let to = match (m.platform, m.alt, back) {
                            (true, _, true) => Some(0),
                            (true, _, false) => Some(len),
                            (_, true, true) => Some(prev_word_boundary(buf, cur)),
                            (_, true, false) => Some(next_word_boundary(buf, cur)),
                            _ => None,
                        };
                        if let Some(to) = to {
                            sel = cur.min(to)..cur.max(to);
                        }
                    }
                    if key == "backspace" {
                        delete_backward(buf, &mut sel, &mut rev);
                    } else {
                        delete_forward(buf, &mut sel, &mut rev);
                    }
                    st.marked = None;
                    true
                }
                _ if m.platform || m.control || m.alt || ime_types => false,
                _ => {
                    let typed = if key == "space" { Some(" ") } else { ev.keystroke.key_char.as_deref() };
                    match typed.filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                        Some(t) => {
                            apply_ime_replace(buf, &mut sel, &mut rev, &mut st.marked, None, t);
                            true
                        }
                        None => false,
                    }
                }
            }
        };
        st.sel = Some(sel);
        st.reversed = rev;
        st.marked_u16 = st.marked.clone().map(|r| range_utf8_to_utf16(buf, r));
        (handled, copied)
    })
}
