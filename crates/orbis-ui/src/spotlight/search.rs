//! Async search dispatch and hit activation for Spotlight's track search and `@ / # \` command modes.

use super::MAX_HITS;
use super::mode::{QuickAction, SpotlightHit, SpotlightMode, build_actions_and_playlists, filter_genres_and_tags, parse_query};
use crate::i18n::t;
use crate::library_view::{album_tracks_query, artist_tracks_query};
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::artist_view::{ArtistQuery, ArtistSort};
use orbis_types::library_query::{AlbumQuery, AlbumSort, GenreCards, GroupRow, LibraryQuery, Listing, QuerySort};
use orbis_types::{OrbisCommand, OrbisResponse, QueryHandle, QueryRequest, SearchHitKind, Track};
use std::collections::HashMap;
use std::time::Duration;

impl OrbisApp {
    /// Called on every query edit (keys and IME); queries immediately for local modes or after a short debounce.
    pub(crate) fn schedule_spotlight_search(&mut self, cx: &mut Context<'_, Self>) {
        self.spotlight.search_gen = self.spotlight.search_gen.wrapping_add(1);
        self.spotlight.searched = false;
        let (mode, term) = parse_query(&self.spotlight.query);
        if mode == SpotlightMode::All && term.is_empty() {
            self.spotlight.hits.clear();
            return;
        }
        if mode == SpotlightMode::PlaylistsAndActions {
            self.refresh_spotlight();
            return;
        }
        let search_gen = self.spotlight.search_gen;
        let delay = if term.is_empty() { 0 } else { crate::search::SEARCH_DEBOUNCE_MS };
        cx.spawn(async move |this, cx| {
            if delay > 0 {
                gpui::Timer::after(Duration::from_millis(delay)).await;
            }
            let _ = this.update(cx, |app, cx| {
                if app.spotlight.search_gen == search_gen {
                    app.refresh_spotlight();
                    app.notify_other_windows(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn refresh_spotlight(&mut self) {
        let raw_query = self.spotlight.query.clone();
        let (mode, term) = parse_query(&raw_query);
        let term = term.to_string();

        match mode {
            SpotlightMode::All => self.search_spotlight_tracks(raw_query, term),
            SpotlightMode::Artists => {
                let listing = Listing::Artists(ArtistQuery { filter: term, sort: ArtistSort::ByTracks, ..Default::default() });
                self.search_spotlight_groups(raw_query, listing, |groups, _| {
                    groups
                        .into_iter()
                        .take(MAX_HITS)
                        .map(|g| SpotlightHit::Artist { key: g.key, name: g.name, track_count: g.track_count, album_count: g.album_count, lead_id: g.lead_id })
                        .collect()
                });
            }
            SpotlightMode::Albums => {
                let listing = Listing::Albums(AlbumQuery { query: term, sort: AlbumSort::ByAdded, ..Default::default() });
                self.search_spotlight_groups(raw_query, listing, |groups, by_id| {
                    groups
                        .into_iter()
                        .take(MAX_HITS)
                        .map(|g| {
                            let artist = by_id.get(&g.lead_id).map(|tr| tr.artist.clone()).unwrap_or_default();
                            SpotlightHit::Album { key: g.key, title: g.name, artist, track_count: g.track_count, lead_id: g.lead_id }
                        })
                        .collect()
                });
            }
            SpotlightMode::GenresAndTags => {
                let listing = Listing::Genres(GenreCards { by_albums: true, include_all: false });
                self.search_spotlight_groups_with_app(raw_query, listing, move |app, groups, _| {
                    filter_genres_and_tags(&groups, &app.user_tags_view.tags, &term, MAX_HITS)
                });
            }
            SpotlightMode::PlaylistsAndActions => {
                let loc = self.session.locale;
                self.spotlight.hits = build_actions_and_playlists(&self.session.playlists, &term, |a| t(loc, a.label_key()).to_string(), MAX_HITS);
                self.spotlight.sel = 0;
                self.spotlight.searched = true;
            }
        }
    }

    fn search_spotlight_tracks(&mut self, raw_query: String, term: String) {
        self.audio.request(OrbisCommand::Search { query: term, limit: MAX_HITS * 2 }, move |app, r, _| {
            let OrbisResponse::Search(hits) = r else { return };
            let mut seen = std::collections::HashSet::new();
            let ids: Vec<String> = hits
                .into_iter()
                .filter(|h| matches!(h.kind, SearchHitKind::Track | SearchHitKind::Credit))
                .map(|h| h.id)
                .filter(|id| seen.insert(id.clone()))
                .collect();
            let queries = app.queries.clone();
            app.audio.when(async move { queries.ask(|r| QueryRequest::Rows(ids, r)).await }, move |app, rows, cx| {
                if app.spotlight.query != raw_query {
                    return;
                }
                let rows = rows.unwrap_or_default();
                app.pages.cache.remember(&rows);
                app.spotlight.hits = rows.into_iter().take(MAX_HITS).map(|t| SpotlightHit::Track(t.id)).collect();
                app.spotlight.sel = 0;
                app.spotlight.searched = true;
                app.notify_other_windows(cx);
            });
        });
    }

    fn search_spotlight_groups(
        &mut self,
        raw_query: String,
        listing: Listing,
        map_hits: impl FnOnce(Vec<GroupRow>, &HashMap<String, Track>) -> Vec<SpotlightHit> + 'static,
    ) {
        self.search_spotlight_groups_with_app(raw_query, listing, move |_, groups, by_id| map_hits(groups, by_id));
    }

    fn search_spotlight_groups_with_app(
        &mut self,
        raw_query: String,
        listing: Listing,
        map_hits: impl FnOnce(&OrbisApp, Vec<GroupRow>, &HashMap<String, Track>) -> Vec<SpotlightHit> + 'static,
    ) {
        let queries = self.queries.clone();
        self.audio.when(async move { read_group_page_and_leads(&queries, listing).await }, move |app, res, cx| {
            if app.spotlight.query != raw_query {
                return;
            }
            let (groups, leads) = res.unwrap_or_default();
            app.pages.cache.remember(&leads);
            let by_id: HashMap<String, Track> = leads.into_iter().map(|tr| (tr.id.clone(), tr)).collect();
            app.spotlight.hits = map_hits(app, groups, &by_id);
            app.spotlight.sel = 0;
            app.spotlight.searched = true;
            app.notify_other_windows(cx);
        });
    }

    pub fn activate_spotlight_hit(&mut self, idx: usize) {
        let Some(hit) = self.spotlight.hits.get(idx).cloned() else { return };
        self.spotlight.sel = idx;
        match hit {
            SpotlightHit::Track(id) => self.start_track_from_shelf(&id),
            SpotlightHit::Artist { key, name, .. } => self.start_query_queue(artist_tracks_query(&key), None, false, name),
            SpotlightHit::Album { key, title, .. } => self.start_query_queue(album_tracks_query(&key), None, false, title),
            SpotlightHit::Genre { name, .. } => {
                let q = LibraryQuery { focus_genre: Some(name.clone()), local_only: true, sort: QuerySort::Index, ..LibraryQuery::default() };
                self.start_query_queue(q, None, false, name);
            }
            SpotlightHit::UserTag { id, .. } => self.play_user_tag(&id, false),
            SpotlightHit::Playlist { key, .. } => self.play_playlist(&key, None, false),
            SpotlightHit::Action(action) => self.run_spotlight_action(action),
        }
    }

    fn run_spotlight_action(&mut self, action: QuickAction) {
        match action {
            QuickAction::PlayPause => self.toggle_play(),
            QuickAction::NextTrack => self.move_track(1, false),
            QuickAction::PrevTrack => self.move_track(-1, false),
            QuickAction::ShuffleLibrary => {
                let q = LibraryQuery { sort: QuerySort::Index, ..LibraryQuery::default() };
                self.start_query_queue(q, None, true, t(self.session.locale, "nav.tracks"));
            }
            QuickAction::PlayFavorites => {
                let q = LibraryQuery { liked_only: true, liked_order: true, sort: QuerySort::Index, ..LibraryQuery::default() };
                self.start_query_queue(q, None, false, t(self.session.locale, "nav.favorites"));
            }
            QuickAction::ToggleShuffle => self.toggle_shuffle(),
            QuickAction::CycleRepeat => {
                self.session.repeat = self.session.repeat.next();
                self.mark_persist_dirty();
            }
        }
    }
}

async fn read_group_page_and_leads(queries: &QueryHandle, listing: Listing) -> Option<(Vec<GroupRow>, Vec<Track>)> {
    let info = queries.ask(|r| QueryRequest::Open(listing, r)).await?;
    if info.total == 0 {
        return Some((Vec::new(), Vec::new()));
    }
    let groups = queries.ask(|r| QueryRequest::GroupPage(info.id, 0, r)).await?;
    let lead_ids: Vec<String> = groups.iter().take(MAX_HITS).map(|g| g.lead_id.clone()).filter(|id| !id.is_empty()).collect();
    let leads = if lead_ids.is_empty() { Vec::new() } else { queries.ask(|r| QueryRequest::Rows(lead_ids, r)).await.unwrap_or_default() };
    Some((groups, leads))
}
