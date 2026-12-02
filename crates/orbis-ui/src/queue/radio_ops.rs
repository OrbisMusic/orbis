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
        self.queue_serial(move |app| {
            app.queue_ui.close_menus();
            let before = app.queue.len;
            app.queue_edit_then(QueueEdit::AppendRadio { count: count as u64 }, move |app| {
                let added = app.queue.len.saturating_sub(before);
                if added == 0 && !app.remote_bridge.is_remote_client() {
                    app.notify_toast(t(app.session.locale, "queue.toast_radio_empty"));
                    return;
                }
                if before == 0 {
                    app.session.source = "Orbit Radio".into();
                }
                // A remote host's answer arrives later, so its count is the one asked for.
                let n = if app.remote_bridge.is_remote_client() { count as u64 } else { added }.to_string();
                app.toast_success(tf(app.session.locale, "queue.toast_radio_added", &[("n", &n)]));
            });
        });
    }

    /// End of the queue: with Orbit Radio on, five picks and the first of them plays; otherwise (or with no picks)
    /// playback stops at the start of the last track.
    pub fn end_of_queue(&mut self) {
        let stop = |app: &mut OrbisApp| {
            app.audio.set_playing(false);
            app.seek_to(0.0);
        };
        if !self.session.orbit_radio {
            stop(self);
            return;
        }
        let next_slot = self.queue.len;
        self.queue_cmd(OrbisCommand::QueueEdit { edit: QueueEdit::AppendRadio { count: 5 } }, move |app| {
            if app.queue.len <= next_slot {
                stop(app);
                return;
            }
            app.queue_cmd(OrbisCommand::QueueJump { slot: next_slot, autoplay: true }, |app| {
                app.session.source = "Orbit Radio".into();
                app.load_current(true, 0.0);
            });
        });
    }
}
