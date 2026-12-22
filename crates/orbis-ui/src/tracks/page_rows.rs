use super::state::TableScope;
use super::table_row::render_track_table_row;
use crate::shell_materializer::{stretch_base, stretch_rows};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Pixels, ScrollHandle, Styled, canvas, div, point, px};
use orbis_types::Track;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// Where a page-embedded list sat at the last paint: the window px of its first laid out row, the viewport height, and
/// the px of the rows above that one (0 unless the list is a stretch of a longer one, see `stretch_from`).
#[derive(Debug, Clone, Default)]
pub struct RowWindow(Rc<Cell<(f32, f32, f32)>>);

impl RowWindow {
    /// (list top in window px, viewport height px), as if every row were laid out: a few px off at the end of a million rows.
    pub fn get(&self) -> (f32, f32) {
        let (top, vh, above) = self.0.get();
        (top - above, vh)
    }

    /// The window px of the first row laid out.
    pub fn laid_top(&self) -> f32 {
        self.0.get().0
    }
}

/// Table rows are a fixed height (see `render_track_table_row`).
pub const TABLE_ROW_H: f32 = 62.0;
const OVERSCAN: usize = 6;

/// Rows of a list `top` px below the window top that intersect a `vh` px viewport, plus overscan.
pub fn row_range(top: f32, vh: f32, row_h: f32, count: usize) -> Range<usize> {
    if row_h <= 0.0 {
        return 0..count;
    }
    let first = ((-top) / row_h).floor().max(0.0) as usize;
    let last = ((vh - top) / row_h).ceil().max(0.0) as usize;
    first.saturating_sub(OVERSCAN).min(count)..last.saturating_add(OVERSCAN).min(count)
}

/// A uniform-height list inside a page that scrolls as a whole, where `uniform_list` cannot virtualize: playback
/// redraws every frame, so only rows near the viewport are built and spacers keep the scroll height.
pub fn windowed_rows(win: &RowWindow, count: usize, row_h: Pixels, row: impl FnMut(usize) -> AnyElement) -> Div {
    windowed_stretch(win, 0..count, row_h, || true, row)
}

