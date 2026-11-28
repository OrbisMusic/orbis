use super::state::{MAX_HISTORY_ENTRIES, calc_played_pct, now_unix_secs};
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{PlayHistoryEntry, Playlist};
use std::collections::HashSet;

impl OrbisApp {
    pub fn record_history_start(&mut self) {
        let Some(cur) = self.current_track().cloned() else {
            return;
        };
        let pct = calc_played_pct(self.session.elapsed, cur.duration);
        let now = now_unix_secs();

        if self.history_view.active_track_id.as_deref() == Some(cur.id.as_str())
            && let Some(active_id) = self.history_view.active_entry_id
            && let Some(entry) = self
                .session
                .play_history
                .iter_mut()
                .find(|e| e.id == active_id)
        {
            entry.played_at_unix = now;
            entry.played_pct = entry.played_pct.max(pct);
            entry.duration = cur.duration;
            return;
        }

        let id = self.history_view.alloc_id();
        self.session.play_history.insert(
            0,
            PlayHistoryEntry {
                id,
                track_id: cur.id.clone(),
                played_at_unix: now,
                played_pct: pct,
                duration: cur.duration,
            },
        );
        if self.session.play_history.len() > MAX_HISTORY_ENTRIES {
            self.session.play_history.truncate(MAX_HISTORY_ENTRIES);
        }
        self.history_view.active_entry_id = Some(id);
        self.history_view.active_track_id = Some(cur.id);
    }

    pub fn sync_active_history_progress(&mut self, finished: bool) {
        let Some(cur) = self.current_track().cloned() else {
            return;
        };
        let pct = if finished {
            100
        } else {
            calc_played_pct(self.session.elapsed, cur.duration)
        };
        if let Some(active_id) = self.history_view.active_entry_id
            && self.history_view.active_track_id.as_deref() == Some(cur.id.as_str())
            && let Some(entry) = self
                .session
                .play_history
                .iter_mut()
                .find(|e| e.id == active_id)
        {
            entry.played_pct = entry.played_pct.max(pct);
            entry.duration = cur.duration;
        }
        if finished {
            self.history_view.active_entry_id = None;
            self.history_view.active_track_id = None;
        }
    }

    pub fn reset_active_history_session(&mut self) {
        self.history_view.active_entry_id = None;
        self.history_view.active_track_id = None;
    }

    pub fn unique_history_track_ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.session
            .play_history
            .iter()
            .filter(|e| self.track_by_id(&e.track_id).is_some())
            .filter(|e| seen.insert(e.track_id.clone()))
            .map(|e| e.track_id.clone())
            .collect()
    }

    pub fn play_from_history(&mut self, entry_id: u64) {
        self.history_view.close_menus();
        let Some(entry) = self
            .session
            .play_history
            .iter()
            .find(|e| e.id == entry_id)
            .cloned()
        else {
            return;
        };
        if self
            .current_track()
            .is_some_and(|cur| cur.id == entry.track_id)
            && self.history_view.active_entry_id == Some(entry_id)
        {
            self.toggle_play();
            return;
        }
        let ids = self.unique_history_track_ids();
        let pos = ids.iter().position(|id| id == &entry.track_id).unwrap_or(0);
        let source = t(self.session.locale, "history.title").to_string();
        self.start_queue(ids, pos, source, None);
    }

    pub fn play_history_all(&mut self, shuffle: bool) {
        self.history_view.close_menus();
        let ids = self.unique_history_track_ids();
        if ids.is_empty() {
            return;
        }
        let source = t(self.session.locale, "history.title").to_string();
        if shuffle {
            self.start_shuffled_queue(ids, source, None);
        } else {
            self.start_queue(ids, 0, source, None);
        }
    }

    pub fn save_history_as_playlist(&mut self) {
        self.history_view.close_menus();
        let songs = self.unique_history_track_ids();
        if songs.is_empty() {
            return;
        }
        let idx = self.session.playlists.len() + 1;
        let name = format!("History Mix {idx}");
        let key = next_playlist_key(&self.session.playlists);
        self.session.playlists.push(Playlist {
            key,
            name: name.clone(),
            songs,
        });
        self.persist();
        self.toast_success(tf(
            self.session.locale,
            "history.toast_saved_playlist",
            &[("name", &name)],
        ));
    }

    pub fn remove_history_entry(&mut self, entry_id: u64) {
        self.history_view.close_menus();
        if self.history_view.active_entry_id == Some(entry_id) {
            self.reset_active_history_session();
        }
        let before = self.session.play_history.len();
        self.session.play_history.retain(|e| e.id != entry_id);
        if self.session.play_history.len() != before {
            self.persist();
            self.notify_toast(t(self.session.locale, "history.toast_removed"));
        }
    }

    pub fn clear_play_history(&mut self) {
        self.history_view.close_menus();
        if self.session.play_history.is_empty() {
            return;
        }
        self.session.play_history.clear();
        self.reset_active_history_session();
        self.persist();
        self.notify_toast(t(self.session.locale, "history.toast_cleared"));
    }
}
