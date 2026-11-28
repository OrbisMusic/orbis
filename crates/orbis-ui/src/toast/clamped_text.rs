use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, SharedString, Size, TextAlign, TextStyle, Window, WrappedLine, px, size,
};
use std::{cell::RefCell, rc::Rc};

/// Collapses newlines and consecutive whitespace so multi-line errors flow cleanly across toast lines.
pub(super) fn normalize_toast_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for word in raw.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

#[derive(Default)]
struct ClampedLayout {
    wrap_width: Option<Pixels>,
    size: Size<Pixels>,
    bounds: Option<Bounds<Pixels>>,
    line_height: Pixels,
    text_align: TextAlign,
    lines: Vec<WrappedLine>,
}

/// Multi-line text element that wraps to `wrap_width`, caps height at `max_lines`, and ends line `N` with `…`.
pub(super) struct ClampedToastText {
    text: SharedString,
    max_lines: usize,
    layout: Rc<RefCell<Option<ClampedLayout>>>,
}

impl ClampedToastText {
    pub(super) fn new(text: impl Into<SharedString>, max_lines: usize) -> Self {
        Self { text: text.into(), max_lines: max_lines.max(1), layout: Rc::new(RefCell::new(None)) }
    }
}

impl IntoElement for ClampedToastText {
    type Element = Self;
    fn into_element(self) -> Self::Element { self }
}

fn shape_clamped_lines(
    text: &SharedString,
    text_style: &TextStyle,
    font_size: Pixels,
    wrap_width: Option<Pixels>,
    max_lines: usize,
    window: &mut Window,
    cx: &mut App,
) -> Vec<WrappedLine> {
    let ts = window.text_system();
    let run = text_style.to_run(text.len());
    let Ok(lines) = ts.shape_text(text.clone(), font_size, &[run], wrap_width, None) else {
        return Vec::new();
    };
    let lines: Vec<WrappedLine> = lines.into_iter().collect();
    let (Some(w), Some(first)) = (wrap_width, lines.first()) else {
        return lines;
    };
    let boundaries = first.wrap_boundaries();
    if boundaries.len() < max_lines {
        return lines;
    }

    let byte_at = |ix: usize| -> Option<usize> {
        let wb = boundaries.get(ix)?;
        first.runs().get(wb.run_ix)?.glyphs.get(wb.glyph_ix).map(|g| g.index)
    };
    let (head, tail_start) = if max_lines == 1 {
        ("", 0)
    } else if let Some(ix) = byte_at(max_lines - 2).filter(|&i| text.is_char_boundary(i)) {
        (text[..ix].trim_end(), ix)
    } else {
        return lines;
    };

    let tail_raw = &text[tail_start..];
    let lead = tail_raw.len() - tail_raw.trim_start().len();
    let tail = &tail_raw[lead..];
    let next_bound = byte_at(max_lines - 1)
        .and_then(|ix| ix.checked_sub(tail_start + lead))
        .unwrap_or(tail.len())
        .min(tail.len());

    let last_line = truncate_tail_with_ellipsis(tail, next_bound, text_style, font_size, w, window, cx);
    let combined: SharedString = if head.is_empty() { last_line.into() } else { format!("{head}\n{last_line}").into() };
    let run = text_style.to_run(combined.len());
    window
        .text_system()
        .shape_text(combined, font_size, &[run], Some(w), Some(max_lines))
        .map(|ls| ls.into_iter().collect())
        .unwrap_or(lines)
}

fn truncate_tail_with_ellipsis(
    tail: &str,
    fallback_end: usize,
    text_style: &TextStyle,
    font_size: Pixels,
    max_w: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> String {
    let mut wrapper = cx.text_system().line_wrapper(text_style.font(), font_size);
    let mut runs = vec![text_style.to_run(tail.len())];
    let candidate = wrapper.truncate_line(SharedString::from(tail.to_string()), max_w, "…", &mut runs);
    let mut end = candidate.as_ref().strip_suffix('…').map_or(fallback_end, |p| p.len().min(tail.len()));
    while end > 0 && !tail.is_char_boundary(end) {
        end -= 1;
    }

    loop {
        let stem = tail[..end].trim_end();
        let formatted = if stem.is_empty() { "…".to_string() } else { format!("{stem}…") };
        let run = text_style.to_run(formatted.len());
        if window.text_system().shape_line(SharedString::from(formatted.clone()), font_size, &[run], None).width <= max_w || end == 0 {
            return formatted;
        }
        let Some((prev_ix, _)) = tail[..end].char_indices().next_back() else {
            return "…".to_string();
        };
        end = prev_ix;
    }
}

impl Element for ClampedToastText {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> { None }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> { None }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, ()) {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = text_style.line_height.to_pixels(font_size.into(), window.rem_size());
        let (text, max_lines, state) = (self.text.clone(), self.max_lines, self.layout.clone());

        let layout_id = window.request_measured_layout(Default::default(), move |known, avail, window, cx| {
            let wrap_width = known.width.or(match avail.width {
                gpui::AvailableSpace::Definite(x) => Some(x),
                _ => None,
            });
            if let Some(prev) = state.borrow().as_ref()
                && (wrap_width.is_none() || prev.wrap_width == wrap_width)
            {
                return prev.size;
            }
            let lines = shape_clamped_lines(&text, &text_style, font_size, wrap_width, max_lines, window, cx);
            let mut measured: Size<Pixels> = Size::default();
            for line in &lines {
                let ls = line.size(line_height);
                measured.height += ls.height;
                measured.width = measured.width.max(ls.width).ceil();
            }
            if lines.is_empty() {
                measured = size(px(0.0), line_height);
            }
            *state.borrow_mut() = Some(ClampedLayout {
                wrap_width,
                size: measured,
                bounds: None,
                line_height,
                text_align: text_style.text_align,
                lines,
            });
            measured
        });
        (layout_id, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut Window, _: &mut App) {
        if let Some(st) = self.layout.borrow_mut().as_mut() {
            st.bounds = Some(bounds);
        }
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let borrow = self.layout.borrow();
        let (Some(st), Some(bounds)) = (borrow.as_ref(), borrow.as_ref().and_then(|s| s.bounds)) else { return };
        let mut origin = bounds.origin;
        for line in &st.lines {
            let _ = line.paint(origin, st.line_height, st.text_align, Some(bounds), window, cx);
            origin.y += line.size(st.line_height).height;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_toast_text;

    #[test]
    fn normalize_toast_text_collapses_newlines_and_spaces() {
        assert_eq!(
            normalize_toast_text("  Google Gemini:\n  error:   invalid\tmodel  \n"),
            "Google Gemini: error: invalid model"
        );
        assert_eq!(normalize_toast_text("   \n\t "), "");
    }
}
