use super::state::TableScope;
use super::table_row::render_track_table_row;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Pixels, Styled, canvas, div};
use orbis_types::Track;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// Where a page-embedded list sat at the last paint: (list top in window px, viewport height px).
pub type RowWindow = Rc<Cell<(f32, f32)>>;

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
pub fn windowed_rows(win: &RowWindow, count: usize, row_h: Pixels, mut row: impl FnMut(usize) -> AnyElement) -> Div {
    let h = f32::from(row_h);
    let (top, vh) = win.get();
    let range = row_range(top, vh, h, count);
    let (win, shown) = (win.clone(), range.clone());
    div()
        .relative()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .child(
            canvas(
                move |b, window, _| {
                    let m = (f32::from(b.origin.y), f32::from(window.viewport_size().height));
                    win.set(m);
                    // Scrolled (or laid out) past what was built: build again from the new position.
                    if row_range(m.0, m.1, h, count) != shown {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .child(div().flex_shrink_0().h(row_h * range.start as f32))
        .children(range.clone().map(&mut row))
        .child(div().flex_shrink_0().h(row_h * (count - range.end) as f32))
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
    windowed_rows(&app.table_view(scope).row_window, count, p.px(TABLE_ROW_H), |n| {
        let Some((tr, slot)) = row_at(n) else { return div().h(p.px(TABLE_ROW_H)).into_any_element() };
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
}
