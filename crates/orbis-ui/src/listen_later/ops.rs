use super::state::now_unix_secs;
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{ListenLaterItem, ListenLaterKind, OrbisCommand, Playlist};
use std::collections::HashSet;

impl OrbisApp {
    pub fn is_in_listen_later(&self, kind: ListenLaterKind, key: &str) -> bool {
        self.session
            .listen_later
            .iter()
            .any(|it| it.kind == kind && it.key.eq_ignore_ascii_case(key))
    }

    fn toggle_listen_later_entry(
        &mut self,
        kind: ListenLaterKind,
        key: String,
        title: String,
        subtitle: String,
    ) {
        let loc = self.session.locale;
        if let Some(pos) = self
            .session
            .listen_later
            .iter()
            .position(|it| it.kind == kind && it.key.eq_ignore_ascii_case(&key))
        {
            self.session.listen_later.remove(pos);
            self.persist();
            self.notify_toast(t(loc, "later.toast_removed"));
            return;
        }
        self.session.listen_later.insert(
            0,
            ListenLaterItem {
                kind,
                key,
                title,
                subtitle,
                added_at_unix: now_unix_secs(),
            },
        );
        self.persist();
        self.toast_success(t(loc, "later.toast_added"));
    }

    pub fn toggle_listen_later_track(&mut self, track_id: &str) {
        let Some(tr) = self.track_by_id(track_id).cloned() else {
            return;
        };
        let sub = if tr.album.is_empty() {
            tr.artist.clone()
        } else {
            format!("{} · {}", tr.artist, tr.album)
        };
        self.toggle_listen_later_entry(ListenLaterKind::Track, tr.id, tr.title, sub);
    }

    pub fn toggle_listen_later_album(
        &mut self,
        cluster_key: &str,
        album_title: &str,
        artist: &str,
    ) {
        if cluster_key.trim().is_empty() {
            return;
        }
        self.toggle_listen_later_entry(
            ListenLaterKind::Album,
            cluster_key.to_string(),
            album_title.to_string(),
            artist.to_string(),
        );
    }

    pub fn toggle_listen_later_artist(&mut self, artist: &str) {
        let clean = artist.trim();
        if clean.is_empty() {
            return;
        }
        self.toggle_listen_later_entry(
            ListenLaterKind::Artist,
            clean.to_lowercase(),
            clean.to_string(),
            String::new(),
        );
    }

    pub fn remove_listen_later(&mut self, kind: ListenLaterKind, key: &str) {
        let loc = self.session.locale;
        let before = self.session.listen_later.len();
        self.session
            .listen_later
            .retain(|it| !(it.kind == kind && it.key.eq_ignore_ascii_case(key)));
        if self.session.listen_later.len() != before {
            self.persist();
            self.notify_toast(t(loc, "later.toast_removed"));
        }
    }

    pub fn clear_listen_later(&mut self) {
        self.listen_later_view.close_menus();
        if self.session.listen_later.is_empty() {
            return;
        }
        self.session.listen_later.clear();
        self.listen_later_view.clear_filter();
        self.persist();
        self.notify_toast(t(self.session.locale, "later.toast_cleared"));
    }

    pub fn resolve_listen_later_tracks(&self, item: &ListenLaterItem) -> Vec<String> {
        match item.kind {
            ListenLaterKind::Track => self
                .track_by_id(&item.key)
                .map(|t| vec![t.id.clone()])
                .unwrap_or_default(),
            ListenLaterKind::Album => self
                .tracks
                .iter()
                .filter(|t| t.cluster_key().eq_ignore_ascii_case(&item.key))
                .map(|t| t.id.clone())
                .collect(),
            ListenLaterKind::Artist => self
                .tracks
                .iter()
                .filter(|t| t.artist.trim().eq_ignore_ascii_case(&item.key))
                .map(|t| t.id.clone())
                .collect(),
        }
    }

    pub fn all_listen_later_track_ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for item in &self.session.listen_later {
            for tid in self.resolve_listen_later_tracks(item) {
                if seen.insert(tid.clone()) {
                    out.push(tid);
                }
            }
        }
        out
    }

    pub fn play_listen_later_item(&mut self, kind: ListenLaterKind, key: &str) {
        self.listen_later_view.close_menus();
        let Some(item) = self
            .session
            .listen_later
            .iter()
            .find(|it| it.kind == kind && it.key.eq_ignore_ascii_case(key))
            .cloned()
        else {
            return;
        };
        let ids = self.resolve_listen_later_tracks(&item);
        if ids.is_empty() {
            return;
        }
        if self
            .current_track()
            .is_some_and(|c| ids.first().is_some_and(|id| id == &c.id))
            && self.session.source == item.title
        {
            self.toggle_play();
            return;
        }
        self.start_queue(ids, 0, item.title, None);
    }

    pub fn play_all_listen_later(&mut self, shuffle: bool) {
        self.listen_later_view.close_menus();
        let ids = self.all_listen_later_track_ids();
        if ids.is_empty() {
            return;
        }
        let source = t(self.session.locale, "later.title").to_string();
        if shuffle {
            self.start_shuffled_queue(ids, source, None);
        } else {
            self.start_queue(ids, 0, source, None);
        }
    }

    pub fn enqueue_listen_later_ids(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        let count = ids.len();
        for id in ids {
            self.session.queue.push(id.clone());
            self.session.base_queue.push(id.clone());
            let _ = self.audio.send(OrbisCommand::EnqueueTrack { track_id: id });
        }
        self.persist();
        let n = count.to_string();
        self.toast_success(tf(self.session.locale, "later.toast_queued", &[("n", &n)]));
    }

    pub fn save_listen_later_as_playlist(&mut self) {
        self.listen_later_view.close_menus();
        let ids = self.all_listen_later_track_ids();
        if ids.is_empty() {
            return;
        }
        let key = next_playlist_key(&self.session.playlists);
        let name = t(self.session.locale, "later.title").to_string();
        self.session.playlists.push(Playlist {
            key: key.clone(),
            name: name.clone(),
            songs: ids,
        });
        self.persist();
        self.toast_success(tf(
            self.session.locale,
            "later.toast_saved_playlist",
            &[("name", &name)],
        ));
    }
}
