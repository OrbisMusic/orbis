use crate::i18n::t;
use crate::state::OrbisApp;
use orbis_types::OrbisCommand;

impl OrbisApp {
    pub fn set_volume(&mut self, vol: u8) {
        if self.is_dop_locked() {
            self.toast_error(t(self.session.locale, "toast.dop_lock_volume"));
            return;
        }
        self.session.volume = vol.min(100);
        self.session.muted = false;
        self.sync_radio_volume();
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetVolume { volume: self.session.volume });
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
        self.sync_radio_volume();
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SetMute { muted: self.session.muted });
        } else {
            self.sync_audio_dsp();
        }
        self.mark_persist_dirty();
    }

    pub fn toggle_mute(&mut self) {
        let next_muted = !(self.session.muted || self.session.volume == 0);
        self.set_muted(next_muted);
    }
}
