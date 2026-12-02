use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::{ScrollDelta, px};
use orbis_types::{OrbisCommand, OrbisResponse};

/// Scroll distance for one volume percent. Trackpad events carry only ~1–15 px each, so this must stay small.
const PX_PER_STEP: f32 = 3.0;
/// A classic wheel notch (one line) moves the volume 3%.
const LINE_PX: f32 = 3.0 * PX_PER_STEP;

/// Converts a wheel/trackpad delta into whole volume percent steps; `accum` keeps the sub-step remainder.
///
/// Uses the dominant axis: volume sliders are horizontal, so trackpad users swipe sideways as often as up.
/// Up or right is louder.
pub fn wheel_steps(delta: ScrollDelta, accum: &mut f32) -> i16 {
    let d = delta.pixel_delta(px(LINE_PX));
    let (x, y) = (f32::from(d.x), f32::from(d.y));
    *accum += if x.abs() > y.abs() { x } else { y };
    let n = (*accum / PX_PER_STEP).trunc();
    *accum -= n * PX_PER_STEP;
    n as i16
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

    /// Volume asked for by a mod or deck widget: the core caps it like an AI request (+10 per command, never unmutes).
    pub fn set_volume_capped(&mut self, vol: u8) {
        let cmd = OrbisCommand::AiSetVolume { volume: vol.min(100) };
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
        } else {
            self.audio.request(cmd, |app, r, cx| {
                if let OrbisResponse::Snapshot(snap) = r {
                    let changed = app.session.volume != snap.volume;
                    app.session.volume = snap.volume;
                    app.sync_radio_volume();
                    app.mark_persist_dirty();
                    if changed {
                        app.invalidate(Dirty::Volume, cx);
                        app.notify_other_windows(cx);
                    }
                }
            });
        }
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
    fn wheel_steps_uses_dominant_axis_and_keeps_remainder() {
        let mut acc = 0.0;
        // Small vertical trackpad deltas add up across events.
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(2.0))), &mut acc), 0);
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(2.0))), &mut acc), 1);
        // Mostly-horizontal swipe (real trackpad shape: x=-18, y=5) follows x; left is quieter.
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(-18.0), px(5.0))), &mut acc), -5);
        // Swipe right is louder.
        let mut acc = 0.0;
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(14.0), px(2.0))), &mut acc), 4);
        // One wheel notch = 3%, both directions.
        let mut acc = 0.0;
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, 1.0)), &mut acc), 3);
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, -1.0)), &mut acc), -3);
    }
}
