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

    /// Appends `count` Orbit Radio picks (the core chooses them, skipping what is queued); an empty queue starts them.
    pub fn queue_orbit_radio_batch(&mut self, count: usize) {
        self.queue_ui.close_menus();
        let before = self.queue.len;
        self.queue_edit(QueueEdit::AppendRadio { count: count as u64 });
        let added = self.queue.len.saturating_sub(before);
        if added == 0 && !self.remote_bridge.is_remote_client() {
            self.notify_toast(t(self.session.locale, "queue.toast_radio_empty"));
            return;
        }
        if before == 0 {
            self.session.source = "Orbit Radio".into();
        }
        // A remote host's answer arrives later, so its count is the one asked for.
        let n = if self.remote_bridge.is_remote_client() { count as u64 } else { added }.to_string();
        self.toast_success(tf(self.session.locale, "queue.toast_radio_added", &[("n", &n)]));
    }

    /// End of the queue with Orbit Radio on: five picks, then the first of them plays.
    pub fn try_auto_orbit_radio(&mut self) -> bool {
        if !self.session.orbit_radio {
            return false;
        }
        let next_slot = self.queue.len;
        self.queue_cmd(OrbisCommand::QueueEdit { edit: QueueEdit::AppendRadio { count: 5 } });
        if self.queue.len <= next_slot {
            return false;
        }
        self.queue_cmd(OrbisCommand::QueueJump { slot: next_slot, autoplay: true });
        self.session.source = "Orbit Radio".into();
        self.load_current(true, 0.0);
        true
    }
}
