//! The detail page's own state: which track is open, where Back returns, and its credits graph.

use crate::state::ActiveNav;
use crate::tracks::state::{TrackDetailTab, TracksViewState};
use orbis_types::AlbumGraphDetails;
use std::sync::Arc;

impl TracksViewState {
    pub fn open_detail(&mut self, current_nav: &ActiveNav, track_id: &str) {
        let already_in_detail = *current_nav == ActiveNav::Tracks && self.selected_track.is_some();
        if !already_in_detail {
            self.detail_return_nav = (*current_nav != ActiveNav::Tracks).then(|| current_nav.clone());
        }
        self.selected_track = Some(track_id.to_string());
        self.detail_tab = TrackDetailTab::Tracks;
    }

    pub fn close_detail(&mut self) -> Option<ActiveNav> {
        self.selected_track = None;
        self.detail_return_nav.take()
    }

    /// Cached graph credits for `track_id` so UI ticks never issue blocking SQLite queries per frame.
    pub fn cached_track_graph(&self, track_id: &str, fetch: impl FnOnce() -> AlbumGraphDetails) -> Arc<AlbumGraphDetails> {
        {
            let c = self.cache.borrow();
            if c.graph_id == track_id
                && let Some(ref g) = c.graph
            {
                return Arc::clone(g);
            }
        }
        let arc = Arc::new(fetch());
        let mut c = self.cache.borrow_mut();
        c.graph_id = track_id.to_string();
        c.graph = Some(Arc::clone(&arc));
        arc
    }

    /// The core's answer to a `cached_track_graph` fetch, kept only while that track is still the cached one.
    pub fn store_track_graph(&self, track_id: &str, g: AlbumGraphDetails) {
        let mut c = self.cache.borrow_mut();
        if c.graph_id == track_id {
            c.graph = Some(Arc::new(g));
        }
    }
}
