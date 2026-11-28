use super::logic::{
    PlayedMeta, QueueSnapshot, dedupe_upcoming, pick_orbit_radio_tracks, remove_slot, reorder_slot, retain_queued,
};
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::Playlist;
use std::time::Instant;

impl OrbisApp {
    pub fn record_current_played(&mut self) {
        if let Some(cur) = self.current_track().cloned() {
            let pct = ((self.session.elapsed / cur.duration.max(0.1)) * 100.0).round().clamp(0.0, 100.0) as u8;
            self.queue_ui.played_meta.insert(cur.id, PlayedMeta { pct, at: Instant::now() });
        }
    }

    fn save_queue_undo(&mut self) {
        self.queue_ui.undo = Some(QueueSnapshot {
            queue: self.session.queue.clone(),
            base_queue: self.session.base_queue.clone(),
            slot: self.session.slot,
        });
    }

    fn sync_base_queue(&mut self) {
        if self.session.shuffle {
            retain_queued(&mut self.session.base_queue, &self.session.queue);
        } else {
            self.session.base_queue = self.session.queue.clone();
        }
    }

    pub fn jump_to_queue_slot(&mut self, slot: usize) {
        if slot >= self.session.queue.len() {
            return;
        }
        self.queue_ui.close_menus();
        if slot == self.session.slot {
            self.toggle_play();
            return;
        }
        self.record_current_played();
        self.sync_active_history_progress(false);
        self.reset_active_history_session();
        self.session.slot = slot;
        self.load_current(true, 0.0);
    }

    pub fn move_queue_slot(&mut self, from: usize, to: usize) {
        if from == to || from <= self.session.slot || to <= self.session.slot {
            return;
        }
        self.save_queue_undo();
        if reorder_slot(&mut self.session.queue, &mut self.session.slot, from, to) {
            self.sync_base_queue();
            self.queue_ui.row_menu_slot = None;
            self.sync_core_queue(self.is_playing());
            self.mark_persist_dirty();
        }
    }

    pub fn play_slot_next(&mut self, idx: usize) {
        self.queue_ui.close_menus();
        if idx >= self.session.queue.len() || idx == self.session.slot {
            return;
        }
        let target = (self.session.slot + 1).min(self.session.queue.len());
        self.save_queue_undo();
        if idx < self.session.slot {
            let id = self.session.queue[idx].clone();
            self.session.queue.insert(target, id);
        } else {
            let last = self.session.queue.len() - 1;
            reorder_slot(&mut self.session.queue, &mut self.session.slot, idx, target.min(last));
        }
        self.sync_base_queue();
        self.sync_core_queue(self.is_playing());
        self.mark_persist_dirty();
        self.toast_success(t(self.session.locale, "queue.toast_play_next"));
    }

    pub fn remove_queue_slot(&mut self, idx: usize) {
        self.queue_ui.close_menus();
        if idx >= self.session.queue.len() {
            return;
        }
        let was_cur = idx == self.session.slot;
        let was_playing = self.is_playing();
        self.save_queue_undo();
        if !remove_slot(&mut self.session.queue, &mut self.session.slot, idx) {
            return;
        }
        self.sync_base_queue();
        if self.session.queue.is_empty() {
            self.session.elapsed = 0.0;
            self.sync_core_queue(false);
            self.mark_persist_dirty();
        } else if was_cur {
            self.load_current(was_playing, 0.0);
        } else {
            self.sync_core_queue(was_playing);
            self.mark_persist_dirty();
        }
        self.notify_toast(t(self.session.locale, "queue.toast_removed"));
    }

    pub fn clear_upcoming(&mut self) {
        self.queue_ui.close_menus();
        if self.session.queue.len() <= self.session.slot + 1 {
            return;
        }
        self.save_queue_undo();
        self.session.queue.truncate(self.session.slot + 1);
        self.sync_base_queue();
        self.sync_core_queue(self.is_playing());
        self.mark_persist_dirty();
        self.notify_toast(t(self.session.locale, "queue.toast_cleared_upcoming"));
    }

    pub fn clear_queue_history(&mut self) {
        self.queue_ui.close_menus();
        if self.session.slot == 0 || self.session.queue.is_empty() {
            return;
        }
        self.save_queue_undo();
        self.session.queue.drain(0..self.session.slot);
        self.session.slot = 0;
        self.sync_base_queue();
        self.sync_core_queue(self.is_playing());
        self.mark_persist_dirty();
        self.notify_toast(t(self.session.locale, "queue.toast_cleared_history"));
    }