/// [`windowed_rows`] of the rows `laid` only; when `settled` says no after layout, the page is built again.
fn windowed_stretch(win: &RowWindow, laid: Range<usize>, row_h: Pixels, settled: impl Fn() -> bool + 'static, mut row: impl FnMut(usize) -> AnyElement) -> Div {
    let h = f32::from(row_h);
    let above = laid.start as f32 * h;
    let (top, vh, was_above) = win.0.get();
    // Rows counted from `laid.start`. The same sum as in the canvas below, or a rounding difference would redraw forever.
    let range = row_range(top + (above - was_above), vh, h, laid.len());
    let (win, shown) = (win.clone(), range.clone());
    let len = laid.len();
    div()
        .relative()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .child(
            canvas(
                move |b, window, _| {
                    let (top, vh) = (f32::from(b.origin.y), f32::from(window.viewport_size().height));
                    win.0.set((top, vh, above));
                    // Scrolled (or laid out) past what was built: build again from the new position.
                    if row_range(top, vh, h, len) != shown || !settled() {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(div().flex_shrink_0().h(row_h * range.start as f32))
        .children(range.clone().map(|n| row(laid.start + n)))
        .child(div().flex_shrink_0().h(row_h * (len - range.end) as f32))
}

/// The first row to lay out in a page scrolled to `y`, when it was `base`. A px position is an f32, exact only to 4 px at
/// the end of a million rows, so a long table lays out a stretch of its rows and moves it along while scrolling.
fn stretch_from(base: usize, y: f32, row: f32, count: usize) -> usize {
    // The very top is the top of the list: the wheel cannot cross a quarter of a stretch in one frame, so something else
    // (a new page, a shorter list) put the page there.
    if y > -1.0 { 0 } else { stretch_base(base, -y, row, stretch_rows(row), count) }
}

/// Moves the stretch when the page is near an end of it, without a visible jump; returns the rows to lay out.
fn move_stretch(scroll: &ScrollHandle, base: &Cell<usize>, row: f32, count: usize) -> Range<usize> {
    let (at, old) = (scroll.offset(), base.get());
    let new = stretch_from(old, f32::from(at.y), row, count);
    if new != old {
        base.set(new);
        if f32::from(at.y) <= -1.0 {
            scroll.set_offset(point(at.x, at.y + px((new as f32 - old as f32) * row)));
        }
    }
    new..count.min(new + stretch_rows(row))
}

/// Where a jump to row `target` puts the stretch: around it.
pub(crate) fn stretch_around(target: usize, row: f32, count: usize) -> usize {
    let span = stretch_rows(row);
    target.saturating_sub(span / 2).min(count.saturating_sub(span))
}

/// The rows of a page's track table (album / artist / genre / favorites / playlist): `row_at(n)` gives the n-th
/// visible row's track and playlist slot.
pub fn render_page_table_rows<'a>(
    scope: TableScope,
    count: usize,
    row_at: impl Fn(usize) -> Option<(&'a Track, Option<usize>)>,
    app: &'a OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> Div {
    let cur_id = app.current_track().map_or("", |t| t.id.as_str());
    let is_live = app.is_playing();
    let liked = app.liked_set();
    let row_h = p.px(TABLE_ROW_H);
    let h = f32::from(row_h);
    let (scroll, base) = (app.nav_history.current_scroll(), app.nav_history.current_base());
    // Only the page being shown scrolls with the history entry's handle.
    let shown = app.active_table_scope() == Some(scope);
    let laid = if shown { move_stretch(&scroll, &base, h, count) } else { 0..count };
    let settled = move || !shown || stretch_from(base.get(), f32::from(scroll.offset().y), h, count) == base.get();
    windowed_stretch(&app.table_view(scope).row_window, laid, row_h, settled, |n| {
        let Some((tr, slot)) = row_at(n) else { return div().h(row_h).into_any_element() };
        let is_cur = tr.id == cur_id;
        render_track_table_row(scope, tr, n + 1, slot, is_cur, is_cur && is_live, liked.contains(tr.id.as_str()), app, p, cx)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_range_covers_viewport_with_overscan() {
        // List starts below the fold: only the first rows that reach into the viewport.
        assert_eq!(row_range(500.0, 800.0, 100.0, 1000), 0..9);
        // Scrolled 10 rows past the list top.
        assert_eq!(row_range(-1000.0, 800.0, 100.0, 1000), 4..24);
        // List entirely above the viewport, and a short list.
        assert_eq!(row_range(-200_000.0, 800.0, 100.0, 1000), 1000..1000);
        assert_eq!(row_range(0.0, 800.0, 100.0, 3), 0..3);
    }

    #[test]
    fn a_million_rows_scroll_through_without_a_jump() {
        let (count, row) = (1_000_000, 62.0);
        let (scroll, base) = (ScrollHandle::new(), Cell::new(0));
        let mut seen = 0.0_f64;
        // Down in steps of 500,000 px: the row under the top edge moves by exactly that each time, stretch moves included.
        while seen < 60_000_000.0 {
            let at = scroll.offset();
            scroll.set_offset(point(at.x, at.y - px(500_000.0)));
            seen += 500_000.0;
            let laid = move_stretch(&scroll, &base, row, count);
            let y = -f64::from(f32::from(scroll.offset().y));
            assert!((laid.start as f64 * 62.0 + y - seen).abs() < 1.0, "at {seen}: row {} + {y}", laid.start);
            assert!(y < 4_000_000.0, "positions stay exact");
            assert_eq!(stretch_from(base.get(), -y as f32, row, count), base.get(), "one move is enough");
        }
        assert!(base.get() > 900_000);
        // Put at the top by something else: the first row again.
        scroll.set_offset(point(px(0.0), px(0.0)));
        assert_eq!(move_stretch(&scroll, &base, row, count).start, 0);
        assert_eq!(scroll.offset().y, px(0.0));
        // A short list is laid out whole.
        scroll.set_offset(point(px(0.0), px(-300.0)));
        assert_eq!(move_stretch(&scroll, &base, row, 500), 0..500);
    }

    #[test]
    fn a_jump_lands_inside_a_stretch_that_stays() {
        let (count, row) = (1_000_000, 62.0);
        for target in [0, 10, 40_000, 500_000, 999_999] {
            let base = stretch_around(target, row, count);
            let y = -((target - base) as f32 * row);
            assert_eq!(stretch_from(base, y, row, count), base, "row {target}");
        }
    }
}
