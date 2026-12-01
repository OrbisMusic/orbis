use super::logic::PlayedMeta;
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, OrbisResponse, Playlist, QueueEdit};
use std::time::Instant;

impl OrbisApp {
    pub fn record_current_played(&mut self) {
        if let Some(cur) = self.current_track().cloned() {
            let pct = ((self.session.elapsed / cur.duration.max(0.1)) * 100.0).round().clamp(0.0, 100.0) as u8;
            self.queue_ui.played_meta.insert(cur.id, PlayedMeta { pct, at: Instant::now() });
        }
    }

    /// Sends a queue command to the core. Locally the answer is applied at once, so the current track and history
    /// follow before anything else reads them; a remote host's answer arrives as a state event.
    pub fn queue_cmd(&mut self, cmd: OrbisCommand) {
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
        } else if let OrbisResponse::Snapshot(s) = self.audio.send(cmd) {
            self.audio.apply_snapshot(&s);
            self.queue.apply(&s);
        }
    }

    /// One queue-page edit; when it changed the current track the UI follows like `load_current` (elapsed, history).
    pub fn queue_edit(&mut self, edit: QueueEdit) {
        let before = self.queue.current.clone();
        self.queue_cmd(OrbisCommand::QueueEdit { edit });
        if self.queue.current != before {
            self.session.elapsed = 0.0;
            if self.is_playing() { self.record_history_start(); }
        }
        self.mark_persist_dirty();
    }

    /// Queue ids from row `start` to the end, a window at a time (a remote host only shares the next ids).
    pub fn queue_ids_from(&self, start: u64) -> Vec<String> {
        if self.remote_bridge.is_remote_client() {
            return self.queue.upcoming.iter().skip(start.saturating_sub(self.queue.slot + 1) as usize).cloned().collect();
        }
        let mut out = Vec::new();
        let mut at = start;
        while at < self.queue.len {
            let OrbisResponse::QueueWindow { ids, .. } = self.audio.send(OrbisCommand::QueueWindow { start: at, limit: super::view::WINDOW }) else { break };
            if ids.is_empty() { break; }
            at += ids.len() as u64;
            out.extend(ids);
        }
        out
    }

    pub fn jump_to_queue_slot(&mut self, slot: usize) {
        if slot as u64 >= self.queue.len {
            return;
        }
        self.queue_ui.close_menus();
        if slot as u64 == self.queue.slot {
            self.toggle_play();
            return;
        }
        self.record_current_played();
        self.sync_active_history_progress(false);
        self.reset_active_history_session();
        self.queue_cmd(OrbisCommand::QueueJump { slot: slot as u64, autoplay: true });
        self.load_current(true, 0.0);
    }

    pub fn move_queue_slot(&mut self, from: usize, to: usize) {
        if from == to || from as u64 <= self.queue.slot || to as u64 <= self.queue.slot {
            return;
        }
        self.queue_ui.row_menu_slot = None;
        self.queue_edit(QueueEdit::Move { from: from as u64, to: to as u64 });
    }

    pub fn play_slot_next(&mut self, idx: usize) {
        self.queue_ui.close_menus();
        if idx as u64 >= self.queue.len || idx as u64 == self.queue.slot {
            return;
        }
        self.queue_edit(QueueEdit::CopyOrMoveNext { idx: idx as u64 });
        self.toast_success(t(self.session.locale, "queue.toast_play_next"));
    }

    pub fn remove_queue_slot(&mut self, idx: usize) {
        self.queue_ui.close_menus();
        if idx as u64 >= self.queue.len {
            return;
        }
        self.queue_edit(QueueEdit::Remove { positions: vec![idx as u64] });
        self.notify_toast(t(self.session.locale, "queue.toast_removed"));
    }

    pub fn clear_upcoming(&mut self) {
        self.queue_ui.close_menus();
        if self.queue.len <= self.queue.slot + 1 {
            return;
        }
        self.queue_edit(QueueEdit::ClearUpcoming);
        self.notify_toast(t(self.session.locale, "queue.toast_cleared_upcoming"));
    }

    pub fn clear_queue_history(&mut self) {
        self.queue_ui.close_menus();
        if self.queue.slot == 0 || self.queue.is_empty() {
            return;
        }
        self.queue_edit(QueueEdit::ClearHistory);
        self.notify_toast(t(self.session.locale, "queue.toast_cleared_history"));
    }

    pub fn clear_all_queue(&mut self) {
        self.queue_ui.close_menus();
        if self.queue.is_empty() {
            return;
        }
        self.queue_edit(QueueEdit::ClearAll);
        self.session.elapsed = 0.0;
        self.notify_toast(t(self.session.locale, "queue.toast_cleared_all"));
    }

    pub fn dedupe_queue_upcoming(&mut self) {
        self.queue_ui.close_menus();
        let before = self.queue.len;
        self.queue_edit(QueueEdit::Dedupe);
        let removed = before.saturating_sub(self.queue.len);
        if removed == 0 {
            self.notify_toast(t(self.session.locale, "queue.toast_no_dupes"));
            return;
        }
        let n = removed.to_string();
        self.toast_success(tf(self.session.locale, "queue.toast_deduped", &[("n", &n)]));
    }

    pub fn save_queue_as_playlist(&mut self) {
        self.queue_ui.close_menus();
        let songs = self.queue_ids_from(self.queue.slot);
        if songs.is_empty() {
            return;
        }
        let idx = self.session.playlists.len() + 1;
        let name = tf(self.session.locale, "playlist.default_queue_session", &[("n", &idx.to_string())]);
        let key = next_playlist_key(&self.session.playlists);
        self.session.playlists.push(Playlist { key, name: name.clone(), songs, smart: None });
        self.persist();
        self.toast_success(tf(self.session.locale, "queue.toast_saved_playlist", &[("name", &name)]));
    }

    pub fn undo_queue_change(&mut self) {
        if !self.queue.can_undo { return; }
        self.queue_edit(QueueEdit::Undo);
        if self.queue.is_empty() { self.session.elapsed = 0.0; }
        self.notify_toast(t(self.session.locale, "queue.toast_undone"));
    }
}
