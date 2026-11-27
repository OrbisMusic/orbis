use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, EntityInputHandler, FontWeight, IntoElement, ParentElement,
    Pixels, Point, Styled, UTF16Selection, Window, div, prelude::*, px,
};
use std::ops::Range;

/// Renders the search input text with an accent underline on any active macOS IME marked range.
pub(super) fn render_input_text(
    query: &str,
    marked: Option<&Range<usize>>,
    has_input: bool,
    placeholder: &str,
    p: Palette,
) -> AnyElement {
    if query.is_empty() {
        return div().text_size(px(15.2)).text_color(p.muted).truncate().child(placeholder.to_string()).into_any_element();
    }
    if let Some(r) = marked
        && r.start <= r.end
        && r.end <= query.len()
        && query.is_char_boundary(r.start)
        && query.is_char_boundary(r.end)
    {
        return div()
            .flex().items_center().whitespace_nowrap().text_size(px(15.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
            .when(r.start > 0, |el| el.child(query[..r.start].to_string()))
            .child(div().border_b_1().border_color(p.accent).child(query[r.start..r.end].to_string()))
            .when(r.end < query.len(), |el| el.child(query[r.end..].to_string()))
            .into_any_element();
    }
    div()
        .text_size(px(15.2))
        .font_weight(if has_input { FontWeight::MEDIUM } else { FontWeight::NORMAL })
        .text_color(if has_input { p.ink } else { p.muted })
        .truncate()
        .child(query.to_string())
        .into_any_element()
}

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

fn range_utf16_to_utf8(s: &str, range: Range<usize>) -> Range<usize> {
    let start = utf16_to_utf8(s, range.start);
    let end = utf16_to_utf8(s, range.end).max(start);
    start..end
}

fn range_utf8_to_utf16(s: &str, range: Range<usize>) -> Range<usize> {
    utf8_to_utf16(s, range.start)..utf8_to_utf16(s, range.end)
}

fn valid_utf8_range(s: &str, r: Range<usize>) -> Option<Range<usize>> {
    (r.start <= r.end && r.end <= s.len() && s.is_char_boundary(r.start) && s.is_char_boundary(r.end)).then_some(r)
}

fn replace_ime_span(
    buf: &mut String,
    marked_range: &mut Option<Range<usize>>,
    range_utf16: Option<Range<usize>>,
    raw_text: &str,
) -> Range<usize> {
    let target = range_utf16
        .map(|r| range_utf16_to_utf8(buf, r))
        .or_else(|| marked_range.take().and_then(|r| valid_utf8_range(buf, r)))
        .unwrap_or(buf.len()..buf.len());
    let start = target.start;
    let clean = raw_text.replace(['\r', '\n'], " ");
    buf.replace_range(target, &clean);
    start..(start + clean.len())
}

/// Pure text-buffer helper applying an IME commit (`insertText:` or paste) onto `(buf, marked_range)`.
pub(crate) fn apply_ime_replace(
    buf: &mut String,
    marked_range: &mut Option<Range<usize>>,
    range_utf16: Option<Range<usize>>,
    text: &str,
) {
    let _ = replace_ime_span(buf, marked_range, range_utf16, text);
    *marked_range = None;
}

/// Pure text-buffer helper applying an IME composition update (`setMarkedText:`) onto `(buf, marked_range)`.
pub(crate) fn apply_ime_mark(
    buf: &mut String,
    marked_range: &mut Option<Range<usize>>,
    range_utf16: Option<Range<usize>>,
    new_text: &str,
) {
    let span = replace_ime_span(buf, marked_range, range_utf16, new_text);
    *marked_range = (!span.is_empty()).then_some(span);
}

impl OrbisApp {
    fn search_ime_active(&self) -> bool {
        self.nav == ActiveNav::Search && self.search_view.input_focused && self.modal.is_none()
    }
}

impl EntityInputHandler for OrbisApp {
    fn text_for_range(&mut self, range: Range<usize>, adjusted_range: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        if !self.search_ime_active() { return None; }
        let q = &self.search_view.query;
        let utf8 = range_utf16_to_utf8(q, range);
        *adjusted_range = Some(range_utf8_to_utf16(q, utf8.clone()));
        Some(q[utf8].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        if !self.search_ime_active() { return None; }
        let q = &self.search_view.query;
        let end_utf8 = self.search_view.marked_range.as_ref().map(|r| r.end.min(q.len())).unwrap_or(q.len());
        let end = utf8_to_utf16(q, end_utf8);
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        if !self.search_ime_active() { return None; }
        let r = self.search_view.marked_range.as_ref()?;
        Some(range_utf8_to_utf16(&self.search_view.query, r.clone()))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.search_view.marked_range.take().is_some() { cx.notify(); }
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        if !self.search_ime_active() { return; }
        apply_ime_replace(&mut self.search_view.query, &mut self.search_view.marked_range, range, text);
        self.on_search_query_changed(false, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(&mut self, range: Option<Range<usize>>, new_text: &str, _: Option<Range<usize>>, _: &mut Window, cx: &mut Context<Self>) {
        if !self.search_ime_active() { return; }
        apply_ime_mark(&mut self.search_view.query, &mut self.search_view.marked_range, range, new_text);
        self.on_search_query_changed(false, cx);
        cx.notify();
    }

    fn bounds_for_range(&mut self, _: Range<usize>, element_bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_ime_mark, apply_ime_replace, utf8_to_utf16, utf16_to_utf8};

    #[test]
    fn vietnamese_telex_ime_composition_and_commit_preserve_utf8_boundaries() {
        let mut buf = String::new();
        let mut marked = None;

        // Simulates macOS Vietnamese Telex typing "tiếng việt"
        apply_ime_mark(&mut buf, &mut marked, None, "t");
        apply_ime_mark(&mut buf, &mut marked, None, "ti");
        apply_ime_mark(&mut buf, &mut marked, None, "tiê");
        apply_ime_mark(&mut buf, &mut marked, None, "tiếng");
        assert_eq!(buf, "tiếng");
        assert_eq!(marked, Some(0.."tiếng".len()));

        apply_ime_replace(&mut buf, &mut marked, None, "tiếng ");
        assert_eq!(buf, "tiếng ");
        assert_eq!(marked, None);

        apply_ime_mark(&mut buf, &mut marked, None, "việt");
        assert_eq!(buf, "tiếng việt");
        let start = "tiếng ".len();
        assert_eq!(marked, Some(start..buf.len()));

        // Verify UTF-16 <-> UTF-8 conversion across multi-byte Vietnamese vowels
        let u16_start = utf8_to_utf16(&buf, start);
        assert_eq!(u16_start, 6);
        assert_eq!(utf16_to_utf8(&buf, u16_start), start);

        // Stale out-of-bounds marked_range must never panic on replace/mark.
        let mut short = "ab".to_string();
        let mut stale = Some(0..99);
        apply_ime_replace(&mut short, &mut stale, None, "c");
        assert_eq!(short, "abc");
        assert_eq!(stale, None);
    }
}
