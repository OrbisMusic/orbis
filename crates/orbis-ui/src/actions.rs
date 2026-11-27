use crate::i18n::{t, tf};
use crate::library_logic::{build_shuffled_queue, fresh_shuffle_seed};
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::toast::ToastKind;
use gpui::Context;
use orbis_db::scanner::scan_music_folder;
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LayoutSlots, OrbisCommand, PlaybackPolicy, Playlist, RepeatMode};
use std::collections::HashSet;

impl OrbisApp {
    pub fn load_current(&mut self, autoplay: bool, start_sec: f64) {
        let Some(cur) = self.current_track().cloned() else { return };
        let safe = if start_sec.is_finite() { start_sec } else { 0.0 };
        self.session.elapsed = safe.clamp(0.0, (cur.duration - 0.05).max(0.0));
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::PlayTrack {
                track_id: cur.id,
                policy: PlaybackPolicy::InterruptCurrent,
            });
        } else {
            self.audio.load(cur.audio_path, self.session.elapsed, autoplay);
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
        if self.current_track().is_none() { return; }
        let next = !self.audio.is_playing();
        self.audio.set_playing(next);
        if next {
            self.record_history_start();
        } else {
            self.sync_active_history_progress(false);
        }
        self.persist();
    }

    pub fn start_queue(&mut self, ids: Vec<String>, pos: usize, source: impl Into<String>, mix: Option<usize>) {
        let valid_ids: Vec<String> = ids.into_iter().filter(|id| self.track_by_id(id).is_some()).collect();
        if valid_ids.is_empty() {
            return;
        }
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
            self.remote_bridge.send_async(if delta >= 0 { OrbisCommand::Next } else { OrbisCommand::Prev });
            return;
        }
        if self.session.queue.is_empty() { return; }
        if automatic && self.session.repeat == RepeatMode::One {
            self.sync_active_history_progress(true);
            self.seek_to(0.0);
            self.audio.set_playing(true);
            self.record_history_start();
            self.persist();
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
    }

    pub fn seek_to(&mut self, sec: f64) {
        if !sec.is_finite() { return; }
        let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0);
        let clamped = sec.clamp(0.0, (dur - 0.05).max(0.0));
        self.session.elapsed = clamped;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::Seek { seconds: clamped });
        } else {
            self.audio.seek(clamped);
        }
        self.sync_active_history_progress(false);
        self.persist();
    }

    pub fn set_volume(&mut self, vol: u8) {
        self.session.volume = vol.min(100);
        self.session.muted = false;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetVolume { volume: self.session.volume });
        } else {
            self.sync_audio_dsp();
        }
        self.persist();
    }

    pub fn toggle_mute(&mut self) {
        if self.session.muted || self.session.volume == 0 {
            self.session.muted = false;
            if self.session.volume == 0 { self.session.volume = 70; }
        } else {
            self.session.muted = true;
        }
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetMute { muted: self.session.muted });
        } else {
            self.sync_audio_dsp();
        }
        self.persist();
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
        self.persist();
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
            self.notify_toast(t(loc, "toast.fav_removed"));
        } else {
            self.session.liked.push(id.to_string());
            self.toast_success(t(loc, "toast.fav_added"));
        }
        self.persist();
    }

    pub fn toggle_save_mix(&mut self, idx: usize) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.saved_mixes.iter().position(|&x| x == idx) {
            self.session.saved_mixes.remove(pos);
            self.notify_toast(t(loc, "toast.mix_removed"));
        } else {
            self.session.saved_mixes.push(idx);
            self.toast_success(t(loc, "toast.mix_saved"));
        }
        self.persist();
    }

    pub fn enqueue(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(title) = self.track_by_id(id).map(|t| t.title.clone()) {
            self.session.queue.push(id.to_string());
            self.session.base_queue.push(id.to_string());
            self.persist();
            self.toast_success(tf(loc, "toast.queued", &[("title", &title)]));
        }
    }

    pub fn create_playlist(&mut self, name: &str, initial_track: Option<String>) {
        let clean = name.trim();
        if clean.is_empty() {
            return;
        }
        let key = format!("pl-{}", self.session.playlists.len() + 1);
        let songs = initial_track.into_iter().collect();
        self.session.playlists.push(Playlist { key: key.clone(), name: clean.into(), songs });
        self.persist();
        self.nav = ActiveNav::Playlist(key.clone());
        self.modal = Some(ModalKind::PlaylistDetail(key));
        self.toast_success(t(self.session.locale, "toast.playlist_created"));
    }

    pub fn import_default_music_folder(&mut self, cx: &mut Context<Self>) {
        if self.importing {
            return;
        }
        let loc = self.session.locale;
        let Some(music_dir) = dirs::audio_dir().or_else(|| dirs::home_dir().map(|h| h.join("Music"))) else {
            self.toast_error(t(loc, "toast.music_dir_missing"));
            return;
        };
        self.importing = true;
        let toast_id = self.toast_loading("Scanning ~/Music...");
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { scan_music_folder(&music_dir, 200) })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.importing = false;
                let loc = app.session.locale;
                if found.is_empty() {
                    app.resolve_toast(toast_id, ToastKind::Blank, t(loc, "toast.music_empty"));
                    cx.notify();
                    return;
                }
                if app.store.save_user_tracks(&found).is_err() {
                    app.resolve_toast(toast_id, ToastKind::Error, "Could not save imported tracks to disk");
                    cx.notify();
                    return;
                }
                let had_current = app.current_track().is_some();
                let mut existing: HashSet<String> = app.tracks.iter().map(|t| t.id.clone()).collect();
                let mut added = 0_usize;
                for tr in found {
                    if existing.insert(tr.id.clone()) {
                        app.session.base_queue.push(tr.id.clone());
                        app.session.queue.push(tr.id.clone());
                        app.track_index.insert(tr.id.clone(), app.tracks.len());
                        app.tracks.push(tr);
                        added += 1;
                    }
                }
                if !had_current && !app.session.queue.is_empty() {
                    app.session.slot = 0;
                    app.load_current(false, 0.0);
                } else {
                    app.persist();
                }
                let n = added.to_string();
                app.resolve_toast(toast_id, ToastKind::Success, tf(loc, "toast.music_imported", &[("n", &n)]));
                cx.notify();
            });
        })
        .detach();
    }

    pub fn apply_dsp(&mut self, cfg: DspConfig) {
        let label = cfg.preset_name.clone();
        self.session.dsp = cfg.clone();
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::ApplyDsp { config: cfg });
        } else {
            self.sync_audio_dsp();
        }
        self.persist();
        self.toast_success(format!("DSP: {label}"));
    }

    pub fn set_color_mode(&mut self, mode: ColorMode) {
        self.session.color_mode = mode;
        crate::theme::sync_native_appearance(mode);
        self.persist();
    }

    pub fn toggle_color_mode(&mut self) {
        let next = self.session.color_mode.toggle();
        self.set_color_mode(next);
        let key = if next.is_light() { "modal.mode_light" } else { "modal.mode_dark" };
        self.notify_toast(t(self.session.locale, key));
    }

    pub fn reset_deck_safe(&mut self) {
        self.session.theme = DeckThemeId::ObsidianLavender;
        self.session.color_mode = ColorMode::Dark;
        crate::theme::sync_native_appearance(ColorMode::Dark);
        self.session.slots = LayoutSlots::default();
        self.persist();
        self.toast_success(t(self.session.locale, "toast.deck_reset"));
    }
}
