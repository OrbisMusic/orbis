//! Shared editing + rendering for the app's single-line text fields (a `String` buffer each).
//!
//! Only one field takes keys at a time (`OrbisApp::active_text_buf`), so its caret, selection, IME
//! composition and hit-test layout live here once. The root render calls [`sync_field`] every frame:
//! when the active buffer changes, that state resets (caret at the end). Text input arrives two ways:
//! typed characters through the macOS input method (`EntityInputHandler` on `OrbisApp`, so Vietnamese
//! Telex/VNI compose correctly), everything else (arrows, delete, shortcuts) through [`apply_text_key`].

use crate::search::ime::{apply_ime_mark, apply_ime_replace, range_utf8_to_utf16, range_utf16_to_utf8, utf8_to_utf16, valid_utf8_range};
use crate::search::text_edit::{
    InputLayoutSnapshot, clamp_utf8_range, cursor_offset, delete_backward, delete_forward, index_for_window_x, move_cursor, next_char_boundary,
    next_word_boundary, prev_char_boundary, prev_word_boundary, word_range_at,
};
use crate::theme::Palette;
use gpui::{
    App, Bounds, ClipboardItem, Div, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Rgba, SharedString, Styled, TextRun,
    UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point, prelude::*, px, size,
};
use std::cell::RefCell;
use std::ops::Range;

#[derive(Default)]
struct EditState {
    /// Address of the active `String` — identifies the field.
    field: usize,
    /// `None` = caret at the end of the text.
    sel: Option<Range<usize>>,
    reversed: bool,
    marked: Option<Range<usize>>,
    /// `marked` in UTF-16 units, refreshed on every edit.
    marked_u16: Option<Range<usize>>,
    selecting: bool,
    /// The OrbisApp input handler is registered for this field (typed text then comes via the IME).
    ime_ready: bool,
    layout: InputLayoutSnapshot,
}

impl EditState {
    fn sel(&self, s: &str) -> Range<usize> {
        clamp_utf8_range(s, self.sel.clone().unwrap_or(s.len()..s.len()))
    }
}

thread_local! {
    static EDIT: RefCell<EditState> = RefCell::new(EditState::default());
}

