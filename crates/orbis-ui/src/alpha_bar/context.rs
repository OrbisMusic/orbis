use super::{ALPHA_PEEK_MS, active_alpha_bucket, jump_scroll_y, nearest_populated_slot};
use crate::albums::album_grid_metrics;
use crate::artists::artist_grid_metrics;
use crate::region_views::Dirty;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tracks::{
    TableScope, TrackSortColumn,
    page_rows::{TABLE_ROW_H, stretch_around},
};
use gpui::{Context, Rgba, ScrollHandle, Styled, point, px};
use orbis_types::Track;
use orbis_types::alpha::{AlphaTarget, alpha_bucket};
use orbis_types::artist_view::ArtistSort;
use orbis_types::library_query::AlbumSort;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

pub(super) struct AlphaContext {
    pub target: AlphaTarget,
    pub asc: bool,
    pub scroll_key: u64,
    pub cols: usize,
    pub row_h: f32,
    pub grid_top: f32,
    pub grid_window: crate::tracks::page_rows::RowWindow,
    pub active_bucket: Option<usize>,
    pub offsets: [Option<u64>; 27],
    /// Rows of a list that lays out a stretch of them at a time (the tracks table).
    pub stretched: Option<usize>,
}

fn hash_target(target: &AlphaTarget) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    target.hash(&mut h);
    h.finish()
}

fn top_visible_row(scroll_top: f32, grid_top: f32, row_h: f32) -> usize {
    if row_h > 0.0 { ((scroll_top - grid_top + row_h * 0.25) / row_h).floor().max(0.0) as usize } else { 0 }
}

/// Returns the track text field corresponding to an alphabetical sort column.
pub fn track_sort_text(tr: &Track, col: TrackSortColumn) -> Option<&str> {
    match col {
        TrackSortColumn::Title => Some(tr.title.as_str()),
        TrackSortColumn::Artist => Some(tr.artist.as_str()),
        TrackSortColumn::Album => Some(tr.album.as_str()),
        TrackSortColumn::Genre => Some(tr.genre.as_str()),
        TrackSortColumn::Format => Some(tr.format.as_str()),
        _ => None,
    }
}

pub(super) fn alpha_context(app: &OrbisApp, scroll: &ScrollHandle, p: Palette) -> Option<AlphaContext> {
    let (target, cols, row_h, grid_window) = match app.nav {
        ActiveNav::Albums if app.selected_album.is_none() && app.pages.albums.total().unwrap_or(0) > 0 => {
            let (cols, row_h_px, _) = album_grid_metrics(app, p);
            (AlphaTarget::Albums(app.album_query()), cols, f32::from(row_h_px), app.album_grid_window.clone())
        }
        ActiveNav::Artists if app.artists_view.selected_artist.is_none() && app.pages.artists.total().unwrap_or(0) > 0 => {
            let (cols, row_h_px, _, _) = artist_grid_metrics(app, p);
            (AlphaTarget::Artists(app.artists_view.query()), cols, f32::from(row_h_px), app.artists_view.grid_window.clone())
        }
        ActiveNav::Tracks if app.tracks_view.selected_track.is_none() && app.pages.tracks.total().unwrap_or(0) > 0 => {
            (AlphaTarget::Tracks(app.tracks_view.to_query()), 1, f32::from(p.px(TABLE_ROW_H)), app.tracks_view.row_window.clone())
        }
        _ => return None,
    };
    if !target.is_alpha() {
        return None;
    }
    let scroll_top = f32::from(scroll.bounds().origin.y);
    let scroll_y = f32::from(scroll.offset().y);
    let grid_top = grid_window.get().0;
    let first_idx = (top_visible_row(scroll_top, grid_top, row_h) * cols) as u64;
    let item_bucket = match app.nav {
        ActiveNav::Albums => app.pages.albums.row(first_idx).and_then(|t| {
            let s = if app.album_sort == AlbumSort::ByArtist { &t.artist } else { &t.album };
            alpha_bucket(s)
        }),
        ActiveNav::Artists => app.pages.artists.row(first_idx).and_then(|g| alpha_bucket(&g.name)),
        ActiveNav::Tracks => app.pages.tracks.row(first_idx).and_then(|tr| track_sort_text(tr, app.tracks_view.sort_col)).and_then(alpha_bucket),
        _ => None,
    };
    let asc = target.is_asc();
    let scroll_key = hash_target(&target);
    let offsets = app.pages.alpha_index(&target).map_or([None; 27], |a| a.offsets);
    let active_bucket = app.alpha_bar.active_pinned(scroll_key, scroll_y).or_else(|| active_alpha_bucket(first_idx, item_bucket, &offsets));
    let stretched = (app.nav == ActiveNav::Tracks).then(|| app.pages.tracks.total().and_then(|n| usize::try_from(n).ok()).unwrap_or(0));
    Some(AlphaContext { target, asc, scroll_key, cols, row_h, grid_top, grid_window, active_bucket, offsets, stretched })
}

