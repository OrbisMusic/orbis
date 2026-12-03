use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::toast::ToastKind;
use orbis_types::{OrbisCommand, OrbisResponse, Track, VolumeMode};
use std::sync::Arc;
use std::time::{Duration, Instant};

impl OrbisApp {
    pub fn open_remote_pair(&mut self) {
        self.close_avatar_menu();
        self.close_output_picker();
        if let Some(port) = self.remote_bridge.ensure_server(Arc::clone(&self.remote_auth)) {
            self.remote_port = port;
        }
        // An idle event loop sleeps until woken; wake it so it sees is_booting() and polls the boot result.
        let _ = self.wake_tx.try_send(());
        self.modal = Some(ModalKind::RemotePair);
    }

    /// Also closes the notification panel: every caller dismisses titlebar popovers as a group.
    pub fn close_avatar_menu(&mut self) {
        self.avatar_menu_open = false;
        self.avatar_submenu = None;
        self.close_notif_panel();
    }

    /// Closing the panel is the "seen" moment: entries stay highlighted while it is open.
    pub fn close_notif_panel(&mut self) {
        if std::mem::take(&mut self.notif_open) {
            self.toasts.mark_all_read();
        }
    }
    pub fn close_output_picker(&mut self) {
        self.output_picker.set_open(false, None);
    }

    pub fn notify_toast(&mut self, msg: impl Into<String>) {
        self.toasts.push(ToastKind::Blank, msg);
    }
    pub fn toast_success(&mut self, msg: impl Into<String>) {
        self.toasts.push(ToastKind::Success, msg);
    }
    pub fn toast_error(&mut self, msg: impl Into<String>) {
        self.toasts.push(ToastKind::Error, msg);
    }
    pub fn toast_loading(&mut self, msg: impl Into<String>) -> u64 {
        self.toasts.push(ToastKind::Loading, msg)
    }
    pub fn resolve_toast(&mut self, id: u64, kind: ToastKind, msg: impl Into<String>) {
        self.toasts.resolve(id, kind, msg);
    }

    pub fn persist(&mut self) {
        self.persist_dirty = false;
        self.last_persist = Instant::now();
        self.write_session();
        // Plugin parameters change inside their own editor windows; snapshot them on every save (quitting waits for
        // it, see `app_menus`).
        if !self.session.au_chain.slots.is_empty() && !self.remote_bridge.is_remote_client() {
            self.audio.capture_au_chain(false, |app, cap, cx| {
                if let Some((chain, status)) = cap
                    && chain.slots.len() == app.session.au_chain.slots.len()
                {
                    if app.engine_ui.au_status != status || chain != app.session.au_chain {
                        app.invalidate_each(Dirty::settings(), cx);
                    }
                    app.engine_ui.au_status = status;
                    if chain != app.session.au_chain {
                        app.session.au_chain = chain;
                        app.write_session();
                    }
                }
            });
        }
    }

    /// Quitting is the one place the UI waits on the core (at most a second per answer): what is not on disk now is
    /// lost. The session write is queued before `FlushQueue`, so the core has taken it once that answer is back.
    pub(crate) fn save_before_quit(&mut self) {
        const LIMIT: Duration = Duration::from_secs(1);
        let local = !self.remote_bridge.is_remote_client();
        // Plugin parameters edited in AU windows since the last save (`persist` captures them without waiting).
        if local
            && !self.session.au_chain.slots.is_empty()
            && let Some(OrbisResponse::AuChain { chain, slots }) = self.audio.wait_at_quit(OrbisCommand::CaptureAuChain { status_only: false }, LIMIT)
            && chain.slots.len() == self.session.au_chain.slots.len()
        {
            self.engine_ui.au_status = slots;
            if chain != self.session.au_chain {
                self.session.au_chain = chain;
                self.mark_persist_dirty();
            }
        }
        self.flush_persist_if_due(Instant::now(), true);
        // The core saves the queue a second after a change; quitting must not lose that second.
        if local {
            let _ = self.audio.wait_at_quit(OrbisCommand::FlushQueue, LIMIT);
        }
    }

    fn write_session(&mut self) {
        let revs = (self.liked_rev, self.stats_rev);
        let playlists = crate::playlist::state::playlists_signature(&self.session.playlists);
        let write = self.writes.write(orbis_types::StoreWrite::Session(Box::new(self.session.clone())));
        self.audio.when(write, move |app, res, cx| {
            if res.is_err() {
                app.toast_error(t(app.session.locale, "toast.save_session_failed"));
            } else if app.pages.user_state_saved(revs, playlists) {
                // The catalog now has these likes, ratings and play counts: listings that filter or sort on them reopen.
                app.invalidate(Dirty::Library, cx);
            }
        });
    }

    pub fn mark_persist_dirty(&mut self) {
        self.persist_dirty = true;
        // An idle event loop sleeps until woken; wake it so `flush_persist_if_due` runs after the debounce window.
        let _ = self.wake_tx.try_send(());
    }

    pub fn flush_persist_if_due(&mut self, now: Instant, force: bool) {
        if self.persist_dirty && (force || now.duration_since(self.last_persist) >= Duration::from_millis(500)) {
            self.persist();
        }
    }

    pub fn is_dop_locked(&self) -> bool {
        self.current_track().is_some_and(|t| t.is_dsd) && matches!(self.session.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
    }

    pub fn is_playing(&self) -> bool {
        if self.remote_bridge.is_remote_client() { self.remote_bridge.remote_playing } else { self.audio.is_playing() }
    }

    /// The catalog row of `id` from the rows by id (`pages.cache`); `None` while it is read (the event loop reads what
    /// renders missed and repaints) or when the library has no such track.
    pub fn track_by_id(&self, id: &str) -> Option<&Track> {
        let (row, wake) = self.pages.cache.lookup(id);
        if wake {
            let _ = self.wake_tx.try_send(());
        }
        row
    }
    /// Liked ids as a set: O(1) per row instead of scanning `session.liked` (rebuilt once per like/unlike).
    pub fn liked_set(&self) -> std::rc::Rc<std::collections::HashSet<String>> {
        self.liked_set_cache.get((self.liked_rev, self.session.liked.len()), || self.session.liked.iter().cloned().collect())
    }
    pub fn is_liked(&self, id: &str) -> bool {
        self.liked_set().contains(id)
    }
    /// The playing track's waveform: the one read on demand, else what the track carries (seed tracks).
    pub fn current_wave(&self) -> &[u8] {
        let Some(cur) = self.current_track() else { return &[] };
        match &self.current_wave {
            Some((id, w)) if *id == cur.id => w,
            _ => &cur.wave,
        }
    }
    pub fn current_track(&self) -> Option<&Track> {
        self.queue.current.as_deref().and_then(|id| self.track_by_id(id))
    }

    pub fn sync_audio_dsp(&mut self) {
        self.audio.sync_dsp(self.session.dsp.clone(), self.session.volume_mode, self.session.volume, self.session.muted);
    }
}
