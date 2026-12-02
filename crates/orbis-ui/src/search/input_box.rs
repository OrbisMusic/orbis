use super::ime::{apply_ime_replace, valid_utf8_range};
use super::text_edit::{
    InputLayoutSnapshot, clamp_utf8_range, cursor_offset, delete_backward, delete_forward, index_for_window_x, move_cursor, next_char_boundary,
    next_word_boundary, prev_char_boundary, prev_word_boundary, word_range_at,
};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, ElementInputHandler, Font, FontWeight, Hsla, IntoElement, KeyDownEvent, MouseDownEvent, Pixels, Point, Rgba,
    SharedString, Styled, TextRun, UnderlineStyle, Window, canvas, div, fill, point, prelude::*, px, size,
};
use std::ops::Range;

/// Renders single-line search text (or placeholder), selection highlight, IME underline, and caret.
pub(super) fn render_search_input_canvas(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.search_view;
    let query = st.query.clone();
    let placeholder = t(app.session.locale, "search.placeholder").to_string();
    let focused = st.input_focused;
    let ime_active = focused && app.modal.is_none();
    let marked = st.marked_range.as_ref().and_then(|r| valid_utf8_range(&query, r.clone()));
    let sel = clamp_utf8_range(&query, st.selected_range.clone());
    let cursor = cursor_offset(&sel, st.selection_reversed, query.len());
    let layout_slot = st.input_layout.clone();
    let focus_handle = app.focus_handle.clone();
    let entity = cx.entity();

    div()
        .flex_1()
        .h_full()
        .min_w(p.px(0.0))
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    if ime_active {
                        window.handle_input(&focus_handle, ElementInputHandler::new(bounds, entity.clone()), cx);
                    }
                    let mut base_style = window.text_style();
                    let font_size = px(15.2);
                    let line_h = px(20.0);
                    let y = bounds.top() + (bounds.size.height - line_h) * 0.5;

                    if query.is_empty() {
                        base_style.font_weight = FontWeight::NORMAL;
                        let run = TextRun {
                            len: placeholder.len(),
                            font: base_style.font(),
                            color: Hsla::from(p.muted),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let shaped = window.text_system().shape_line(SharedString::from(placeholder), font_size, &[run], None);
                        *layout_slot.borrow_mut() = InputLayoutSnapshot { bounds, line: None, scroll_x: px(0.0) };
                        window.paint_layer(bounds, |window| {
                            if focused {
                                paint_caret(bounds.left(), y, line_h, p.accent, window);
                            }
                            let _ = shaped.paint(point(bounds.left(), y), line_h, window, cx);
                        });
                        return;
                    }

                    base_style.font_weight = FontWeight::MEDIUM;
                    let runs = build_query_runs(&query, marked.as_ref(), base_style.font(), Hsla::from(p.ink), Hsla::from(p.accent));
                    let shaped = window.text_system().shape_line(SharedString::from(query.clone()), font_size, &runs, None);
                    let cursor_x = shaped.x_for_index(cursor);
                    let mut scroll_x = layout_slot.borrow().scroll_x;
                    let view_w = (bounds.size.width - px(4.0)).max(p.px(16.0));
                    if shaped.width <= view_w {
                        scroll_x = px(0.0);
                    } else if cursor_x - scroll_x > view_w {
                        scroll_x = cursor_x - view_w;
                    } else if cursor_x < scroll_x {
                        scroll_x = cursor_x;
                    }

                    *layout_slot.borrow_mut() = InputLayoutSnapshot { bounds, line: Some(shaped.clone()), scroll_x };
                    window.paint_layer(bounds, |window| {
                        let text_x = bounds.left() - scroll_x;
                        if !sel.is_empty() {
                            let sx1 = text_x + shaped.x_for_index(sel.start);
                            let sx2 = text_x + shaped.x_for_index(sel.end);
                            window.paint_quad(fill(
                                Bounds { origin: point(sx1, y), size: size((sx2 - sx1).max(p.px(2.0)), line_h) },
                                Rgba { a: 0.28, ..p.accent },
                            ));
                        }
                        let _ = shaped.paint(point(text_x, y), line_h, window, cx);
                        if focused && sel.is_empty() {
                            paint_caret(text_x + cursor_x, y, line_h, p.accent, window);
                        }
                    });
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn paint_caret(x: Pixels, y: Pixels, line_h: Pixels, color: Rgba, window: &mut Window) {
    window.paint_quad(fill(Bounds { origin: point(x, y + px(1.0)), size: size(px(2.0), line_h - px(2.0)) }, color));
}

fn build_query_runs(query: &str, marked: Option<&Range<usize>>, font: Font, ink: Hsla, accent: Hsla) -> Vec<TextRun> {
    if let Some(m) = marked
        && !m.is_empty()
    {
        let mut runs = Vec::with_capacity(3);
        if m.start > 0 {
            runs.push(TextRun { len: m.start, font: font.clone(), color: ink, background_color: None, underline: None, strikethrough: None });
        }
        runs.push(TextRun {
            len: m.len(),
            font: font.clone(),
            color: ink,
            background_color: None,
            underline: Some(UnderlineStyle { thickness: px(1.5), color: Some(accent), wavy: false }),
            strikethrough: None,
        });
        if m.end < query.len() {
            runs.push(TextRun { len: query.len() - m.end, font, color: ink, background_color: None, underline: None, strikethrough: None });
        }
        return runs;
    }
    vec![TextRun { len: query.len(), font, color: ink, background_color: None, underline: None, strikethrough: None }]
}

pub(crate) fn handle_search_mouse_down(app: &mut OrbisApp, ev: &MouseDownEvent, cx: &mut Context<'_, OrbisApp>) {
    app.search_view.input_focused = true;
    app.search_view.marked_range = None;
    let len = app.search_view.query.len();
    let idx = index_for_window_x(&app.search_view.input_layout.borrow(), ev.position.x).min(len);
    match ev.click_count {
        0 | 1 => {
            move_cursor(&mut app.search_view.selected_range, &mut app.search_view.selection_reversed, len, idx, ev.modifiers.shift);
            app.search_view.selecting = true;
        }
        2 => {
            app.search_view.selected_range = word_range_at(&app.search_view.query, idx);
            app.search_view.selection_reversed = false;
            app.search_view.selecting = false;
        }
        _ => {
            app.search_view.selected_range = 0..len;
            app.search_view.selection_reversed = false;
            app.search_view.selecting = false;
        }
    }
    app.invalidate(crate::region_views::Dirty::stage_page(), cx);
}

pub(crate) fn handle_search_mouse_drag(app: &mut OrbisApp, pos: Point<Pixels>) {
    if !app.search_view.selecting {
        return;
    }
    let len = app.search_view.query.len();
    let idx = index_for_window_x(&app.search_view.input_layout.borrow(), pos.x).min(len);
    move_cursor(&mut app.search_view.selected_range, &mut app.search_view.selection_reversed, len, idx, true);
}

pub(crate) fn handle_search_key_down(app: &mut OrbisApp, ev: &KeyDownEvent, cx: &mut Context<'_, OrbisApp>) -> bool {
    let key = ev.keystroke.key.as_str();
    let mods = &ev.keystroke.modifiers;
    let st = &mut app.search_view;

    if mods.platform && key.eq_ignore_ascii_case("a") {
        st.marked_range = None;
        st.selected_range = 0..st.query.len();
        st.selection_reversed = false;
    } else if mods.platform && (key.eq_ignore_ascii_case("c") || key.eq_ignore_ascii_case("x")) {
        let sel = clamp_utf8_range(&st.query, st.selected_range.clone());
        if !sel.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(st.query[sel].to_string()));
            if key.eq_ignore_ascii_case("x") && delete_backward(&mut st.query, &mut st.selected_range, &mut st.selection_reversed) {
                st.marked_range = None;
                app.on_search_query_changed(false, cx);
            }
        }
    } else if mods.platform && key.eq_ignore_ascii_case("v") {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            apply_ime_replace(&mut st.query, &mut st.selected_range, &mut st.selection_reversed, &mut st.marked_range, None, text.trim());
            app.on_search_query_changed(true, cx);
        }
    } else if mods.platform && key == "backspace" {
        st.clear_query();
    } else if key == "backspace" || key == "delete" {
        if st.marked_range.is_none() {
            let changed = if key == "backspace" {
                delete_backward(&mut st.query, &mut st.selected_range, &mut st.selection_reversed)
            } else {
                delete_forward(&mut st.query, &mut st.selected_range, &mut st.selection_reversed)
            };
            if changed {
                app.on_search_query_changed(false, cx);
            }
        }
    } else if key == "enter" {
        st.marked_range = None;
        app.on_search_query_changed(true, cx);
    } else if matches!(key, "left" | "right" | "home" | "end" | "up" | "down" | "tab") {
        if st.marked_range.is_some() {
            return true;
        }
        let len = st.query.len();
        let cur = cursor_offset(&st.selected_range, st.selection_reversed, len);
        let target = match key {
            "left" if mods.platform => 0,
            "right" if mods.platform => len,
            "home" | "up" => 0,
            "end" | "down" => len,
            "left" if mods.alt => prev_word_boundary(&st.query, cur),
            "right" if mods.alt => next_word_boundary(&st.query, cur),
            "left" => {
                if !st.selected_range.is_empty() && !mods.shift {
                    st.selected_range.start
                } else {
                    prev_char_boundary(&st.query, cur)
                }
            }
            "right" => {
                if !st.selected_range.is_empty() && !mods.shift {
                    st.selected_range.end
                } else {
                    next_char_boundary(&st.query, cur)
                }
            }
            _ => cur,
        };
        if key != "tab" {
            move_cursor(&mut st.selected_range, &mut st.selection_reversed, len, target, mods.shift);
        }
    } else {
        return !mods.platform && !mods.control;
    }
    cx.stop_propagation();
    app.invalidate(crate::region_views::Dirty::stage_page(), cx);
    true
}
