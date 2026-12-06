use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ActiveNav, OrbisApp};
use crate::tracks::TableScope;
use gpui::{Context, Modifiers};
use orbis_types::library_query::LibraryQuery;
use orbis_types::{MAX_EXPLICIT_TAG_IDS, TagTarget, Track};
use std::collections::HashSet;

#[derive(Debug, Clone, Default)]
pub struct SelectionState {
    pub selected_ids: HashSet<String>,
    pub excluded_ids: HashSet<String>,
    pub select_all_query: Option<LibraryQuery>,
    pub last_anchor_row: Option<usize>,
}

impl SelectionState {
    pub fn clear(&mut self) {
        self.selected_ids.clear();
        self.excluded_ids.clear();
        self.select_all_query = None;
        self.last_anchor_row = None;
    }

    pub fn is_selected(&self, track_id: &str) -> bool {
        match &self.select_all_query {
            Some(_) => !self.excluded_ids.contains(track_id),
            None => self.selected_ids.contains(track_id),
        }
    }

    pub fn toggle_one(&mut self, track_id: &str, row_idx: Option<usize>) {
        if let Some(idx) = row_idx {
            self.last_anchor_row = Some(idx);
        }
        if self.select_all_query.is_some() {
            if !self.excluded_ids.remove(track_id) {
                self.excluded_ids.insert(track_id.to_string());
            }
            return;
        }
        if !self.selected_ids.remove(track_id) && self.selected_ids.len() < MAX_EXPLICIT_TAG_IDS {
            self.selected_ids.insert(track_id.to_string());
        }
    }

    pub fn set_single(&mut self, track_id: String, row_idx: Option<usize>) {
        self.clear();
        self.selected_ids.insert(track_id);
        self.last_anchor_row = row_idx;
    }

    pub fn to_target(&self) -> Option<TagTarget> {
        if let Some(q) = &self.select_all_query {
            return Some(TagTarget::Query { query: Box::new(q.clone()), excluded: self.excluded_ids.iter().cloned().collect() });
        }
        (!self.selected_ids.is_empty()).then(|| TagTarget::TrackIds { ids: self.selected_ids.iter().cloned().collect() })
    }
}

impl OrbisApp {
    /// A "select all" belongs to the query it was made in: once the table shows another one (filter, sort, search, other page), it is dropped.
    pub(crate) fn drop_stale_select_all(&mut self, scope: TableScope) {
        let stale = self.engine_ui.tag_inspector.selection.select_all_query.as_ref().is_some_and(|q| self.table_query_for(scope).as_ref() != Some(q));
        if stale {
            self.engine_ui.tag_inspector.selection.clear();
        }
    }

    pub fn toggle_tag_row_selection(&mut self, scope: TableScope, row_idx: usize, track_id: String, mods: Modifiers, cx: &mut Context<'_, Self>) {
        self.drop_stale_select_all(scope);
        if mods.shift
            && let Some(anchor) = self.engine_ui.tag_inspector.selection.last_anchor_row
        {
            let (lo, hi) = (anchor.min(row_idx), anchor.max(row_idx));
            // A range is selected whole or not at all: never a part of it, and never past what an explicit selection holds.
            let ids: Option<Vec<String>> = (hi - lo < MAX_EXPLICIT_TAG_IDS).then(|| (lo..=hi).map(|i| self.table_row_id_at(scope, i)).collect()).flatten();
            let Some(ids) = ids else {
                self.toast_error("Select a shorter range, or scroll so every row in it has loaded".to_string());
                return;
            };
            let sel = &mut self.engine_ui.tag_inspector.selection;
            for id in ids {
                if sel.select_all_query.is_some() {
                    sel.excluded_ids.remove(&id);
                } else if sel.selected_ids.len() < MAX_EXPLICIT_TAG_IDS {
                    sel.selected_ids.insert(id);
                }
            }
            sel.last_anchor_row = Some(row_idx);
        } else {
            self.engine_ui.tag_inspector.selection.toggle_one(&track_id, Some(row_idx));
        }
        self.sync_selection_target(cx);
    }

