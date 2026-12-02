use super::state::{playlist_all, playlist_query};
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::{ActiveNav, OrbisApp};
use orbis_types::Playlist;
use std::collections::HashSet;

impl OrbisApp {
    pub fn open_playlist(&mut self, key: String) {
        let changing = self.nav != ActiveNav::Playlist(key.clone());
        self.reset_overlays();
        if changing {
            self.playlist_view.reset_transient();
            self.playlist_table.reset_to_own_order();
        }
        self.refresh_smart_playlist(&key, |_| {});
        self.nav = ActiveNav::Playlist(key);
    }

    fn is_smart_playlist(&self, key: &str) -> bool {
        self.session.playlists.iter().any(|p| p.key == key && p.smart.is_some())
    }

    /// Plays the playlist's table (its sort and column searches) from its listing. A smart playlist is re-derived and
    /// saved first, so the listing the core fills the queue from holds its current tracks.
    pub fn play_playlist(&mut self, key: &str, start_track_id: Option<&str>, shuffle: bool) {
        self.playlist_view.close_menus();
        let (key, start) = (key.to_string(), start_track_id.map(str::to_string));
        let then_key = key.clone();
        self.refresh_smart_playlist(&key, move |app| app.play_playlist_now(&then_key, start.as_deref(), shuffle));
    }

    fn play_playlist_now(&mut self, key: &str, start_track_id: Option<&str>, shuffle: bool) {
        let Some(pl) = self.session.playlists.iter().find(|p| p.key == key) else { return };
        let name = pl.name.clone();
        if pl.songs.is_empty() {
            return;
        }
        if let Some(tid) = start_track_id
            && self.session.source == name
            && self.current_track().is_some_and(|c| c.id == tid)
        {
            self.toggle_play();
            return;
        }
        if start_track_id.is_none() && !shuffle && self.session.source == name && self.current_track().is_some() {
            self.toggle_play();
            return;
        }
        // With shuffle on, Play still starts on the first row of the table.
        let first = self.pages.playlist.row(0).map(|r| r.track.id.clone()).filter(|_| self.session.shuffle && !shuffle && start_track_id.is_none());
        let query = playlist_query(&self.playlist_table, key);
        self.start_query_queue(query, start_track_id.map(str::to_string).or(first), shuffle, name);
    }

    pub fn enqueue_playlist(&mut self, key: &str) {
        self.playlist_view.close_menus();
        let key = key.to_string();
        let then_key = key.clone();
        self.refresh_smart_playlist(&key, move |app| {
            let query = playlist_all(&then_key);
            let n =
                app.pages.summary(&query).map(|s| s.count).or_else(|| app.session.playlists.iter().find(|p| p.key == then_key).map(|p| p.songs.len() as u64));
            if n.unwrap_or(0) == 0 {
                return;
            }
            app.queue_edit(orbis_types::QueueEdit::AppendQuery { query });
            app.toast_success(tf(app.session.locale, "playlist.toast_queued_all", &[("n", &n.unwrap_or(0).to_string())]));
        });
    }

    pub fn play_track_next(&mut self, track_id: &str) {
        if self.track_by_id(track_id).is_none() {
            return;
        }
        if self.queue.is_empty() {
            self.start_queue(vec![track_id.to_string()], 0, "Up Next", None);
            return;
        }
        self.queue_edit(orbis_types::QueueEdit::InsertNext { id: track_id.to_string() });
        self.toast_success(t(self.session.locale, "queue.toast_play_next"));
    }

    pub fn add_track_to_playlist(&mut self, key: &str, track_id: &str) {
        if self.is_smart_playlist(key) {
            return;
        }
        if self.track_by_id(track_id).is_none() {
            return;
        }
        let Some(pl) = self.session.playlists.iter_mut().find(|p| p.key == key) else { return };
        if pl.songs.iter().any(|id| id == track_id) {
            return;
        }
        let name = pl.name.clone();
        pl.songs.push(track_id.to_string());
        self.mark_persist_dirty();
        self.toast_success(tf(self.session.locale, "toast.added_to_playlist", &[("name", &name)]));
    }

