use crate::i18n::t;
use crate::library_logic::fresh_shuffle_seed;
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_deck::NativeSlot;
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{OrbisCommand, Playlist, QueueEdit, QueueFill, RepeatMode};

mod mixes;
#[cfg(test)]
mod tests;

pub fn next_playlist_key(playlists: &[Playlist]) -> String {
    let max_n = playlists.iter().filter_map(|p| p.key.strip_prefix("pl-").and_then(|s| s.parse::<usize>().ok())).max().unwrap_or(0);
    format!("pl-{}", max_n + 1)
}

impl OrbisApp {
    /// The UI's side of a new current track, after the core moved to it (a queue command): elapsed and history.
    pub fn load_current(&mut self, autoplay: bool, start_sec: f64) {
        let Some(cur) = self.current_track().cloned() else { return };
        self.clear_online_preview_ui();
        let safe = if start_sec.is_finite() { start_sec } else { 0.0 };
        self.session.elapsed = safe.clamp(0.0, (cur.duration - 0.05).max(0.0));
        if autoplay {
            self.stop_live_radio(true);
            self.record_history_start();
        }
        self.mark_persist_dirty();
    }

    pub fn toggle_play(&mut self) {
        if self.search_view.preview.active_id().is_some() {
            self.stop_online_preview();
            return;
        }
        if self.radio_player.is_playing() {
            self.stop_live_radio(false);
            return;
        }
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::TogglePlay);
            return;
        }
        if self.current_track().is_none() {
            return;
        }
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
        let source: String = source.into();
        self.queue_serial(move |app| {
            let valid_ids: Vec<String> = ids.into_iter().filter(|id| app.track_by_id(id).is_some()).collect();
            if valid_ids.is_empty() {
                return;
            }
            app.sync_active_history_progress(false);
            app.reset_active_history_session();
            let pos = pos.min(valid_ids.len() - 1) as u64;
            let shuffle_seed = app.session.shuffle.then(fresh_shuffle_seed);
            app.queue_cmd(OrbisCommand::ReplaceQueue { fill: QueueFill::Ids { ids: valid_ids, pos, shuffle_seed }, autoplay: true, start_sec: 0.0 }, |app| {
                app.load_current(true, 0.0);
            });
            app.session.source = source;
            app.session.mix_key = mix;
        });
    }

    pub fn start_shuffled_queue(&mut self, ids: Vec<String>, source: impl Into<String>, mix: Option<String>) {
        let source: String = source.into();
        self.queue_serial(move |app| {
            let valid_ids: Vec<String> = ids.into_iter().filter(|id| app.track_by_id(id).is_some()).collect();
            if valid_ids.is_empty() {
                return;
            }
            app.sync_active_history_progress(false);
            app.reset_active_history_session();
            let seed = fresh_shuffle_seed();
            let anchor = seed % valid_ids.len() as u64;
            app.session.shuffle = true;
            app.queue_cmd(
                OrbisCommand::ReplaceQueue { fill: QueueFill::Ids { ids: valid_ids, pos: anchor, shuffle_seed: Some(seed) }, autoplay: true, start_sec: 0.0 },
                |app| app.load_current(true, 0.0),
            );
            app.session.source = source;
            app.session.mix_key = mix;
        });
    }

    /// `start_queue` (or with `shuffle_all`, `start_shuffled_queue`) over a whole listing: the core reads the tracks
    /// answering `query` itself, so no page holds the list. `start_id` plays first (the shuffle's anchor); without it
    /// the first row plays, or the seed picks the anchor when shuffling all.
    pub fn start_query_queue(&mut self, query: LibraryQuery, start_id: Option<String>, shuffle_all: bool, source: impl Into<String>) {
        self.start_fill_queue(shuffle_all, source, move |shuffle_seed| QueueFill::Query { query, start_id, shuffle_seed });
    }

    /// `start_query_queue` for any fill the core reads itself; `fill` is given the shuffle seed.
    pub fn start_fill_queue(&mut self, shuffle_all: bool, source: impl Into<String>, fill: impl FnOnce(Option<u64>) -> QueueFill + 'static) {
        let source: String = source.into();
        self.queue_serial(move |app| {
            app.sync_active_history_progress(false);
            app.reset_active_history_session();
            if shuffle_all {
                app.session.shuffle = true;
            }
            let shuffle_seed = app.session.shuffle.then(fresh_shuffle_seed);
            let fill = fill(shuffle_seed);
            app.queue_cmd(OrbisCommand::ReplaceQueue { fill, autoplay: true, start_sec: 0.0 }, |app| app.load_current(true, 0.0));
            app.session.source = source;
            app.session.mix_key = None;
        });
    }

    pub fn start_track_from_shelf(&mut self, id: &str) {
        // The whole library in library order, starting at the track: the core finds its place, no id list is built here.
        let library = LibraryQuery { sort: QuerySort::Index, ..LibraryQuery::default() };
        self.start_query_queue(library, Some(id.to_string()), false, "Your Shelf");
    }

    pub fn move_track(&mut self, delta: isize, automatic: bool) {
        self.queue_serial(move |app| {
            if app.remote_bridge.is_remote_client() {
                app.remote_bridge.send_async(if delta >= 0 { OrbisCommand::Next } else { OrbisCommand::Prev });
                return;
            }
            if app.queue.is_empty() {
                return;
            }
            if automatic && app.session.repeat == RepeatMode::One {
                app.sync_active_history_progress(true);
                app.seek_to(0.0);
                app.audio.set_playing(true);
                app.record_history_start();
                app.mark_persist_dirty();
                return;
            }
            if delta < 0 && app.session.elapsed > 3.0 {
                app.seek_to(0.0);
                return;
            }
            let len = app.queue.len as isize;
            let next = app.queue.slot as isize + delta;
            app.record_current_played();
            app.sync_active_history_progress(automatic);
            app.reset_active_history_session();
            if automatic && next >= len && app.session.repeat == RepeatMode::Off {
                app.end_of_queue();
                return;
            }
            app.queue_cmd(OrbisCommand::QueueJump { slot: next.rem_euclid(len) as u64, autoplay: true }, move |app| {
                app.load_current(true, 0.0);
                if !automatic {
                    app.follow_sleep_timer_track();
                }
            });
        });
    }

    pub fn seek_to(&mut self, sec: f64) {
        if !sec.is_finite() {
            return;
        }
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
        self.queue_edit(if self.session.shuffle { QueueEdit::Reshuffle { seed: fresh_shuffle_seed() } } else { QueueEdit::Unshuffle });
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
            self.audio.dispatch(OrbisCommand::SetCuration { track_id: id.into(), state: orbis_types::CurationState::Standard });
            self.notify_toast(t(loc, "toast.fav_removed"));
        } else {
            self.session.liked.push(id.to_string());
            self.audio.dispatch(OrbisCommand::SetCuration { track_id: id.into(), state: orbis_types::CurationState::Favorite });
            self.toast_success(t(loc, "toast.fav_added"));
        }
        self.liked_rev = self.liked_rev.wrapping_add(1);
        self.mark_persist_dirty();
    }

    pub fn toggle_save_mix(&mut self, key: &str) {
        let loc = self.session.locale;
    /// [`Self::toggle_like`] from a click: redraws the hearts (rows, widgets, modals, the lens drawer, and the player
    /// while `id` plays) and the toast.
    pub(crate) fn toggle_like_now(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        self.toggle_like(id);
        let player = if self.queue.current.as_deref() == Some(id) { Dirty::Track } else { Dirty::Library };
        self.invalidate_each([Dirty::Library, Dirty::Local(ViewKey::Slot(NativeSlot::LensDrawer)), Dirty::Toast, player], cx);
    }

        if let Some(pos) = self.session.saved_mix_keys.iter().position(|k| k == key) {
            self.session.saved_mix_keys.remove(pos);
            self.notify_toast(t(loc, "toast.mix_removed"));
        } else {
            self.session.saved_mix_keys.push(key.to_string());
            self.toast_success(t(loc, "toast.mix_saved"));
        }
        self.mark_persist_dirty();
    }
}