    pub fn select_all_for_active_table(&mut self, cx: &mut Context<'_, Self>) {
        let Some(scope) = self.active_table_scope() else { return };
        if let Some(q) = self.table_query_for(scope) {
            self.engine_ui.tag_inspector.selection.clear();
            self.engine_ui.tag_inspector.selection.select_all_query = Some(q);
            self.sync_selection_target(cx);
            return;
        }
        if scope == TableScope::Mix
            && let ActiveNav::Mix(ref key) = self.nav
            && let Some(mix) = self.mixes.iter().find(|m| &m.key == key).cloned()
        {
            self.engine_ui.tag_inspector.selection.clear();
            self.engine_ui.tag_inspector.selection.selected_ids = mix.ids.into_iter().collect();
            self.sync_selection_target(cx);
        }
    }

    fn sync_selection_target(&mut self, cx: &mut Context<'_, Self>) {
        let target = self.engine_ui.tag_inspector.selection.to_target();
        let label = match &target {
            None => t(self.session.locale, "tags.select_tracks").into(),
            Some(TagTarget::TrackIds { ids }) if ids.len() == 1 => self.track_by_id(&ids[0]).map(|tr| tr.title.clone()).unwrap_or_else(|| "1 track".into()),
            Some(TagTarget::TrackIds { ids }) => tf(self.session.locale, "modal.tracks_count", &[("n", &ids.len().to_string())]),
            Some(TagTarget::Query { .. }) => t(self.session.locale, "tags.all_in_view").into(),
            _ => String::new(),
        };
        self.engine_ui.tag_inspector.reset_for_target(target, label);
        self.start_inspect_async(cx);
        self.invalidate_each([Dirty::Layer(LayerKind::Drawers), Dirty::Pages], cx);
    }

    fn table_row_id_at(&self, scope: TableScope, idx: usize) -> Option<String> {
        let n = idx as u64;
        match scope {
            TableScope::Library => self.pages.tracks.row(n).map(|t| t.id.clone()),
            TableScope::Favorites => self.pages.favorites.row(n).map(|t| t.id.clone()),
            TableScope::Artist => self.pages.artist_tracks.row(n).map(|t| t.id.clone()),
            TableScope::Album => self.pages.album_tracks.row(n).map(|t| t.id.clone()),
            TableScope::Genre => self.pages.genre_tracks.row(n).map(|t| t.id.clone()),
            TableScope::Playlist => self.pages.playlist.row(n).map(|s| s.track.id.clone()),
            TableScope::Mix => self.mix_row_at(idx).map(|t| t.id),
        }
    }

    fn mix_row_at(&self, idx: usize) -> Option<Track> {
        let ActiveNav::Mix(ref key) = self.nav else { return None };
        let mix = self.mixes.iter().find(|m| &m.key == key)?;
        let tid = self.mix_rows(&mix.ids).get(idx).and_then(|&s| mix.ids.get(s))?;
        self.track_by_id(tid).cloned()
    }

    fn table_query_for(&self, scope: TableScope) -> Option<LibraryQuery> {
        match scope {
            TableScope::Library => Some(self.tracks_view.to_query()),
            TableScope::Favorites => Some(LibraryQuery { liked_only: true, liked_order: true, ..self.favorites_view.table.to_query() }),
            TableScope::Album => self.selected_album.as_ref().map(|k| LibraryQuery { album_key: Some(k.clone()), ..self.album_table.to_query() }),
            TableScope::Artist => {
                self.artists_view.selected_artist.as_ref().map(|k| LibraryQuery { artist_key: Some(k.clone()), ..self.artists_view.table.to_query() })
            }
            TableScope::Genre => self.selected_genre.as_ref().map(|g| LibraryQuery { focus_genre: Some(g.clone()), ..self.genre_table.to_query() }),
            TableScope::Playlist => match &self.nav {
                ActiveNav::Playlist(key) => Some(crate::playlist::state::playlist_query(&self.playlist_table, key)),
                _ => None,
            },
            TableScope::Mix => None,
        }
    }
}
