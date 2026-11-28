use crate::i18n::t;
use crate::library_logic::{build_shuffled_queue, fresh_shuffle_seed};
use crate::state::OrbisApp;
use orbis_types::OrbisCommand;

impl OrbisApp {
    pub fn seek_to(&mut self, sec: f64) {
        if !sec.is_finite() {
            return;
        }
        let dur = self.current_track().map(|t| t.duration).unwrap_or(0.0);
        let clamped = sec.clamp(0.0, (dur - 0.05).max(0.0));
        self.session.elapsed = clamped;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge
                .send_async(OrbisCommand::Seek { seconds: clamped });
        } else {
            self.audio.seek(clamped);
        }
        self.sync_active_history_progress(false);
        self.mark_persist_dirty();
    }

    pub fn set_volume(&mut self, vol: u8) {
        if self.is_dop_locked() {
            self.toast_error(t(self.session.locale, "toast.dop_lock_volume"));
            return;
        }
        self.session.volume = vol.min(100);
        self.session.muted = false;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetVolume {
                volume: self.session.volume,
            });
        } else {
            self.sync_audio_dsp();
        }
        self.mark_persist_dirty();
    }

    pub fn set_muted(&mut self, muted: bool) {
        if muted && self.is_dop_locked() {
            self.toast_error(t(self.session.locale, "toast.dop_lock_mute"));
            return;
        }
        self.session.muted = muted;
        if !muted && self.session.volume == 0 {
            self.session.volume = 70;
        }
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetMute {
                muted: self.session.muted,
            });
        } else {
            self.sync_audio_dsp();
        }
        self.persist();
    }

    pub fn toggle_mute(&mut self) {
        let next_muted = !(self.session.muted || self.session.volume == 0);
        self.set_muted(next_muted);
    }

    pub fn toggle_shuffle(&mut self) {
        self.session.shuffle = !self.session.shuffle;
        let cur_id = self.current_track().map(|t| t.id.clone());
        if self.session.shuffle {
            let anchor = cur_id
                .as_deref()
                .and_then(|id| self.session.base_queue.iter().position(|x| x == id))
                .unwrap_or(0);
            self.session.queue =
                build_shuffled_queue(&self.session.base_queue, anchor, fresh_shuffle_seed());
            self.session.slot = 0;
        } else {
            self.session.queue = self.session.base_queue.clone();
            if let Some(id) = cur_id {
                self.session.slot = self
                    .session
                    .queue
                    .iter()
                    .position(|x| x == &id)
                    .unwrap_or(0);
            }
        }
        self.persist();
        if self.session.shuffle {
            self.toast_success(t(self.session.locale, "toast.shuffle_on"));
        } else {
            self.notify_toast(t(self.session.locale, "toast.shuffle_off"));
        }
    }
}
