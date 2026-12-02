use crate::i18n::t;
use crate::state::{ActiveNav, ConfirmAction, ModalKind, OrbisApp};
use crate::toast::ToastKind;
use orbis_types::{Track, VolumeMode};
use std::sync::Arc;
use std::time::{Duration, Instant};

impl OrbisApp {
    pub fn close_modal(&mut self) {
        if self.modal == Some(ModalKind::RemotePair) {
            self.remote_auth.expire_pin_now();
        }
        self.modal = None;
        if !matches!(
            self.nav,
            ActiveNav::Settings
                | ActiveNav::Search
                | ActiveNav::Genres
                | ActiveNav::ListenLater
                | ActiveNav::Bookmarks
                | ActiveNav::Tags
                | ActiveNav::Queue
                | ActiveNav::History
                | ActiveNav::Albums
                | ActiveNav::Artists
                | ActiveNav::Tracks
                | ActiveNav::Favorites
                | ActiveNav::Composers
                | ActiveNav::Compositions
                | ActiveNav::LiveRadio
                | ActiveNav::Playlist(_)
                | ActiveNav::MadeForYou
                | ActiveNav::Mix(_)
        ) {
            self.nav = ActiveNav::Home;
        }
    }

    /// Runs what a [`ModalKind::Confirm`] held back, closing the dialog first.
    pub fn run_confirmed(&mut self, action: ConfirmAction) {
        self.close_modal();
        match action {
            ConfirmAction::DeleteTag(id) => self.delete_user_tag(&id),
            ConfirmAction::DeletePlaylist(key) => self.delete_playlist(&key),
            ConfirmAction::ClearListenLater => self.clear_listen_later(),
            ConfirmAction::RemoveTracks(ids) => self.remove_library_tracks(ids, true),
        }
    }

    pub(crate) fn reset_overlays(&mut self) {
        self.shortcut_rec = None;
        if self.modal == Some(ModalKind::RemotePair) {
            self.remote_auth.expire_pin_now();
        }
        self.modal = None;
        self.karaoke_open = false;
        self.visualizer.open = false;
        self.album_filter_active = false;
        self.artists_view.reset_transient();
        self.favorites_view.filter_active = false;
        self.favorites_view.table.close_popovers();
        self.favorites_view.table.active_search = None;
        for tv in [&mut self.artists_view.table, &mut self.album_table, &mut self.genre_table, &mut self.playlist_table, &mut self.mix_table] {
            tv.close_popovers();
            tv.active_search = None;
        }
        self.history_view.close_menus();
        self.history_view.filter_active = false;
        self.listen_later_view.reset_transient();
        self.composers_view.reset_transient();
        self.compositions_view.reset_transient();
        self.radio_view.reset_transient();
        self.user_tags_view.reset_transient();
        self.search_view.reset_transient();
        self.playlist_view.reset_transient();
        self.compact_sidebar_open = false;
        self.queue_ui.close_menus();
        self.tracks_view.close_popovers();
        self.tracks_view.active_search = None;
        self.hovered_track_row = None;
        self.flush_ai_config();
        self.ai_ui.active_field = None;
        self.ai_ui.model_menu.close();
        self.close_avatar_menu();
        self.close_output_picker();
    }

    pub fn go_home(&mut self) {
        self.reset_overlays();
        self.selected_genre = None;
        self.selected_album = None;
        self.artists_view.selected_artist = None;
        self.composers_view.selected = None;
        self.user_tags_view.selected_tag_id = None;
        self.genre_bio_expanded = false;
        self.nav = ActiveNav::Home;
    }
    pub fn open_genres(&mut self) {
        self.reset_overlays();
        self.selected_genre = None;
        self.genre_bio_expanded = false;
        self.nav = ActiveNav::Genres;
    }
    pub fn open_listen_later(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::ListenLater;
    }
    pub fn open_queue(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::Queue;
    }
    pub fn open_history(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::History;
    }
    pub fn open_albums(&mut self) {
        self.reset_overlays();
        self.selected_album = None;
        self.nav = ActiveNav::Albums;
    }
    pub fn open_artists(&mut self) {
        self.reset_overlays();
        self.artists_view.selected_artist = None;
        self.nav = ActiveNav::Artists;
    }
    pub fn open_artist_detail(&mut self, artist_name: &str) {
        let key = crate::artists::state::artist_key(artist_name);
        if !self.tracks.iter().any(|t| crate::artists::state::artist_key(&t.artist) == key) {
            return;
        }
        self.reset_overlays();
        self.artists_view.selected_artist = Some(key);
        self.artists_view.about_tab = false;
        self.nav = ActiveNav::Artists;
    }
    /// Opens Compositions filtered to one work with its recordings expanded.
    pub fn open_composition(&mut self, work_id: &str, title: &str) {
        self.reset_overlays();
        self.compositions_view.filter = title.to_string();
        self.compositions_view.selected = Some(format!("work:{work_id}"));
        self.nav = ActiveNav::Compositions;
    }
    pub fn open_tracks(&mut self) {
        self.reset_overlays();
        self.tracks_view.selected_track = None;
        self.tracks_view.detail_return_nav = None;
        self.nav = ActiveNav::Tracks;
    }

    pub fn open_track_detail(&mut self, track_id: &str, cx: &mut gpui::Context<Self>) {
        if self.track_by_id(track_id).is_none() {
            return;
        }
        let nav = self.nav.clone();
        self.reset_overlays();
        self.tracks_view.open_detail(&nav, track_id);
        self.nav = ActiveNav::Tracks;
        self.probe_local_lyrics_async(track_id.to_string(), cx);
    }

    pub fn close_track_detail(&mut self) {
        self.hovered_track_row = None;
        if let Some(prev) = self.tracks_view.close_detail() {
            self.nav = prev;
        }
    }
    pub fn open_favorites(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::Favorites;
    }
    pub fn open_made_for_you(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::MadeForYou;
    }
    pub fn open_mix(&mut self, key: String) {
        if self.nav != ActiveNav::Mix(key.clone()) {
            self.mix_table.reset_to_own_order();
        }
        self.reset_overlays();
        self.nav = ActiveNav::Mix(key);
    }
    pub fn open_settings(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::Settings;
    }

    pub fn open_settings_tab(&mut self, tab: crate::state::SettingsTab) {
        self.open_settings();
        self.settings_tab = tab;
    }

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
        // Plugin parameters change inside their own editor windows; snapshot them on every save.
        if !self.session.au_chain.slots.is_empty()
            && !self.remote_bridge.is_remote_client()
            && let Some((chain, status)) = self.audio.capture_au_chain(false)
            && chain.slots.len() == self.session.au_chain.slots.len()
        {
            self.session.au_chain = chain;
            self.engine_ui.au_status = status;
        }
        self.last_persist = Instant::now();
        if self.store.save_session(&self.session).is_err() {
            self.toast_error(t(self.session.locale, "toast.save_session_failed"));
        }
    }

    pub fn mark_persist_dirty(&mut self) {
        self.persist_dirty = true;
    }

    pub fn flush_persist_if_due(&mut self, now: Instant, force: bool) {
        if self.display_synced_rev != self.tracks_rev {
            self.display_synced_rev = self.tracks_rev;
            if let Some(sync) = &self.display_sync {
                sync.submit(&self.tracks);
            }
        }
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

    pub fn track_by_id(&self, id: &str) -> Option<&Track> {
        self.track_index.get(id).and_then(|&idx| self.tracks.get(idx))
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
