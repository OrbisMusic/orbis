use super::ime::mouse_down;
use super::with;
use crate::search::ime::valid_utf8_range;
use crate::search::text_edit::{InputLayoutSnapshot, cursor_offset};
use crate::theme::Palette;
use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Div, EntityId, Hsla, InteractiveElement, MouseButton, ParentElement, Pixels, Rgba, SharedString, Styled, TextRun, UnderlineStyle, Window, canvas,
    div, fill, point, px, size,
};

/// Value or placeholder. The active field paints its caret (before the placeholder when empty), selection,
/// IME underline and scroll, and takes click / double-click / drag selection. Text size and weight come from the parent.
pub fn field_text(value: &str, placeholder: &str, active: bool, caret_h: f32, p: Palette) -> Div {
    let row = div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden();
    if !active {
        let (txt, color) = if value.is_empty() { (placeholder, p.muted) } else { (value, p.ink) };
        return row.child(div().min_w(p.px(0.0)).text_color(color).truncate().child(txt.to_string()));
    }
    let (value, placeholder) = (value.to_string(), placeholder.to_string());
    // The view drawing this field, recorded at prepaint: a click repaints only it, not every cached view.
    let owner = Rc::new(Cell::new(None::<EntityId>));
    let owner_at_prepaint = owner.clone();
    row.h(p.px(caret_h + 8.0))
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
            mouse_down(ev);
            if let Some(view) = owner.get() {
                cx.notify(view);
            }
        })
        .child(
            canvas(
                move |_, window, _| owner_at_prepaint.set(Some(window.current_view())),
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
