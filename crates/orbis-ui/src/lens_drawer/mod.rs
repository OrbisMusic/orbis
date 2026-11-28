use crate::i18n::t;
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, OrbisResponse, PlaybackPolicy};

mod chips;
mod hist;
mod render;

pub use render::render_lens_body;

impl OrbisApp {
    /// Starts acoustic 64-D Mel `Orbit Radio` through `OrbisCore` (`Accelerate` `cblas_sgemv`)
    /// with active playback protection (`EnqueueNext`).
    pub fn start_orbit_radio_from(&mut self, seed_id: &str) {
        let policy = if self.is_playing() {
            PlaybackPolicy::EnqueueNext
        } else {
            PlaybackPolicy::InterruptCurrent
        };
        let cmd = OrbisCommand::StartOrbitRadio {
            seed_track_id: seed_id.to_string(),
            limit: 15,
            policy,
        };
        let loc = self.session.locale;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
            self.notify_toast(t(loc, "lens.toast_remote"));
            return;
        }
        if let OrbisResponse::Snapshot(snap) = self.audio.send(cmd) {
            self.audio.apply_snapshot(&snap);
            if !snap.queue_ids.is_empty() {
                self.session.queue = snap.queue_ids;
                self.session.slot = snap.slot.min(self.session.queue.len().saturating_sub(1));
                self.persist();
            }
            if policy == PlaybackPolicy::EnqueueNext {
                self.notify_toast(t(loc, "lens.toast_queued"));
            } else {
                self.toast_success(t(loc, "lens.toast_started"));
            }
        }
    }
}
