use super::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{Playlist, QueueEdit};

impl OrbisApp {
    pub fn hide_mix(&mut self, key: &str) {
        if !self.session.hidden_mix_keys.iter().any(|k| k == key) {
            self.session.hidden_mix_keys.push(key.to_string());
        }
        self.notify_toast(t(self.session.locale, "toast.mix_hidden"));
        self.mark_persist_dirty();
    }

    pub fn unhide_all_mixes(&mut self) {
        self.session.hidden_mix_keys.clear();
        self.mark_persist_dirty();
    }

    /// Plays a mix from the top, or toggles play/pause when it is already the queued mix.
    pub fn play_mix(&mut self, key: &str) {
        if self.session.mix_key.as_deref() == Some(key) {
            self.toggle_play();
        } else if let Some(m) = self.mixes.iter().find(|m| m.key == key).cloned() {
            let title = crate::made_for_you::cards::mix_title(&m);
            self.start_queue(m.ids, 0, title, Some(m.key));
        }
    }

    /// Plays the open mix page's rows as shown (sort and column filters), like the Tracks page: from `start`,
    /// from the top, or shuffled. Play on the row or mix that is already playing toggles pause.
    pub fn play_mix_page(&mut self, start: Option<&str>, shuffle: bool) {
        let crate::state::ActiveNav::Mix(key) = &self.nav else { return };
        let Some(m) = self.mixes.iter().find(|m| &m.key == key).cloned() else { return };
        let playing_this = match start {
            Some(id) => self.current_track().is_some_and(|c| c.id == id),
            None => self.session.mix_key.as_deref() == Some(m.key.as_str()),
        };
        if playing_this && !shuffle {
            self.toggle_play();
            return;
        }
        let ids: Vec<String> = self.mix_rows(&m.ids).iter().map(|&s| m.ids[s].clone()).collect();
        if ids.is_empty() {
            return;
        }
        let title = crate::made_for_you::cards::mix_title(&m);
        if shuffle {
            self.start_shuffled_queue(ids, title, Some(m.key));
        } else {
            let pos = start.and_then(|id| ids.iter().position(|x| x == id)).unwrap_or(0);
            self.start_queue(ids, pos, title, Some(m.key));
        }
    }

    /// The mix page table's visible rows, as indices into `ids` (mix order unless sorted or filtered).
    pub fn mix_rows(&self, ids: &[String]) -> std::sync::Arc<Vec<usize>> {
        self.mix_table.playlist_slots(ids, self.tracks_rev, &self.session.ratings, &self.session.play_counts, self.stats_rev, |id| self.track_by_id(id))
    }

    pub fn refresh_mix(&mut self, key: &str) {
        *self.session.mix_nonces.entry(key.to_string()).or_insert(0) += 1;
        // The queue still holds the old cut; forget it so the next Play loads the new one.
        if self.session.mix_key.as_deref() == Some(key) {
            self.session.mix_key = None;
        }
        self.mixes_stamp = None;
        self.notify_toast(t(self.session.locale, "toast.mix_refreshed"));
        self.mark_persist_dirty();
    }

    /// Mixes the hub shows, as (index into `self.mixes`, mix), hidden ones filtered out.
    pub fn visible_mixes(&self) -> impl Iterator<Item = (usize, &orbis_types::Mix)> {
        self.mixes.iter().enumerate().filter(|(_, m)| !self.session.hidden_mix_keys.contains(&m.key))
    }

    /// The Home hero's slides as indices into `self.mixes`: daylist, Daily Mix 1–3, Discover Weekly, On Repeat;
    /// every visible mix when none of those exist (keeps the bundled demo mixes on a tiny library).
    pub fn hero_mix_indices(&self) -> Vec<usize> {
        let visible: Vec<(usize, &orbis_types::Mix)> = self.visible_mixes().collect();
        hero_picks(&visible)
    }

    pub fn enqueue(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(title) = self.track_by_id(id).map(|t| t.title.clone()) {
            self.queue_edit(QueueEdit::Append { ids: vec![id.to_string()] });
            self.toast_success(tf(loc, "toast.queued", &[("title", &title)]));
        }
    }

    pub fn create_playlist(&mut self, name: &str, initial_track: Option<String>) {
        let clean = name.trim();
        if clean.is_empty() {
            return;
        }
        let key = next_playlist_key(&self.session.playlists);
        let songs = initial_track.into_iter().collect();
        self.session.playlists.push(Playlist { key: key.clone(), name: clean.into(), songs, smart: None });
        self.mark_persist_dirty();
        self.open_playlist(key);
        self.toast_success(t(self.session.locale, "toast.playlist_created"));
    }
}

pub(super) fn hero_picks(visible: &[(usize, &orbis_types::Mix)]) -> Vec<usize> {
    let find = |key: &str| visible.iter().find(|(_, m)| m.key == key).map(|&(i, _)| i);
    let daily = visible.iter().filter(|(_, m)| m.key.starts_with("genre:")).take(3).map(|&(i, _)| i);
    let picks: Vec<usize> = find("daylist").into_iter().chain(daily).chain(find("discover")).chain(find("repeat")).collect();
    if picks.is_empty() { visible.iter().map(|&(i, _)| i).collect() } else { picks }
}
