use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use orbis_db::scanner::scan_music_folder;
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LayoutSlots, Playlist, RepeatMode};

impl OrbisApp {
    pub fn load_current(&mut self, autoplay: bool, start_sec: f64) {
        let Some(cur) = self.current_track().cloned() else { return };
        self.session.elapsed = start_sec.clamp(0.0, (cur.duration - 0.05).max(0.0));
        self.audio.load(cur.audio_path, self.session.elapsed, autoplay);
        self.persist();
    }

    pub fn toggle_play(&mut self) {
        let next = !self.audio.is_playing();
        self.audio.set_playing(next);
        self.persist();
    }

    pub fn start_queue(&mut self, ids: Vec<String>, pos: usize, source: impl Into<String>, mix: Option<usize>) {
        if ids.is_empty() {
            return;
        }
        let chosen = ids.get(pos).cloned().unwrap_or_else(|| ids[0].clone());
        self.session.base_queue = ids.clone();
        if self.session.shuffle {
            let mut rest = ids;
            if pos < rest.len() {
                rest.remove(pos);
            }
            rest.reverse();
            let mut q = vec![chosen];
            q.extend(rest);
            self.session.queue = q;
            self.session.slot = 0;
        } else {
            self.session.queue = ids;
            self.session.slot = pos.min(self.session.queue.len().saturating_sub(1));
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
        if self.session.queue.is_empty() {
            return;
        }
        if automatic && self.session.repeat == RepeatMode::One {
            self.seek_to(0.0);
            self.audio.set_playing(true);
            return;
        }
        if delta < 0 && self.session.elapsed > 3.0 {
            self.seek_to(0.0);
            return;
        }
        let len = self.session.queue.len() as isize;
        let next = self.session.slot as isize + delta;
        if automatic && next >= len && self.session.repeat == RepeatMode::Off {
            self.audio.set_playing(false);
            self.seek_to(0.0);
            return;
        }
        self.session.slot = next.rem_euclid(len) as usize;
        self.load_current(true, 0.0);
    }

    pub fn seek_to(&mut self, sec: f64) {
        let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0);
        let clamped = sec.clamp(0.0, (dur - 0.05).max(0.0));
        self.session.elapsed = clamped;
        self.audio.seek(clamped);
        self.persist();
    }

    pub fn set_volume(&mut self, vol: u8) {
        self.session.volume = vol.min(100);
        self.session.muted = false;
        self.sync_audio_dsp();
        self.persist();
    }

    pub fn toggle_mute(&mut self) {
        if self.session.muted || self.session.volume == 0 {
            self.session.muted = false;
            if self.session.volume == 0 {
                self.session.volume = 70;
            }
        } else {
            self.session.muted = true;
        }
        self.sync_audio_dsp();
        self.persist();
    }

    pub fn toggle_shuffle(&mut self) {
        self.session.shuffle = !self.session.shuffle;
        if !self.session.shuffle {
            let cur_id = self.current_track().map(|t| t.id.clone());
            self.session.queue = self.session.base_queue.clone();
            if let Some(id) = cur_id {
                self.session.slot = self.session.queue.iter().position(|x| x == &id).unwrap_or(0);
            }
        }
        self.persist();
        let key = if self.session.shuffle { "toast.shuffle_on" } else { "toast.shuffle_off" };
        self.notify_toast(t(self.session.locale, key));
    }

    pub fn toggle_like(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.liked.iter().position(|x| x == id) {
            self.session.liked.remove(pos);
            self.notify_toast(t(loc, "toast.fav_removed"));
        } else {
            self.session.liked.push(id.to_string());
            self.notify_toast(t(loc, "toast.fav_added"));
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
            self.notify_toast(t(loc, "toast.mix_saved"));
        }
        self.persist();
    }

    pub fn enqueue(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(title) = self.track_by_id(id).map(|t| t.title.clone()) {
            self.session.queue.push(id.to_string());
            self.session.base_queue.push(id.to_string());
            self.persist();
            self.notify_toast(tf(loc, "toast.queued", &[("title", &title)]));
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
        self.modal = Some(ModalKind::PlaylistDetail(key));
        self.notify_toast(t(self.session.locale, "toast.playlist_created"));
    }

    pub fn import_default_music_folder(&mut self) {
        let loc = self.session.locale;
        let Some(music_dir) = dirs::audio_dir().or_else(|| dirs::home_dir().map(|h| h.join("Music"))) else {
            self.notify_toast(t(loc, "toast.music_dir_missing"));
            return;
        };
        let found = scan_music_folder(&music_dir, 200);
        if found.is_empty() {
            self.notify_toast(t(loc, "toast.music_empty"));
            return;
        }
        let _ = self.store.save_user_tracks(&found);
        let mut added = 0;
        for t in found {
            if !self.tracks.iter().any(|e| e.id == t.id) {
                self.session.base_queue.push(t.id.clone());
                self.session.queue.push(t.id.clone());
                self.tracks.push(t);
                added += 1;
            }
        }
        self.persist();
        let n = added.to_string();
        self.notify_toast(tf(loc, "toast.music_imported", &[("n", &n)]));
    }

    pub fn apply_dsp(&mut self, cfg: DspConfig) {
        let label = cfg.preset_name.clone();
        self.session.dsp = cfg;
        self.sync_audio_dsp();
        self.persist();
        self.notify_toast(format!("DSP: {label}"));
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
        self.notify_toast(t(self.session.locale, "toast.deck_reset"));
    }
}