    /// `track_id` guards against a stale slot (the playlist changed since the menu opened).
    pub fn remove_track_from_playlist(&mut self, key: &str, song_idx: usize, track_id: &str) {
        if self.is_smart_playlist(key) {
            return;
        }
        self.playlist_view.close_menus();
        let Some(pl) = self.session.playlists.iter_mut().find(|p| p.key == key) else { return };
        if pl.songs.get(song_idx).is_none_or(|id| id != track_id) {
            return;
        }
        pl.songs.remove(song_idx);
        self.mark_persist_dirty();
        self.notify_toast(t(self.session.locale, "playlist.toast_removed_track"));
    }

    pub fn move_playlist_track(&mut self, key: &str, from: usize, to: usize) {
        if self.is_smart_playlist(key) {
            return;
        }
        self.playlist_view.close_menus();
        let Some(pl) = self.session.playlists.iter_mut().find(|p| p.key == key) else { return };
        if from == to || from >= pl.songs.len() || to >= pl.songs.len() {
            return;
        }
        let item = pl.songs.remove(from);
        pl.songs.insert(to, item);
        self.mark_persist_dirty();
    }

    pub fn begin_playlist_rename(&mut self, key: &str) {
        self.playlist_view.close_menus();
        self.playlist_table.active_search = None;
        self.playlist_view.add_drawer_open = false;
        if let Some(pl) = self.session.playlists.iter().find(|p| p.key == key) {
            self.playlist_view.rename_buf = pl.name.clone();
            self.playlist_view.renaming = true;
        }
    }

    pub fn commit_playlist_rename(&mut self, key: &str) {
        let clean = self.playlist_view.rename_buf.trim().to_string();
        self.playlist_view.renaming = false;
        self.playlist_view.rename_buf.clear();
        if clean.is_empty() {
            return;
        }
        let Some(pl) = self.session.playlists.iter_mut().find(|p| p.key == key) else { return };
        if pl.name == clean {
            return;
        }
        let old = std::mem::replace(&mut pl.name, clean.clone());
        if self.session.source == old {
            self.session.source = clean;
        }
        self.mark_persist_dirty();
        self.toast_success(t(self.session.locale, "playlist.toast_renamed"));
    }

    pub fn duplicate_playlist(&mut self, key: &str) {
        self.playlist_view.close_menus();
        let Some(src) = self.session.playlists.iter().find(|p| p.key == key).cloned() else { return };
        let new_key = next_playlist_key(&self.session.playlists);
        let new_name = tf(self.session.locale, "playlist.copy_name", &[("name", &src.name)]);
        self.session.playlists.push(Playlist { key: new_key.clone(), name: new_name.clone(), songs: src.songs, smart: src.smart });
        self.mark_persist_dirty();
        self.open_playlist(new_key);
        self.toast_success(tf(self.session.locale, "playlist.toast_duplicated", &[("name", &new_name)]));
    }

    pub fn dedupe_playlist(&mut self, key: &str) {
        if self.is_smart_playlist(key) {
            return;
        }
        self.playlist_view.close_menus();
        let Some(pl) = self.session.playlists.iter_mut().find(|p| p.key == key) else { return };
        let mut seen = HashSet::new();
        let before = pl.songs.len();
        pl.songs.retain(|id| seen.insert(id.clone()));
        let removed = before.saturating_sub(pl.songs.len());
        if removed == 0 {
            self.notify_toast(t(self.session.locale, "playlist.toast_no_dupes"));
            return;
        }
        self.mark_persist_dirty();
        let n = removed.to_string();
        self.toast_success(tf(self.session.locale, "playlist.toast_deduped", &[("n", &n)]));
    }

    pub fn delete_playlist(&mut self, key: &str) {
        self.playlist_view.close_menus();
        let before = self.session.playlists.len();
        self.session.playlists.retain(|p| p.key != key);
        if self.session.playlists.len() != before {
            self.mark_persist_dirty();
            self.go_home();
            self.notify_toast(t(self.session.locale, "playlist.toast_deleted"));
        }
    }
}
