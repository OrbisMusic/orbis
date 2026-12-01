use super::logic::pick_orbit_radio_tracks;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, QueueEdit};

impl OrbisApp {
    pub fn toggle_orbit_radio(&mut self) {
        self.session.orbit_radio = !self.session.orbit_radio;
        self.mark_persist_dirty();
        if self.session.orbit_radio {
            self.toast_success(t(self.session.locale, "queue.toast_radio_on"));
        } else {
            self.notify_toast(t(self.session.locale, "queue.toast_radio_off"));
        }
    }

    pub fn queue_orbit_radio_batch(&mut self, count: usize) {
        self.queue_ui.close_menus();
        let seed_id = self.current_track().map(|t| t.id.clone());
        let queued = self.queue_ids_from(0);
        let picks = pick_orbit_radio_tracks(&self.tracks, &queued, seed_id.as_deref(), count);
        if picks.is_empty() {
            self.notify_toast(t(self.session.locale, "queue.toast_radio_empty"));
            return;
        }
        let n = picks.len().to_string();
        if self.queue.is_empty() {
            self.start_queue(picks, 0, "Orbit Radio", None);
        } else {
            self.queue_edit(QueueEdit::Append { ids: picks });
        }
        self.toast_success(tf(self.session.locale, "queue.toast_radio_added", &[("n", &n)]));
    }

    pub fn try_auto_orbit_radio(&mut self) -> bool {
        if !self.session.orbit_radio {
            return false;
        }
        let seed_id = self.current_track().map(|t| t.id.clone());
        let queued = self.queue_ids_from(0);
        let picks = pick_orbit_radio_tracks(&self.tracks, &queued, seed_id.as_deref(), 5);
        if picks.is_empty() {
            return false;
        }
        let next_slot = self.queue.len;
        self.queue_cmd(OrbisCommand::QueueEdit { edit: QueueEdit::Append { ids: picks } });
        self.queue_cmd(OrbisCommand::QueueJump { slot: next_slot, autoplay: true });
        self.session.source = "Orbit Radio".into();
        self.load_current(true, 0.0);
        true
    }
}
