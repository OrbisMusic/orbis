mod detail;
mod detail_tabs;
mod filter_sort;
mod format_popover;
mod header;
pub(crate) mod hover_actions;
#[cfg(test)]
mod old_rows;
#[cfg(test)]
mod oracle_tests;
pub(crate) mod page_rows;
mod popover;
#[cfg(test)]
pub(crate) mod query_equivalence_tests;
pub mod state;
pub(crate) mod table_header;
pub(crate) mod table_row;

pub use state::{TableScope, TrackDetailTab, TrackFilterColumn, TrackSortColumn, TracksPopover, TracksViewState};

use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::view_controls::{FocusHandlers, FocusSpec, render_focus_panel};
pub use filter_sort::{PlayCounts, play_count};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, deferred, div, prelude::*};
use header::render_tracks_header;
pub use header::render_tracks_toolbar;
use orbis_types::library_query::Listing;
use table_header::render_table_header;
use table_row::{render_empty_library_card, render_empty_library_skeleton, render_empty_state};

impl OrbisApp {
    pub fn table_view(&self, scope: TableScope) -> &TracksViewState {
        match scope {
            TableScope::Library => &self.tracks_view,
            TableScope::Favorites => &self.favorites_view.table,
            TableScope::Artist => &self.artists_view.table,
            TableScope::Album => &self.album_table,
            TableScope::Genre => &self.genre_table,
            TableScope::Playlist => &self.playlist_table,
            TableScope::Mix => &self.mix_table,
        }
    }

    pub fn table_view_mut(&mut self, scope: TableScope) -> &mut TracksViewState {
        match scope {
            TableScope::Library => &mut self.tracks_view,
            TableScope::Favorites => &mut self.favorites_view.table,
            TableScope::Artist => &mut self.artists_view.table,
            TableScope::Album => &mut self.album_table,
            TableScope::Genre => &mut self.genre_table,
            TableScope::Playlist => &mut self.playlist_table,
            TableScope::Mix => &mut self.mix_table,
        }
    }

    /// The active table scope for the current page, if any.
    pub fn active_table_scope(&self) -> Option<TableScope> {
        resolve_table_scope(
            &self.nav,
            self.tracks_view.selected_track.is_some(),
            self.artists_view.selected_artist.is_some(),
            self.artists_view.about_tab,
            self.selected_album.as_deref(),
            self.album_about.as_deref(),
            self.selected_genre.is_some(),
        )
    }

    /// The tracks table on the page being shown (column search typing, Esc), if it has one.
    pub fn page_table_mut(&mut self) -> Option<&mut TracksViewState> {
        self.active_table_scope().map(|scope| self.table_view_mut(scope))
    }

    /// Plays the whole table (Play, Shuffle all) from its listing; shuffle (when on) still starts on the first row.
    pub fn play_tracks_view(&mut self, shuffle: bool) {
        if self.pages.tracks.total().unwrap_or(0) == 0 {
            return;
        }
        let first = self.pages.tracks.row(0).map(|tr| tr.id.clone()).filter(|_| self.session.shuffle && !shuffle);
        let (query, source) = (self.tracks_view.to_query(), t(self.session.locale, "tracks.title").to_string());
        self.start_query_queue(query, first, shuffle, source);
    }

    pub fn play_from_tracks_view(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let (query, source) = (self.tracks_view.to_query(), t(self.session.locale, "tracks.title").to_string());
        self.start_query_queue(query, Some(track_id.to_string()), false, source);
    }

    pub fn play_track_in_album(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let Some(seed) = self.track_by_id(track_id) else { return };
        let (query, source) = (detail_tabs::album_query(seed), seed.album.clone());
        self.start_query_queue(query, Some(track_id.to_string()), false, source);
    }

    pub fn enqueue_tracks_view(&mut self) {
        let n = self.pages.tracks.total().unwrap_or(0);
        if n == 0 {
            return;
        }
        self.queue_edit(orbis_types::QueueEdit::AppendQuery { query: self.tracks_view.to_query() });
        self.persist();
        self.toast_success(tf(self.session.locale, "tracks.queued_all", &[("n", &n.to_string())]));
    }
}

