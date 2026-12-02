use crate::state::{ActiveNav, ConfirmAction, ModalKind, OrbisApp};

mod session_ops;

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
    /// Opens the artist's page once the catalog says the library has the artist; nothing happens otherwise.
    pub fn open_artist_detail(&mut self, artist_name: &str, cx: &mut gpui::Context<'_, Self>) {
        let key = crate::artists::state::artist_key(artist_name);
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let present = queries.ask(|r| orbis_types::QueryRequest::ArtistsPresent(vec![key.clone()], r)).await;
            if !present.is_some_and(|found| found.contains(&key)) {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                app.reset_overlays();
                app.artists_view.selected_artist = Some(key);
                app.artists_view.about_tab = false;
                app.nav = ActiveNav::Artists;
                app.invalidate(crate::region_views::Dirty::Nav, cx);
            });
        })
        .detach();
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

    /// The page shows the track once its row is read (`track_by_id`).
    pub fn open_track_detail(&mut self, track_id: &str, cx: &mut gpui::Context<'_, Self>) {
        let nav = self.nav.clone();
        self.reset_overlays();
        self.tracks_view.open_detail(&nav, track_id);
        self.nav = ActiveNav::Tracks;
        self.probe_local_lyrics_async(track_id.to_string(), cx);
        self.read_measured(track_id.to_string(), cx);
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
}