    pub fn clear_all_queue(&mut self) {
        self.queue_ui.close_menus();
        if self.session.queue.is_empty() {
            return;
        }
        self.save_queue_undo();
        self.session.queue.clear();
        self.session.base_queue.clear();
        self.session.slot = 0;
        self.session.elapsed = 0.0;
        self.sync_core_queue(false);
        self.mark_persist_dirty();
        self.notify_toast(t(self.session.locale, "queue.toast_cleared_all"));
    }

    pub fn dedupe_queue_upcoming(&mut self) {
        self.queue_ui.close_menus();
        let snap = QueueSnapshot {
            queue: self.session.queue.clone(),
            base_queue: self.session.base_queue.clone(),
            slot: self.session.slot,
        };
        let removed = dedupe_upcoming(&mut self.session.queue, self.session.slot);
        if removed == 0 {
            self.notify_toast(t(self.session.locale, "queue.toast_no_dupes"));
            return;
        }
        self.queue_ui.undo = Some(snap);
        self.sync_base_queue();
        self.sync_core_queue(self.is_playing());
        self.mark_persist_dirty();
        let n = removed.to_string();
        self.toast_success(tf(self.session.locale, "queue.toast_deduped", &[("n", &n)]));
    }

    pub fn save_queue_as_playlist(&mut self) {
        self.queue_ui.close_menus();
        let songs: Vec<String> = self.session.queue.iter().skip(self.session.slot).cloned().collect();
        if songs.is_empty() {
            return;
        }
        let idx = self.session.playlists.len() + 1;
        let name = format!("Queue Session {idx}");
        let key = next_playlist_key(&self.session.playlists);
        self.session.playlists.push(Playlist { key, name: name.clone(), songs });
        self.persist();
        self.toast_success(tf(self.session.locale, "queue.toast_saved_playlist", &[("name", &name)]));
    }

    pub fn undo_queue_change(&mut self) {
        let Some(snap) = self.queue_ui.undo.take() else { return };
        let prev_id = self.current_track().map(|t| t.id.clone());
        let was_playing = self.is_playing();
        self.session.queue = snap.queue;
        self.session.base_queue = snap.base_queue;
        self.session.slot = snap.slot.min(self.session.queue.len().saturating_sub(1));
        let cur_id = self.current_track().map(|t| t.id.clone());
        if self.session.queue.is_empty() {
            self.session.elapsed = 0.0;
            self.sync_core_queue(false);
            self.mark_persist_dirty();
        } else if cur_id != prev_id {
            self.load_current(was_playing, 0.0);
        } else {
            self.sync_core_queue(was_playing);
            self.mark_persist_dirty();
        }
        self.notify_toast(t(self.session.locale, "queue.toast_undone"));
    }

    pub fn toggle_orbit_radio(&mut self) {
        self.session.orbit_radio = !self.session.orbit_radio;
        self.mark_persist_dirty();
        if self.session.orbit_radio {
            self.toast_success(t(self.session.locale, "queue.toast_radio_on"));
        } else {
            self.notify_toast(t(self.session.locale, "queue.toast_radio_off"));
        }
    }

    pub fn queue_orbit_radio_batch(&mut self, count: usize) {
        self.queue_ui.close_menus();
        let seed_id = self.current_track().map(|t| t.id.clone());
        let picks = pick_orbit_radio_tracks(&self.tracks, &self.session.queue, seed_id.as_deref(), count);
        if picks.is_empty() {
            self.notify_toast(t(self.session.locale, "queue.toast_radio_empty"));
            return;
        }
        let n = picks.len().to_string();
        if self.session.queue.is_empty() {
            self.start_queue(picks, 0, "Orbit Radio", None);
        } else {
            self.save_queue_undo();
            for id in picks {
                self.session.queue.push(id.clone());
                self.session.base_queue.push(id);
            }
            self.sync_core_queue(self.is_playing());
            self.mark_persist_dirty();
        }
        self.toast_success(tf(self.session.locale, "queue.toast_radio_added", &[("n", &n)]));
    }

    pub fn try_auto_orbit_radio(&mut self) -> bool {
        if !self.session.orbit_radio {
            return false;
        }
        let seed_id = self.current_track().map(|t| t.id.clone());
        let picks = pick_orbit_radio_tracks(&self.tracks, &self.session.queue, seed_id.as_deref(), 5);
        if picks.is_empty() {
            return false;
        }
        let next_slot = self.session.queue.len();
        for id in picks {
            self.session.queue.push(id.clone());
            self.session.base_queue.push(id);
        }
        self.session.slot = next_slot;
        self.session.source = "Orbit Radio".into();
        self.load_current(true, 0.0);
        true
    }
}
