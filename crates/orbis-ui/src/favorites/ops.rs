use super::state::collect_favorite_tracks;
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;

impl OrbisApp {
    pub fn queue_all_favorites(&mut self) {
        let loc = self.session.locale;
        let ids: Vec<String> = self
            .session
            .liked
            .iter()
            .rev()
            .filter(|id| self.track_by_id(id).is_some())
            .cloned()
            .collect();
        if ids.is_empty() {
            return;
        }
        let n = ids.len().to_string();
        for id in ids {
            self.session.queue.push(id.clone());
            self.session.base_queue.push(id);
        }
        self.persist();
        self.toast_success(tf(loc, "tracks.queued_all", &[("n", &n)]));
    }

    pub fn play_from_favorites(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let ids: Vec<String> = collect_favorite_tracks(
            &self.tracks,
            &self.track_index,
            &self.session.liked,
            &self.favorites_view.filter,
            self.favorites_view.sort,
        )
        .into_iter()
        .map(|tr| tr.id.clone())
        .collect();
        let pos = ids.iter().position(|id| id == track_id).unwrap_or(0);
        let source = t(self.session.locale, "nav.favorites").to_string();
        self.start_queue(ids, pos, source, None);
    }

    pub fn save_favorites_as_playlist(&mut self) {
        let loc = self.session.locale;
        let songs: Vec<String> = self
            .session
            .liked
            .iter()
            .rev()
            .filter(|id| self.track_by_id(id).is_some())
            .cloned()
            .collect();
        if songs.is_empty() {
            return;
        }
        let name = format!(
            "{} #{}",
            t(loc, "nav.favorites"),
            self.session.playlists.len() + 1
        );
        let key = next_playlist_key(&self.session.playlists);
        self.session.playlists.push(orbis_types::Playlist {
            key,
            name: name.clone(),
            songs,
        });
        self.persist();
        self.toast_success(tf(loc, "queue.toast_saved_playlist", &[("name", &name)]));
    }
}
