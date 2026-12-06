use super::{ALPHA_PEEK_MS, active_alpha_bucket, jump_scroll_y, nearest_populated_bucket};
use crate::albums::album_grid_metrics;
use crate::artists::artist_grid_metrics;
use crate::region_views::Dirty;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use gpui::{Context, ScrollHandle, point, px};
use orbis_types::alpha::{AlphaTarget, alpha_bucket};
use orbis_types::artist_view::ArtistSort;
use orbis_types::library_query::AlbumSort;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

pub(super) struct AlphaContext {
    pub target: AlphaTarget,
    pub scroll_key: u64,
    pub cols: usize,
    pub row_h: f32,
    pub grid_top: f32,
    pub grid_window: crate::tracks::page_rows::RowWindow,
    pub active_bucket: Option<usize>,
    pub offsets: [Option<u64>; 27],
}

fn hash_target(target: &AlphaTarget) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    target.hash(&mut h);
    h.finish()
}

pub(super) fn alpha_context(app: &OrbisApp, scroll: &ScrollHandle, p: Palette) -> Option<AlphaContext> {
    let scroll_top = f32::from(scroll.bounds().origin.y);
    let scroll_y = f32::from(scroll.offset().y);
    let (target, cols, row_h, grid_window, item_bucket) = match app.nav {
        ActiveNav::Albums if app.selected_album.is_none() && app.pages.albums.total().unwrap_or(0) > 0 => {
            let target = AlphaTarget::Albums(app.album_query());
            if !target.is_alpha() {
                return None;
            }
            let (cols, row_h_px, _) = album_grid_metrics(app, p);
            let row_h = f32::from(row_h_px);
            let grid_top = app.album_grid_window.get().0;
            let first_row = if row_h > 0.0 { ((scroll_top - grid_top + row_h * 0.25) / row_h).floor().max(0.0) as usize } else { 0 };
            let first_idx = (first_row * cols) as u64;
            let bucket = app.pages.albums.row(first_idx).map(|t| {
                let s = if app.album_sort == AlbumSort::ByArtist { &t.artist } else { &t.album };
                alpha_bucket(s)
            });
            (target, cols, row_h, app.album_grid_window.clone(), bucket)
        }
        ActiveNav::Artists if app.artists_view.selected_artist.is_none() && app.pages.artists.total().unwrap_or(0) > 0 => {
            let target = AlphaTarget::Artists(app.artists_view.query());
            if !target.is_alpha() {
                return None;
            }
            let (cols, row_h_px, _, _) = artist_grid_metrics(app, p);
            let row_h = f32::from(row_h_px);
            let grid_top = app.artists_view.grid_window.get().0;
            let first_row = if row_h > 0.0 { ((scroll_top - grid_top + row_h * 0.25) / row_h).floor().max(0.0) as usize } else { 0 };
            let first_idx = (first_row * cols) as u64;
            let bucket = app.pages.artists.row(first_idx).map(|g| alpha_bucket(&g.name));
            (target, cols, row_h, app.artists_view.grid_window.clone(), bucket)
        }
        _ => return None,
    };
    let scroll_key = hash_target(&target);
    let grid_top = grid_window.get().0;
    let offsets = app.pages.alpha_index(&target).map_or([None; 27], |a| a.offsets);
    let first_row = if row_h > 0.0 { ((scroll_top - grid_top + row_h * 0.25) / row_h).floor().max(0.0) as usize } else { 0 };
    let active_bucket = app.alpha_bar.active_pinned(scroll_key, scroll_y).or_else(|| active_alpha_bucket((first_row * cols) as u64, item_bucket, &offsets));
    Some(AlphaContext { target, scroll_key, cols, row_h, grid_top, grid_window, active_bucket, offsets })
}

pub(super) fn jump_to_bucket(
    app: &mut OrbisApp,
    b: usize,
    offsets: &[Option<u64>; 27],
    scroll_key: u64,
    cols: usize,
    row_h: f32,
    grid_top: f32,
    scroll: &ScrollHandle,
    cx: &mut Context<'_, OrbisApp>,
) {
    let Some(target_b) = nearest_populated_bucket(b, offsets) else { return };
    let Some(item_idx) = offsets[target_b] else { return };
    let scroll_top = f32::from(scroll.bounds().origin.y);
    let scroll_y = f32::from(scroll.offset().y);
    let header_h = (grid_top - scroll_top - scroll_y).max(0.0);
    let max_off = f32::from(scroll.max_offset().height);
    let target_y = jump_scroll_y(item_idx, cols, row_h, header_h, max_off);
    scroll.set_offset(point(px(0.0), px(target_y)));
    app.alpha_bar.scroll_track.set(Some((scroll_key, target_y)));
    app.alpha_bar.pin_bucket(scroll_key, target_y, target_b);
    app.bump_alpha_bar(cx);
}

impl OrbisApp {
    pub(crate) fn step_alpha_bar(&mut self, now: Instant) -> bool {
        if !self.alpha_bar.visible() {
            return false;
        }
        if !self.is_alpha_bar_page() {
            self.alpha_bar.reset_hidden();
            return false;
        }
        let target_focus = if self.alpha_bar.hovering { self.alpha_bar.hover_pos } else { None };
        self.alpha_bar.step(target_focus, now)
    }

    pub(crate) fn is_alpha_bar_page(&self) -> bool {
        match self.nav {
            ActiveNav::Albums => self.selected_album.is_none() && matches!(self.album_sort, AlbumSort::ByTitle | AlbumSort::ByArtist),
            ActiveNav::Artists => self.artists_view.selected_artist.is_none() && self.artists_view.sort == ArtistSort::ByName,
            _ => false,
        }
    }

    pub(crate) fn bump_alpha_bar(&mut self, cx: &mut Context<'_, Self>) {
        if !self.is_alpha_bar_page() || f32::from(self.nav_history.current_scroll().max_offset().height) <= 1.0 {
            return;
        }
        self.alpha_bar.bump_peek(Instant::now());
        self.invalidate(Dirty::stage_page(), cx);
        cx.spawn(async move |this, cx| {
            gpui::Timer::after(Duration::from_millis(ALPHA_PEEK_MS)).await;
            let _ = this.update(cx, |app, cx| {
                if app.alpha_bar.visible_until.is_some_and(|u| u <= Instant::now()) {
                    app.alpha_bar.visible_until = None;
                    app.invalidate(Dirty::stage_page(), cx);
                }
            });
        })
        .detach();
    }
}