fn with<R>(f: impl FnOnce(&mut EditState) -> R) -> R {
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
fn edit(buf: &mut String, ev: &KeyDownEvent, paste: impl FnOnce() -> Option<String>) -> (bool, Option<String>) {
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

fn mouse_down(ev: &MouseDownEvent) {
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

// ---- Rendering ----

/// Value or placeholder. The active field paints its caret (before the placeholder when empty), selection,
/// IME underline and scroll, and takes click / double-click / drag selection. Text size and weight come from the parent.
pub fn field_text(value: &str, placeholder: &str, active: bool, caret_h: f32, p: Palette) -> Div {
    let row = div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden();
    if !active {
        let (txt, color) = if value.is_empty() { (placeholder, p.muted) } else { (value, p.ink) };
        return row.child(div().min_w(p.px(0.0)).text_color(color).truncate().child(txt.to_string()));
    }
    let (value, placeholder) = (value.to_string(), placeholder.to_string());
    row.h(p.px(caret_h + 8.0))
        .cursor_text()
        .on_mouse_down(MouseButton::Left, |ev, window, _| {
            mouse_down(ev);
            window.refresh();
        })
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    let style = window.text_style();
                    let font_size = style.font_size.to_pixels(window.rem_size());
                    let line_h = p.px(caret_h + 4.0);
                    let y = bounds.top() + (bounds.size.height - line_h) * 0.5;
                    let caret = |x: Pixels, window: &mut Window| {
                        window.paint_quad(fill(Bounds { origin: point(x, y + px(1.0)), size: size(px(1.5), line_h - px(2.0)) }, p.accent));
                    };
                    let run = |len: usize, color: Rgba, underline: bool| TextRun {
                        len,
                        font: style.font(),
                        color: Hsla::from(color),
                        background_color: None,
                        strikethrough: None,
                        underline: underline.then_some(UnderlineStyle { thickness: px(1.5), color: Some(Hsla::from(p.accent)), wavy: false }),
                    };
                    if value.is_empty() {
                        let shaped = window.text_system().shape_line(
                            SharedString::from(placeholder.clone()),
                            font_size,
                            &[run(placeholder.len(), p.muted, false)],
                            None,
                        );
                        with(|st| st.layout = InputLayoutSnapshot { bounds, line: None, scroll_x: px(0.0) });
                        window.paint_layer(bounds, |window| {
                            caret(bounds.left(), window);
                            let _ = shaped.paint(point(bounds.left() + px(3.0), y), line_h, window, cx);
                        });
                        return;
                    }
                    let (sel, rev, marked, mut scroll_x) =
                        with(|st| (st.sel(&value), st.reversed, st.marked.clone().and_then(|r| valid_utf8_range(&value, r)), st.layout.scroll_x));
                    let runs: Vec<TextRun> = match &marked {
                        Some(mk) if !mk.is_empty() => [(mk.start, false), (mk.len(), true), (value.len() - mk.end, false)]
                            .into_iter()
                            .filter(|(l, _)| *l > 0)
                            .map(|(l, u)| run(l, p.ink, u))
                            .collect(),
                        _ => vec![run(value.len(), p.ink, false)],
                    };
                    let shaped = window.text_system().shape_line(SharedString::from(value.clone()), font_size, &runs, None);
                    let cursor_x = shaped.x_for_index(cursor_offset(&sel, rev, value.len()));
                    let view_w = (bounds.size.width - px(4.0)).max(px(16.0));
                    if shaped.width <= view_w {
                        scroll_x = px(0.0);
                    } else if cursor_x - scroll_x > view_w {
                        scroll_x = cursor_x - view_w;
                    } else if cursor_x < scroll_x {
                        scroll_x = cursor_x;
                    }
                    with(|st| st.layout = InputLayoutSnapshot { bounds, line: Some(shaped.clone()), scroll_x });
                    window.paint_layer(bounds, |window| {
                        let x0 = bounds.left() - scroll_x;
                        if !sel.is_empty() {
                            let (a, b) = (x0 + shaped.x_for_index(sel.start), x0 + shaped.x_for_index(sel.end));
                            window.paint_quad(fill(Bounds { origin: point(a, y), size: size((b - a).max(px(2.0)), line_h) }, Rgba { a: 0.3, ..p.accent }));
                        }
                        let _ = shaped.paint(point(x0, y), line_h, window, cx);
                        if sel.is_empty() {
                            caret(x0 + cursor_x, window);
                        }
                    });
                },
            )
            .size_full(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Keystroke, Modifiers};

    fn ev(key: &str, mods: Modifiers) -> KeyDownEvent {
        let plain = !mods.platform && !mods.control && !mods.alt;
        KeyDownEvent {
            keystroke: Keystroke { modifiers: mods, key: key.into(), key_char: (plain && key.chars().count() == 1).then(|| key.into()) },
            is_held: false,
        }
    }
    fn cmd() -> Modifiers {
        Modifiers { platform: true, ..Default::default() }
    }
    fn shift() -> Modifiers {
        Modifiers { shift: true, ..Default::default() }
    }
    fn none() -> Modifiers {
        Modifiers::default()
    }

    #[test]
    fn caret_selection_clipboard_and_ime_on_one_field() {
        sync_field(None); // no IME handler: typed keys insert directly
        let mut clip: Option<String> = None;
        let mut k = |b: &mut String, key: &str, m: Modifiers| {
            let pasted = clip.clone();
            let (_, out) = edit(b, &ev(key, m), || pasted);
            if out.is_some() {
                clip = out;
            }
        };
        let mut b = String::from("hello");

        k(&mut b, "left", none());
        k(&mut b, "left", none());
        k(&mut b, "X", none());
        assert_eq!(b, "helXlo");
        k(&mut b, "backspace", none());

        // Shift+← selects; typing replaces the selection.
        k(&mut b, "left", shift());
        k(&mut b, "left", shift());
        k(&mut b, "Z", none());
        assert_eq!(b, "hZlo");

        // Cmd+A, copy, type replaces, paste inserts at the caret.
        k(&mut b, "a", cmd());
        k(&mut b, "c", cmd());
        k(&mut b, "q", none());
        k(&mut b, "v", cmd());
        assert_eq!(b, "qhZlo");

        // Cmd+Backspace deletes to the line start.
        k(&mut b, "backspace", cmd());
        assert_eq!(b, "");

        // IME: Vietnamese Telex composition then commit at the caret.
        let mut v = String::from("xin ");
        k(&mut v, "end", none());
        ime_replace(&mut v, None, "chà", true);
        ime_replace(&mut v, None, "chào", true);
        assert_eq!(v, "xin chào");
        assert!(ime_marked(&v).is_some());
        ime_replace(&mut v, None, "chào", false);
        assert_eq!(v, "xin chào");
        assert!(ime_marked(&v).is_none());
        k(&mut v, "left", none());
        k(&mut v, "backspace", none());
        assert_eq!(v, "xin cho");
    }
}