#[derive(Clone)]
pub(super) struct AlphaJump {
    pub(super) asc: bool,
    pub(super) offsets: [Option<u64>; 27],
    pub(super) scroll_key: u64,
    pub(super) cols: usize,
    pub(super) row_h: f32,
    pub(super) grid_window: crate::tracks::page_rows::RowWindow,
    pub(super) stretched: Option<usize>,
}

pub(super) fn jump_to_slot(app: &mut OrbisApp, slot: usize, jump: &AlphaJump, scroll: &ScrollHandle, cx: &mut Context<'_, OrbisApp>) {
    let Some(target_b) = nearest_populated_slot(slot, jump.asc, &jump.offsets) else { return };
    let Some(item_idx) = jump.offsets[target_b] else { return };
    let scroll_top = f32::from(scroll.bounds().origin.y);
    let scroll_y = f32::from(scroll.offset().y);
    let header_h = (jump.grid_window.laid_top() - scroll_top - scroll_y).max(0.0);
    let max_off = f32::from(scroll.max_offset().height);
    let base = jump.stretched.map_or(0, |count| stretch_around(item_idx as usize, jump.row_h, count));
    app.nav_history.current_base().set(base);
    let target_y = jump_scroll_y(item_idx - base as u64, jump.cols, jump.row_h, header_h, max_off);
    scroll.set_offset(point(px(0.0), px(target_y)));
    app.alpha_bar.scroll_track.set(Some((jump.scroll_key, target_y)));
    app.alpha_bar.pin_bucket(jump.scroll_key, target_y, target_b);
    app.alpha_bar.trigger_flash(jump.scroll_key, item_idx);
    app.bump_alpha_bar(cx);
}

pub(crate) fn alpha_flash_bg(strength: Option<f32>, p: Palette) -> Rgba {
    Rgba { a: strength.map_or(0.0, |s| 0.28 * s.powf(0.75)), ..p.accent }
}

pub(crate) fn flash_cell<E: Styled>(el: E, strength: Option<f32>, p: Palette) -> E {
    el.h_full().flex().items_center().rounded(p.r(6.0)).bg(alpha_flash_bg(strength, p))
}

impl OrbisApp {
    pub(crate) fn alpha_flash_for_track(&self, scope: TableScope, row_idx: usize) -> Option<(TrackSortColumn, f32)> {
        let f = self.alpha_bar.flash.filter(|f| {
            scope == TableScope::Library && f.item_idx == row_idx as u64 && self.nav == ActiveNav::Tracks && self.tracks_view.selected_track.is_none()
        })?;
        (f.scroll_key == hash_target(&AlphaTarget::Tracks(self.tracks_view.to_query()))).then_some((self.tracks_view.sort_col, f.strength))
    }

    pub(crate) fn alpha_flash_for_album(&self, item_idx: usize) -> Option<(bool, f32)> {
        let f = self.alpha_bar.flash.filter(|f| f.item_idx == item_idx as u64 && self.nav == ActiveNav::Albums && self.selected_album.is_none())?;
        (f.scroll_key == hash_target(&AlphaTarget::Albums(self.album_query()))).then_some((self.album_sort == AlbumSort::ByArtist, f.strength))
    }

    pub(crate) fn alpha_flash_for_artist(&self, item_idx: usize) -> Option<f32> {
        let f =
            self.alpha_bar.flash.filter(|f| f.item_idx == item_idx as u64 && self.nav == ActiveNav::Artists && self.artists_view.selected_artist.is_none())?;
        (f.scroll_key == hash_target(&AlphaTarget::Artists(self.artists_view.query()))).then_some(f.strength)
    }

    pub(crate) fn step_alpha_bar(&mut self, now: Instant) -> bool {
        if !self.alpha_bar.visible() && self.alpha_bar.flash.is_none() {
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
            ActiveNav::Tracks => {
                self.tracks_view.selected_track.is_none()
                    && matches!(
                        self.tracks_view.sort_col,
                        TrackSortColumn::Title | TrackSortColumn::Artist | TrackSortColumn::Album | TrackSortColumn::Genre | TrackSortColumn::Format
                    )
            }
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
