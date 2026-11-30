use crate::i18n::{t, tf};
use crate::library_logic::{build_shuffled_queue, fresh_shuffle_seed};
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, Playlist, RepeatMode};

const SHELF_WINDOW: usize = 500;

pub fn next_playlist_key(playlists: &[Playlist]) -> String {
    let max_n = playlists
        .iter()
        .filter_map(|p| p.key.strip_prefix("pl-").and_then(|s| s.parse::<usize>().ok()))
        .max()
        .unwrap_or(0);
    format!("pl-{}", max_n + 1)
}

impl OrbisApp {
    pub fn load_current(&mut self, autoplay: bool, start_sec: f64) {
        let Some(cur) = self.current_track().cloned() else { return };
        self.clear_online_preview_ui();
        let safe = if start_sec.is_finite() { start_sec } else { 0.0 };
        self.session.elapsed = safe.clamp(0.0, (cur.duration - 0.05).max(0.0));
        self.sync_core_queue(autoplay);
        if autoplay {
            self.stop_live_radio(true);
            self.record_history_start();
        }
        self.mark_persist_dirty();
    }

    /// Pushes `session.queue`/`slot` to the core; core snapshots overwrite the UI queue, so every queue edit must call this.
    pub fn sync_core_queue(&mut self, autoplay: bool) {
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetQueue {
                queue_ids: self.session.queue.clone(),
                slot: self.session.slot,
                autoplay,
                start_sec: self.session.elapsed,
            });
        } else {
            self.audio.set_queue(self.session.queue.clone(), self.session.slot, autoplay, self.session.elapsed);
        }
    }

    pub fn toggle_play(&mut self) {
        if self.search_view.preview.active_id().is_some() { self.stop_online_preview(); return; }
        if self.radio_player.is_playing() { self.stop_live_radio(false); return; }
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::TogglePlay);
            return;
        }
        if self.current_track().is_none() { return; }
        let next = !self.audio.is_playing();
        self.audio.set_playing(next);
        if next {
            self.drop_expired_sleep_timer();
            self.stop_live_radio(true);
            self.record_history_start();
        } else {
            self.sync_active_history_progress(false);
        }
        self.mark_persist_dirty();
    }

    pub fn start_queue(&mut self, ids: Vec<String>, pos: usize, source: impl Into<String>, mix: Option<String>) {
        let valid_ids: Vec<String> = ids.into_iter().filter(|id| self.track_by_id(id).is_some()).collect();
        if valid_ids.is_empty() { return; }
        self.sync_active_history_progress(false);
        self.reset_active_history_session();
        let clamped_pos = pos.min(valid_ids.len() - 1);
        self.session.base_queue = valid_ids.clone();
        if self.session.shuffle {
            self.session.queue = build_shuffled_queue(&valid_ids, clamped_pos, fresh_shuffle_seed());
            self.session.slot = 0;
        } else {
            self.session.queue = valid_ids;
            self.session.slot = clamped_pos;
        }
        self.session.source = source.into();
        self.session.mix_key = mix;
        self.load_current(true, 0.0);
    }

    pub fn start_shuffled_queue(&mut self, ids: Vec<String>, source: impl Into<String>, mix: Option<String>) {
        let valid_ids: Vec<String> = ids.into_iter().filter(|id| self.track_by_id(id).is_some()).collect();
        if valid_ids.is_empty() { return; }
        self.sync_active_history_progress(false);
        self.reset_active_history_session();
        let seed = fresh_shuffle_seed();
        let anchor = (seed as usize) % valid_ids.len();
        self.session.shuffle = true;
        self.session.base_queue = valid_ids.clone();
        self.session.queue = build_shuffled_queue(&valid_ids, anchor, seed);
        self.session.slot = 0;
        self.session.source = source.into();
        self.session.mix_key = mix;
        self.load_current(true, 0.0);
    }

    pub fn start_track_from_shelf(&mut self, id: &str) {
        // shortcut: queues a 500-track library window around the click; pass the visible list once rows know their source list.
        let Some(&pos) = self.track_index.get(id) else { return };
        let start = pos.saturating_sub(SHELF_WINDOW / 2);
        let ids: Vec<String> = self.tracks.iter().skip(start).take(SHELF_WINDOW).map(|t| t.id.clone()).collect();
        self.start_queue(ids, pos - start, "Your Shelf", None);
    }

    pub fn move_track(&mut self, delta: isize, automatic: bool) {
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(if delta >= 0 { OrbisCommand::Next } else { OrbisCommand::Prev });
            return;
        }
        if self.session.queue.is_empty() { return; }
        if automatic && self.session.repeat == RepeatMode::One {
            self.sync_active_history_progress(true);
            self.seek_to(0.0);
            self.audio.set_playing(true);
            self.record_history_start();
            self.mark_persist_dirty();
            return;
        }
        if delta < 0 && self.session.elapsed > 3.0 { self.seek_to(0.0); return; }
        let len = self.session.queue.len() as isize;
        let next = self.session.slot as isize + delta;
        self.record_current_played();
        self.sync_active_history_progress(automatic);
        self.reset_active_history_session();
        if automatic && next >= len && self.session.repeat == RepeatMode::Off {
            if self.try_auto_orbit_radio() { return; }
            self.audio.set_playing(false);
            self.seek_to(0.0);
            return;
        }
        self.session.slot = next.rem_euclid(len) as usize;
        self.load_current(true, 0.0);
        if !automatic { self.follow_sleep_timer_track(); }
    }

    pub fn seek_to(&mut self, sec: f64) {
        if !sec.is_finite() { return; }
        self.clear_online_preview_ui();
        let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0);
        let clamped = sec.clamp(0.0, (dur - 0.05).max(0.0));
        self.session.elapsed = clamped;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::Seek { seconds: clamped });
        } else {
            self.audio.seek(clamped);
        }
        self.sync_active_history_progress(false);
        self.mark_persist_dirty();
    }

    pub fn toggle_shuffle(&mut self) {
        self.session.shuffle = !self.session.shuffle;
        let cur_id = self.current_track().map(|t| t.id.clone());
        if self.session.shuffle {
            let anchor = cur_id.as_deref().and_then(|id| self.session.base_queue.iter().position(|x| x == id)).unwrap_or(0);
            self.session.queue = build_shuffled_queue(&self.session.base_queue, anchor, fresh_shuffle_seed());
            self.session.slot = 0;
        } else {
            self.session.queue = self.session.base_queue.clone();
            if let Some(id) = cur_id {
                self.session.slot = self.session.queue.iter().position(|x| x == &id).unwrap_or(0);
            }
        }
        self.sync_core_queue(self.is_playing());
        self.mark_persist_dirty();
        if self.session.shuffle {
            self.toast_success(t(self.session.locale, "toast.shuffle_on"));
        } else {
            self.notify_toast(t(self.session.locale, "toast.shuffle_off"));
        }
    }

    pub fn toggle_like(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.liked.iter().position(|x| x == id) {
            self.session.liked.remove(pos);
            let _ = self.audio.send(OrbisCommand::SetCuration { track_id: id.into(), state: orbis_types::CurationState::Standard });
            self.notify_toast(t(loc, "toast.fav_removed"));
        } else {
            self.session.liked.push(id.to_string());
            let _ = self.audio.send(OrbisCommand::SetCuration { track_id: id.into(), state: orbis_types::CurationState::Favorite });
            self.toast_success(t(loc, "toast.fav_added"));
        }
        self.liked_rev = self.liked_rev.wrapping_add(1);
        self.mark_persist_dirty();
    }

    pub fn toggle_save_mix(&mut self, key: &str) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.saved_mix_keys.iter().position(|k| k == key) {
            self.session.saved_mix_keys.remove(pos);
            self.notify_toast(t(loc, "toast.mix_removed"));
        } else {
            self.session.saved_mix_keys.push(key.to_string());
            self.toast_success(t(loc, "toast.mix_saved"));
        }
        self.mark_persist_dirty();
    }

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
        self.mix_table.playlist_slots(ids, self.tracks_rev, &self.session.ratings, &self.session.play_counts, |id| self.track_by_id(id))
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
            self.session.queue.push(id.to_string());
            self.session.base_queue.push(id.to_string());
            let cmd = OrbisCommand::EnqueueTrack { track_id: id.into() };
            if self.remote_bridge.is_remote_client() { self.remote_bridge.send_async(cmd); } else { let _ = self.audio.send(cmd); }
            self.mark_persist_dirty();
            self.toast_success(tf(loc, "toast.queued", &[("title", &title)]));
        }
    }

    pub fn create_playlist(&mut self, name: &str, initial_track: Option<String>) {
        let clean = name.trim();
        if clean.is_empty() { return; }
        let key = next_playlist_key(&self.session.playlists);
        let songs = initial_track.into_iter().collect();
        self.session.playlists.push(Playlist { key: key.clone(), name: clean.into(), songs, smart: None });
        self.mark_persist_dirty();
        self.open_playlist(key);
        self.toast_success(t(self.session.locale, "toast.playlist_created"));
    }
}

