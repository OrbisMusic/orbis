use super::text_edit::{clamp_utf8_range, index_for_window_x};
use crate::state::{ActiveNav, OrbisApp};
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use std::ops::Range;

/// Converts a UTF-16 code-unit offset (macOS Cocoa `NSRange`) into a valid UTF-8 byte offset in `s`.
pub(crate) fn utf16_to_utf8(s: &str, utf16_offset: usize) -> usize {
    let mut u16_pos = 0_usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_pos >= utf16_offset {
            return byte_idx;
        }
        u16_pos += ch.len_utf16();
    }
    s.len()
}

/// Converts a UTF-8 byte offset into a UTF-16 code-unit offset in `s`.
pub(crate) fn utf8_to_utf16(s: &str, utf8_offset: usize) -> usize {
    let clamped = utf8_offset.min(s.len());
    let mut boundary = clamped;
    while boundary > 0 && !s.is_char_boundary(boundary) {
        boundary -= 1;
    }
    s[..boundary].encode_utf16().count()
}

pub(crate) fn range_utf16_to_utf8(s: &str, range: Range<usize>) -> Range<usize> {
    let start = utf16_to_utf8(s, range.start);
    let end = utf16_to_utf8(s, range.end).max(start);
    start..end
}

pub(crate) fn range_utf8_to_utf16(s: &str, range: Range<usize>) -> Range<usize> {
    utf8_to_utf16(s, range.start)..utf8_to_utf16(s, range.end)
}

pub(crate) fn valid_utf8_range(s: &str, r: Range<usize>) -> Option<Range<usize>> {
    (r.start <= r.end && r.end <= s.len() && s.is_char_boundary(r.start) && s.is_char_boundary(r.end)).then_some(r)
}

fn replace_ime_span(
    buf: &mut String,
    sel: &mut Range<usize>,
    reversed: &mut bool,
    marked_range: &mut Option<Range<usize>>,
    range_utf16: Option<Range<usize>>,
    raw_text: &str,
) -> Range<usize> {
    let target = range_utf16
        .map(|r| range_utf16_to_utf8(buf, r))
        .or_else(|| marked_range.take().and_then(|r| valid_utf8_range(buf, r)))
        .unwrap_or_else(|| clamp_utf8_range(buf, sel.clone()));
    let start = target.start;
    let clean = raw_text.replace(['\r', '\n'], " ");
    buf.replace_range(target, &clean);
    let end = start + clean.len();
    *sel = end..end;
    *reversed = false;
    start..end
}

/// Pure text-buffer helper applying an IME commit (`insertText:` or paste) onto `(buf, sel, marked_range)`.
pub(crate) fn apply_ime_replace(
    buf: &mut String,
    sel: &mut Range<usize>,
    reversed: &mut bool,
    marked_range: &mut Option<Range<usize>>,
    range_utf16: Option<Range<usize>>,
    text: &str,
) {
    let _ = replace_ime_span(buf, sel, reversed, marked_range, range_utf16, text);
    *marked_range = None;
}

/// Pure text-buffer helper applying an IME composition update (`setMarkedText:`) onto `(buf, sel, marked_range)`.
pub(crate) fn apply_ime_mark(
    buf: &mut String,
    sel: &mut Range<usize>,
    reversed: &mut bool,
    marked_range: &mut Option<Range<usize>>,
    range_utf16: Option<Range<usize>>,
    new_text: &str,
) {
    let span = replace_ime_span(buf, sel, reversed, marked_range, range_utf16, new_text);
    *marked_range = (!span.is_empty()).then_some(span);
}

impl OrbisApp {
    fn search_ime_active(&self) -> bool {
        self.nav == ActiveNav::Search && self.search_view.input_focused && self.modal.is_none() && self.spotlight.window.is_none()
    }
}

