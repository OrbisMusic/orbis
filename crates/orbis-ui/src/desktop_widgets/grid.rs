//! Desktop grid math in top-left screen points (pure; AppKit flips y elsewhere).

use super::model::{WidgetSize, WidgetSpec};

pub const CELL: f32 = 76.0;
pub const GAP: f32 = 16.0;
pub const MARGIN: f32 = 24.0;
/// Room left for the menu bar above the grid.
pub const TOP_INSET: f32 = 32.0;
const PITCH: f32 = CELL + GAP;

/// Whole cells that fit on a screen of `w x h` points.
pub fn grid_dims(w: f32, h: f32) -> (u16, u16) {
    let fit = |len: f32| (((len - 2.0 * MARGIN + GAP) / PITCH).floor().max(0.0)) as u16;
    (fit(w), fit(h))
}

pub fn size_px(size: WidgetSize) -> (f32, f32) {
    let (cw, ch) = size.cells();
    let span = |n: u8| n as f32 * CELL + (n as f32 - 1.0) * GAP;
    (span(cw), span(ch))
}

/// `(x, y, w, h)` of a widget at `(col, row)`.
pub fn cell_rect(col: u16, row: u16, size: WidgetSize) -> (f32, f32, f32, f32) {
    let (w, h) = size_px(size);
    (MARGIN + col as f32 * PITCH, MARGIN + row as f32 * PITCH, w, h)
}

/// Nearest cell for a widget whose top-left is at `(x, y)`, clamped so it stays on screen.
pub fn snap(x: f32, y: f32, size: WidgetSize, screen_w: f32, screen_h: f32) -> (u16, u16) {
    let (cols, rows) = grid_dims(screen_w, screen_h);
    let (cw, ch) = size.cells();
    let pick = |p: f32, n: u16, span: u8| {
        let max = n.saturating_sub(span as u16) as f32;
        ((p - MARGIN) / PITCH).round().clamp(0.0, max) as u16
    };
    (pick(x, cols, cw), pick(y, rows, ch))
}

pub fn overlaps(a: &WidgetSpec, b: &WidgetSpec) -> bool {
    let (aw, ah) = a.size.cells();
    let (bw, bh) = b.size.cells();
    a.col < b.col + bw as u16 && b.col < a.col + aw as u16 && a.row < b.row + bh as u16 && b.row < a.row + ah as u16
}

/// First free slot, row-major from the top-left, or `None` when the grid is full.
pub fn first_free(occupied: &[WidgetSpec], size: WidgetSize, cols: u16, rows: u16) -> Option<(u16, u16)> {
    let (cw, ch) = size.cells();
    let probe = |col, row| WidgetSpec { id: String::new(), kind: super::model::WidgetKind::Vu, size, col, row, skin: None, opts: Default::default() };
    (0..=rows.checked_sub(ch as u16)?)
        .flat_map(|r| (0..=cols.saturating_sub(cw as u16)).map(move |c| (c, r)))
        .filter(|&(c, _)| c + cw as u16 <= cols)
        .find(|&(c, r)| !occupied.iter().any(|o| overlaps(o, &probe(c, r))))
}

/// Where a widget resized to `size` lands on a `screen` (w, h in points): its cell if free, else the nearest free one.
pub fn resize_slot(others: &[WidgetSpec], size: WidgetSize, cur: (u16, u16), screen: (f32, f32)) -> Option<(u16, u16)> {
    let (cols, rows) = grid_dims(screen.0, screen.1 - TOP_INSET);
    nearest_free(others, size, cur.0, cur.1, cols, rows)
}

/// Free slot closest to `(col, row)`; used when a drop lands on another widget.
pub fn nearest_free(occupied: &[WidgetSpec], size: WidgetSize, col: u16, row: u16, cols: u16, rows: u16) -> Option<(u16, u16)> {
    let (cw, ch) = size.cells();
    let probe = |c, r| WidgetSpec { id: String::new(), kind: super::model::WidgetKind::Vu, size, col: c, row: r, skin: None, opts: Default::default() };
    (0..=rows.checked_sub(ch as u16)?)
        .flat_map(|r| (0..=cols.saturating_sub(cw as u16)).map(move |c| (c, r)))
        .filter(|&(c, r)| c + cw as u16 <= cols && !occupied.iter().any(|o| overlaps(o, &probe(c, r))))
        .min_by_key(|&(c, r)| (c as i32 - col as i32).pow(2) + (r as i32 - row as i32).pow(2))
}
