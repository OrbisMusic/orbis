use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::ScrollDelta;
use orbis_types::OrbisCommand;

/// Converts a wheel/trackpad delta into whole volume steps (1 step = 6 px or 1/3 line); `accum` keeps the
/// sub-step remainder so slow trackpad scrolls still add up.
pub fn wheel_steps(delta: ScrollDelta, accum: &mut f32) -> i16 {
    match delta {
        ScrollDelta::Pixels(pt) => {
            *accum += f32::from(pt.y);
            let n = (*accum / 6.0).trunc() as i16;
            if n != 0 { *accum -= f32::from(n) * 6.0; }
            n
        }
        ScrollDelta::Lines(pt) => (pt.y * 3.0).round() as i16,
    }
}

impl OrbisApp {
    /// Moves the volume by `delta` percent (unmuting from 0) and returns the new value.
    pub fn nudge_volume(&mut self, delta: i16) -> u8 {
        let base = if self.session.muted { 0 } else { i16::from(self.session.volume) };
        let next = (base + delta).clamp(0, 100) as u8;
        self.set_volume(next);
        next
    }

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

#[cfg(test)]
mod tests {
    use super::wheel_steps;
    use gpui::{ScrollDelta, point, px};

    #[test]
    fn wheel_steps_accumulates_trackpad_pixels_and_maps_lines() {
        let mut acc = 0.0;
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(4.0))), &mut acc), 0);
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(4.0))), &mut acc), 1);
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(-14.0))), &mut acc), -2);
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, -1.0)), &mut acc), -3);
    }
}