impl EntityInputHandler for OrbisApp {
    fn text_for_range(&mut self, range: Range<usize>, adjusted_range: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<String> {
        if !self.search_ime_active() {
            return self.active_text_buf().map(|b| crate::text_field::ime_text_for_range(b, range, adjusted_range));
        }
        let q = &self.search_view.query;
        let utf8 = range_utf16_to_utf8(q, range);
        *adjusted_range = Some(range_utf8_to_utf16(q, utf8.clone()));
        Some(q[utf8].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<'_, Self>) -> Option<UTF16Selection> {
        if !self.search_ime_active() {
            return self.active_text_buf().map(|b| crate::text_field::ime_selection(b));
        }
        let q = &self.search_view.query;
        let sel = clamp_utf8_range(q, self.search_view.selected_range.clone());
        Some(UTF16Selection { range: range_utf8_to_utf16(q, sel), reversed: self.search_view.selection_reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Range<usize>> {
        if !self.search_ime_active() {
            // `&self` here: the field state keeps its own marked range; the buffer is only needed for UTF-16 offsets.
            return crate::text_field::ime_marked_any();
        }
        let r = self.search_view.marked_range.as_ref()?;
        Some(range_utf8_to_utf16(&self.search_view.query, r.clone()))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.search_view.marked_range.take().is_some() | crate::text_field::ime_unmark() {
            self.repaint_text_field(cx);
        }
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.search_ime_active() {
            if let Some(buf) = self.active_text_buf() {
                crate::text_field::ime_replace(buf, range, text, false);
                self.on_text_field_edited(cx);
                self.repaint_text_field(cx);
            }
            return;
        }
        apply_ime_replace(
            &mut self.search_view.query,
            &mut self.search_view.selected_range,
            &mut self.search_view.selection_reversed,
            &mut self.search_view.marked_range,
            range,
            text,
        );
        self.on_search_query_changed(false, cx);
        self.invalidate(crate::region_views::Dirty::stage_page(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.search_ime_active() {
            if let Some(buf) = self.active_text_buf() {
                crate::text_field::ime_replace(buf, range, new_text, true);
                self.on_text_field_edited(cx);
                self.repaint_text_field(cx);
            }
            return;
        }
        apply_ime_mark(
            &mut self.search_view.query,
            &mut self.search_view.selected_range,
            &mut self.search_view.selection_reversed,
            &mut self.search_view.marked_range,
            range,
            new_text,
        );
        self.on_search_query_changed(false, cx);
        self.invalidate(crate::region_views::Dirty::stage_page(), cx);
    }

    fn bounds_for_range(&mut self, _: Range<usize>, element_bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Bounds<Pixels>> {
        // Plain fields register the handler at the window root; place the IME popup at the field itself.
        Some(if self.search_ime_active() { element_bounds } else { crate::text_field::ime_bounds() })
    }

    fn character_index_for_point(&mut self, point: Point<Pixels>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<usize> {
        if !self.search_ime_active() {
            return self.active_text_buf().map(|b| crate::text_field::ime_index_for_x(b, point.x));
        }
        let idx = index_for_window_x(&self.search_view.input_layout.borrow(), point.x);
        Some(utf8_to_utf16(&self.search_view.query, idx))
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_ime_mark, apply_ime_replace, utf8_to_utf16, utf16_to_utf8};

    #[test]
    fn vietnamese_telex_ime_composition_and_commit_preserve_utf8_boundaries() {
        let mut buf = String::new();
        let mut sel = 0..0;
        let mut rev = false;
        let mut marked = None;

        apply_ime_mark(&mut buf, &mut sel, &mut rev, &mut marked, None, "t");
        apply_ime_mark(&mut buf, &mut sel, &mut rev, &mut marked, None, "ti");
        apply_ime_mark(&mut buf, &mut sel, &mut rev, &mut marked, None, "tiê");
        apply_ime_mark(&mut buf, &mut sel, &mut rev, &mut marked, None, "tiếng");
        assert_eq!(buf, "tiếng");
        assert_eq!(marked, Some(0.."tiếng".len()));

        apply_ime_replace(&mut buf, &mut sel, &mut rev, &mut marked, None, "tiếng ");
        assert_eq!(buf, "tiếng ");
        assert_eq!(marked, None);

        apply_ime_mark(&mut buf, &mut sel, &mut rev, &mut marked, None, "việt");
        assert_eq!(buf, "tiếng việt");
        let start = "tiếng ".len();
        assert_eq!(marked, Some(start..buf.len()));

        let u16_start = utf8_to_utf16(&buf, start);
        assert_eq!(u16_start, 6);
        assert_eq!(utf16_to_utf8(&buf, u16_start), start);

        // Double-click selection is replaced seamlessly by IME commit.
        let mut selected = "bach goldberg".to_string();
        let mut s_sel = 0..4;
        let mut s_rev = false;
        let mut s_mark = None;
        apply_ime_replace(&mut selected, &mut s_sel, &mut s_rev, &mut s_mark, None, "chopin");
        assert_eq!(selected, "chopin goldberg");
        assert_eq!(s_sel, 6..6);
    }
}
