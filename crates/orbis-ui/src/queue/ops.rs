use super::gate::{self, Gate};
use super::logic::PlayedMeta;
use crate::actions::next_playlist_key;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use orbis_deck::NativeSlot;
use orbis_types::{OrbisCommand, OrbisResponse, Playlist, QueueEdit};
use std::time::Instant;

impl OrbisApp {
    pub fn record_current_played(&mut self) {
        if let Some(cur) = self.current_track().cloned() {
            let pct = ((self.session.elapsed / cur.duration.max(0.1)) * 100.0).round().clamp(0.0, 100.0) as u8;
            // shortcut: a full map starts over (rows fall back to "previously played"); a real LRU when that text matters at 4k+ plays per session.
            if self.queue_ui.played_meta.len() >= 4_096 {
                self.queue_ui.played_meta.clear();
            }
            self.queue_ui.played_meta.insert(cur.id, PlayedMeta { pct, at: Instant::now() });
        }
    }

    /// Sends a queue command to the core. Locally `then` runs once the answer is applied, so the current track and
    /// history follow it, and queue actions issued meanwhile (`queue_serial`) run after it; a remote host's answer
    /// arrives as a state event, so `then` runs at once.
    pub fn queue_cmd(&mut self, cmd: OrbisCommand, then: impl FnOnce(&mut OrbisApp) + 'static) {
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
            then(self);
        } else {
            self.queue.gate.start();
            self.audio.request(cmd, |app, resp, cx| {
                app.queue.gate.finish();
                if let OrbisResponse::Snapshot(s) = resp {
                    app.apply_queue_snapshot(&s, cx);
                }
                then(app);
                gate::drain(app, queue_gate);
            });
        }
    }

    /// Runs `f` now, or once the queue command in flight is answered, so it reads the queue the previous action left.
    pub(crate) fn queue_serial(&mut self, f: impl FnOnce(&mut OrbisApp) + 'static) {
        gate::run(self, queue_gate, f);
    }

    /// One queue-page edit; when it changed the current track the UI follows like `load_current` (elapsed, history).
    pub fn queue_edit(&mut self, edit: QueueEdit) {
        self.queue_edit_then(edit, |_| {});
    }

    /// `queue_edit`, then `then` once the queue shows the edit.
    pub fn queue_edit_then(&mut self, edit: QueueEdit, then: impl FnOnce(&mut OrbisApp) + 'static) {
        self.queue_serial(move |app| {
            let before = app.queue.current.clone();
            app.queue_cmd(OrbisCommand::QueueEdit { edit }, move |app| {
                if app.queue.current != before {
                    app.clear_online_preview_ui();
                    app.session.elapsed = 0.0;
                    if app.is_playing() {
                        app.stop_live_radio(true);
                        app.record_history_start();
                    }
                }
                app.mark_persist_dirty();
                then(app);
            });
        });
    }

    /// Queue ids from row `start` to the end, in one core answer (a remote host only shares the next ids).
    pub fn queue_ids_from(&mut self, start: u64, then: impl FnOnce(&mut OrbisApp, Vec<String>) + 'static) {
        if self.remote_bridge.is_remote_client() {
            let ids = self.queue.upcoming.iter().skip(start.saturating_sub(self.queue.slot + 1) as usize).cloned().collect();
            then(self, ids);
            return;
        }
        self.audio.request(OrbisCommand::QueueIdsFrom { start }, |app, resp, cx| {
            let ids = match resp {
                OrbisResponse::QueueWindow { ids, .. } => ids,
                _ => Vec::new(),
            };
            // The one caller saves the queue as a playlist, which the sidebar lists.
            let playlists = app.session.playlists.len();
            then(app, ids);
            if app.session.playlists.len() != playlists {
                app.invalidate(Dirty::Local(ViewKey::Slot(NativeSlot::Sidebar)), cx);
            }
        });
    }

    pub fn jump_to_queue_slot(&mut self, slot: usize) {
        self.jump_to_slot_checked(slot, None);
    }

    /// `track_id` guards against a stale slot if the queue changed before the action ran.
    pub fn jump_to_queue_row(&mut self, slot: usize, track_id: String) {
        self.jump_to_slot_checked(slot, Some(track_id));
    }

    fn jump_to_slot_checked(&mut self, slot: usize, expected_id: Option<String>) {
        self.queue_serial(move |app| {
            if slot as u64 >= app.queue.len {
                return;
            }
            if let Some(ref id) = expected_id
                && app.queue.get(slot as u64).as_deref() != Some(id.as_str())
            {
                return;
            }
            app.queue_ui.close_menus();
            if slot as u64 == app.queue.slot {
                app.toggle_play();
                return;
            }
            app.record_current_played();
            app.sync_active_history_progress(false);
            app.reset_active_history_session();
            app.queue_cmd(OrbisCommand::QueueJump { slot: slot as u64, autoplay: true }, |app| app.load_current(true, 0.0));
        });
    }

    pub fn move_queue_slot(&mut self, from: usize, to: usize, track_id: String) {
        self.queue_serial(move |app| {
            if from == to || from as u64 <= app.queue.slot || to as u64 <= app.queue.slot || app.queue.get(from as u64).as_deref() != Some(track_id.as_str()) {
                return;
            }
            app.queue_ui.row_menu_slot = None;
            app.queue_edit(QueueEdit::Move { from: from as u64, to: to as u64 });
        });
    }

    pub fn play_slot_next(&mut self, idx: usize, track_id: String) {
        self.queue_serial(move |app| {
            app.queue_ui.close_menus();
            if idx as u64 >= app.queue.len || idx as u64 == app.queue.slot || app.queue.get(idx as u64).as_deref() != Some(track_id.as_str()) {
                return;
            }
            app.queue_edit(QueueEdit::CopyOrMoveNext { idx: idx as u64 });
            app.toast_success(t(app.session.locale, "queue.toast_play_next"));
        });
    }

    pub fn remove_queue_slot(&mut self, idx: usize, track_id: String) {
        self.queue_serial(move |app| {
            app.queue_ui.close_menus();
            if idx as u64 >= app.queue.len || app.queue.get(idx as u64).as_deref() != Some(track_id.as_str()) {
                return;
            }
            app.queue_edit(QueueEdit::Remove { positions: vec![idx as u64] });
            app.notify_toast(t(app.session.locale, "queue.toast_removed"));
        });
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
        self.queue_serial(move |app| {
            app.queue_ui.close_menus();
            let before = app.queue.len;
            app.queue_edit_then(QueueEdit::Dedupe, move |app| {
                let removed = before.saturating_sub(app.queue.len);
                if removed == 0 {
                    app.notify_toast(t(app.session.locale, "queue.toast_no_dupes"));
                    return;
                }
                let n = removed.to_string();
                app.toast_success(tf(app.session.locale, "queue.toast_deduped", &[("n", &n)]));
            });
        });
    }

    pub fn save_queue_as_playlist(&mut self) {
        self.queue_ui.close_menus();
        self.queue_ids_from(self.queue.slot, |app, songs| {
            if songs.is_empty() {
                return;
            }
            let idx = app.session.playlists.len() + 1;
            let name = tf(app.session.locale, "playlist.default_queue_session", &[("n", &idx.to_string())]);
            let key = next_playlist_key(&app.session.playlists);
            app.session.playlists.push(Playlist { key, name: name.clone(), songs, smart: None });
            app.persist();
            app.toast_success(tf(app.session.locale, "queue.toast_saved_playlist", &[("name", &name)]));
        });
    }

    pub fn undo_queue_change(&mut self) {
        self.queue_serial(move |app| {
            if !app.queue.can_undo {
                return;
            }
            app.queue_edit_then(QueueEdit::Undo, |app| {
                if app.queue.is_empty() {
                    app.session.elapsed = 0.0;
                }
            });
            app.notify_toast(t(app.session.locale, "queue.toast_undone"));
        });
    }
}

fn queue_gate(app: &mut OrbisApp) -> &mut Gate<OrbisApp> {
    &mut app.queue.gate
}
