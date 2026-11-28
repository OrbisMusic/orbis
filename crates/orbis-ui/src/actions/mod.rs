mod controls;
mod library;

use crate::library_logic::{build_shuffled_queue, fresh_shuffle_seed};
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, PlaybackPolicy, Playlist, RepeatMode};

pub fn next_playlist_key(playlists: &[Playlist]) -> String {
    let max_n = playlists
        .iter()
        .filter_map(|p| {
            p.key
                .strip_prefix("pl-")
                .and_then(|s| s.parse::<usize>().ok())
        })
        .max()
        .unwrap_or(0);
    format!("pl-{}", max_n + 1)
}

impl OrbisApp {
    pub fn load_current(&mut self, autoplay: bool, start_sec: f64) {
        let Some(cur) = self.current_track().cloned() else {
            return;
        };
        let safe = if start_sec.is_finite() {
            start_sec
        } else {
            0.0
        };
        self.session.elapsed = safe.clamp(0.0, (cur.duration - 0.05).max(0.0));
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::PlayTrack {
                track_id: cur.id,
                policy: PlaybackPolicy::InterruptCurrent,
            });
        } else {
            self.audio.set_queue(
                self.session.queue.clone(),
                self.session.slot,
                autoplay,
                self.session.elapsed,
            );
        }
        if autoplay {
            self.record_history_start();
        }
        self.persist();
    }

    pub fn toggle_play(&mut self) {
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
            self.record_history_start();
        } else {
            self.sync_active_history_progress(false);
        }
        self.persist();
    }

    pub fn start_queue(
        &mut self,
        ids: Vec<String>,
        pos: usize,
        source: impl Into<String>,
        mix: Option<usize>,
    ) {
        let valid_ids: Vec<String> = ids
            .into_iter()
            .filter(|id| self.track_by_id(id).is_some())
            .collect();
        if valid_ids.is_empty() {
            return;
        }
        self.sync_active_history_progress(false);
        self.reset_active_history_session();
        let clamped_pos = pos.min(valid_ids.len() - 1);
        self.session.base_queue = valid_ids.clone();
        if self.session.shuffle {
            self.session.queue =
                build_shuffled_queue(&valid_ids, clamped_pos, fresh_shuffle_seed());
            self.session.slot = 0;
        } else {
            self.session.queue = valid_ids;
            self.session.slot = clamped_pos;
        }
        self.session.source = source.into();
        self.session.mix_index = mix;
        self.load_current(true, 0.0);
    }

    pub fn start_shuffled_queue(
        &mut self,
        ids: Vec<String>,
        source: impl Into<String>,
        mix: Option<usize>,
    ) {
        let valid_ids: Vec<String> = ids
            .into_iter()
            .filter(|id| self.track_by_id(id).is_some())
            .collect();
        if valid_ids.is_empty() {
            return;
        }
        self.sync_active_history_progress(false);
        self.reset_active_history_session();
        let seed = fresh_shuffle_seed();
        let anchor = (seed as usize) % valid_ids.len();
        self.session.shuffle = true;
        self.session.base_queue = valid_ids.clone();
        self.session.queue = build_shuffled_queue(&valid_ids, anchor, seed);
        self.session.slot = 0;
        self.session.source = source.into();
        self.session.mix_index = mix;
        self.load_current(true, 0.0);
    }

    pub fn start_track_from_shelf(&mut self, id: &str) {
        let all: Vec<String> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let pos = all.iter().position(|x| x == id).unwrap_or(0);
        self.start_queue(all, pos, "Your Shelf", None);
    }

    pub fn move_track(&mut self, delta: isize, automatic: bool) {
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(if delta >= 0 {
                OrbisCommand::Next
            } else {
                OrbisCommand::Prev
            });
            return;
        }
        if self.session.queue.is_empty() {
            return;
        }
        if automatic && self.session.repeat == RepeatMode::One {
            self.sync_active_history_progress(true);
            self.seek_to(0.0);
            self.audio.set_playing(true);
            self.record_history_start();
            self.persist();
            return;
        }
        if delta < 0 && self.session.elapsed > 3.0 {
            self.seek_to(0.0);
            return;
        }
        let len = self.session.queue.len() as isize;
        let next = self.session.slot as isize + delta;
        self.record_current_played();
        self.sync_active_history_progress(automatic);
        self.reset_active_history_session();
        if automatic && next >= len && self.session.repeat == RepeatMode::Off {
            if self.try_auto_orbit_radio() {
                return;
            }
            self.audio.set_playing(false);
            self.seek_to(0.0);
            return;
        }
        self.session.slot = next.rem_euclid(len) as usize;
        self.load_current(true, 0.0);
    }
}