pub fn render_tracks_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if let Some(tid) = app.tracks_view.selected_track.as_deref()
        && let Some(tr) = app.track_by_id(tid)
    {
        return detail::render_track_detail(app, tr, p, cx);
    }
    let st = &app.tracks_view;
    let src = &app.pages.tracks;
    let count = src.total().unwrap_or(0);
    let rows = usize::try_from(count).unwrap_or(usize::MAX);
    let filtered = st.has_active_filters();
    let (top, vh) = st.row_window.get();
    let shown = page_rows::row_range(top, vh, f32::from(p.px(page_rows::TABLE_ROW_H)), rows);
    let (listing, facets) = (Listing::Tracks(st.to_query()), filtered || st.focus_open);
    after_render(cx, move |pages, cx| {
        pages.tracks.set_listing(listing);
        pages.tracks.want(shown.start as u64..shown.end as u64, cx);
        if facets {
            pages.want_facets(cx);
        }
    });
    // The whole library: this listing when nothing filters it, else the facets' count (until they land, this one's).
    let library = if filtered { app.pages.facets().map_or(count, |f| f.total) } else { count };
    let has_popover = st.popover.is_some();

    let backdrop = div().id("tracks-popover-backdrop").block_mouse_except_scroll().absolute().inset_0().on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.tracks_view.close_popovers();
            this.invalidate(crate::region_views::Dirty::Pages, cx);
        }),
    );

    let empty_library = src.is_empty() && !(filtered && app.pages.facets().is_none_or(|f| f.total > 0));
    let body = if empty_library {
        render_empty_library_skeleton(app, p)
    } else if src.is_empty() {
        render_empty_state(true, p, app, cx)
    } else {
        // Rows not read yet draw a placeholder of the same height.
        let row_at = |n: usize| src.row(n as u64).map(|tr| (tr, None));
        page_rows::render_page_table_rows(TableScope::Library, rows, row_at, app, p, cx).pb(p.px(36.0)).into_any_element()
    };

    div()
        .id("tracks-page")
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .child(render_tracks_header(app, count, library, p, cx))
        .children(render_focus_panel(
            app,
            FocusSpec {
                id_prefix: "tracks",
                open: st.focus_open,
                format: st.focus_format.clone(),
                genre: st.focus_genre.clone(),
                min_rating: st.min_rating,
                classical: None,
            },
            FocusHandlers {
                set_format: |a, v| a.tracks_view.focus_format = v,
                set_genre: |a, v| a.tracks_view.focus_genre = v,
                set_rating: |a, v| a.tracks_view.min_rating = v,
                toggle_lossless: None,
                toggle_hires: None,
                clear_all: |a| {
                    a.tracks_view.focus_format = None;
                    a.tracks_view.focus_genre = None;
                    a.tracks_view.min_rating = 0;
                },
            },
            p,
            cx,
        ))
        .when(empty_library, |el| el.child(render_empty_library_card(p, app, cx)))
        .child(render_table_header(TableScope::Library, app, p, cx))
        .child(body)
        .when(has_popover, |el| el.child(deferred(backdrop).with_priority(2)))
        .into_any_element()
}

fn resolve_table_scope(
    nav: &ActiveNav,
    selected_track: bool,
    selected_artist: bool,
    artist_about: bool,
    selected_album: Option<&str>,
    album_about: Option<&str>,
    selected_genre: bool,
) -> Option<TableScope> {
    match nav {
        ActiveNav::Tracks if !selected_track => Some(TableScope::Library),
        ActiveNav::Favorites => Some(TableScope::Favorites),
        ActiveNav::Artists if selected_artist && !artist_about => Some(TableScope::Artist),
        ActiveNav::Albums if selected_album.is_some() && album_about != selected_album => Some(TableScope::Album),
        ActiveNav::Genres if selected_genre => Some(TableScope::Genre),
        ActiveNav::Playlist(_) => Some(TableScope::Playlist),
        ActiveNav::Mix(_) => Some(TableScope::Mix),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{ActiveNav, TableScope, resolve_table_scope};

    #[test]
    fn active_table_scope_hides_on_detail_and_about_tabs() {
        assert_eq!(resolve_table_scope(&ActiveNav::Tracks, false, false, false, None, None, false), Some(TableScope::Library));
        assert_eq!(resolve_table_scope(&ActiveNav::Tracks, true, false, false, None, None, false), None);
        assert_eq!(resolve_table_scope(&ActiveNav::Artists, false, true, false, None, None, false), Some(TableScope::Artist));
        assert_eq!(resolve_table_scope(&ActiveNav::Artists, false, true, true, None, None, false), None);
        assert_eq!(resolve_table_scope(&ActiveNav::Albums, false, false, false, Some("a1"), None, false), Some(TableScope::Album));
        assert_eq!(resolve_table_scope(&ActiveNav::Albums, false, false, false, Some("a1"), Some("a1"), false), None);
    }
}