fn hero_picks(visible: &[(usize, &orbis_types::Mix)]) -> Vec<usize> {
    let find = |key: &str| visible.iter().find(|(_, m)| m.key == key).map(|&(i, _)| i);
    let daily = visible.iter().filter(|(_, m)| m.key.starts_with("genre:")).take(3).map(|&(i, _)| i);
    let picks: Vec<usize> = find("daylist").into_iter().chain(daily).chain(find("discover")).chain(find("repeat")).collect();
    if picks.is_empty() { visible.iter().map(|&(i, _)| i).collect() } else { picks }
}

#[cfg(test)]
mod hero_tests {
    use super::hero_picks;
    use orbis_types::Mix;

    fn mix(key: &str) -> Mix {
        Mix { key: key.into(), art: 0, first: String::new(), last: String::new(), genre: String::new(), description: String::new(), ids: Vec::new(), cover_path: None }
    }

    #[test]
    fn hero_shows_top_picks_in_order_else_everything() {
        let keys = ["daylist", "genre:A", "genre:B", "genre:C", "genre:D", "repeat", "favorites", "discover", "slow"];
        let mixes: Vec<Mix> = keys.iter().map(|k| mix(k)).collect();
        let visible: Vec<(usize, &Mix)> = mixes.iter().enumerate().collect();
        assert_eq!(hero_picks(&visible), vec![0, 1, 2, 3, 7, 5]);
        let seeds = [mix("seed:a"), mix("seed:b")];
        let visible: Vec<(usize, &Mix)> = seeds.iter().enumerate().collect();
        assert_eq!(hero_picks(&visible), vec![0, 1]);
    }
}
