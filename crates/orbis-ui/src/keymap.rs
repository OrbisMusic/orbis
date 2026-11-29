use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::settings::ai_state::AiInputField;
use crate::state::{ActiveNav, ModalKind, OrbisApp, SettingsTab};
pub use crate::shell_input::keystroke_chord;
use gpui::{Context, KeyDownEvent, Window};

impl OrbisApp {
    pub(crate) fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if orbis_deck::is_escape_hatch(&keystroke_chord(&ev.keystroke)) {
            self.reset_workspace_safe();
            cx.notify();
            return;
        }
        if self.handle_mod_input_key(ev, cx) { return; }
        if self.mini_player.active {
            if self.dispatch_bound_key(ev, true, cx) { return; }
            if !mods.platform && !mods.control && !mods.alt {
                match key {
                    "space" => { self.toggle_play(); cx.notify(); }
                    "right" => { self.seek_to(self.session.elapsed + 5.0); cx.notify(); }
                    "left" => { self.seek_to(self.session.elapsed - 5.0); cx.notify(); }
                    "up" => { self.adjust_mini_volume(5); cx.notify(); }
                    "down" => { self.adjust_mini_volume(-5); cx.notify(); }
                    "m" | "M" => { self.toggle_mini_mute(); cx.notify(); }
                    "p" | "P" => { self.toggle_mini_sticky(); cx.notify(); }
                    _ => {}
                }
            }
            return;
        }
        if key == "escape" && self.handle_escape_key() {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Every plain text field: editing keys here, typed text through the IME (see text_field). Enter/Tab stay per-field below.
        if let Some(buf) = self.active_text_buf() {
            if !matches!(key, "enter" | "tab") {
                if crate::text_field::apply_text_key(buf, ev, cx) { self.on_text_field_edited(); }
                if !crate::text_field::passes_to_ime(ev) { cx.stop_propagation(); }
                cx.notify();
                return;
            }
            cx.stop_propagation(); // or the IME would also insert "\n" / "\t"
        }
        if self.handle_active_text_field(ev, cx) {
            return;
        }
        if let Some(modal) = self.modal.clone() {
            if matches!(modal, ModalKind::TagEditor(_)) {
                if key == "tab" { if let Some(ref mut ed) = self.engine_ui.tag_editor { ed.cycle_field(); cx.notify(); } }
                else if key == "enter" { self.preview_tag_edits(); cx.notify(); }
                return;
            }
            if matches!(modal, ModalKind::Search | ModalKind::NewPlaylist(_)) {
                if key == "enter" {
                    self.submit_modal_input(modal, cx);
                    cx.notify();
                }
                return;
            }
        }
        if self.dispatch_bound_key(ev, false, cx) || mods.platform || mods.control || mods.alt {
            return;
        }
        match key {
            "space" => { self.toggle_play(); cx.notify(); }
            "right" => { self.seek_to(self.session.elapsed + 5.0); cx.notify(); }
            "left" => { self.seek_to(self.session.elapsed - 5.0); cx.notify(); }
            "m" | "M" => { self.toggle_mute(); cx.notify(); }
            _ => {}
        }
    }

    fn handle_escape_key(&mut self) -> bool {
        let has_overlay = self.modal.is_some()
            || self.karaoke_open
            || self.avatar_menu_open
            || self.ai_ui.model_menu.open.is_some()
            || self.output_picker.open
            || self.compact_sidebar_open
            || self.queue_ui.has_open_menu()
            || self.history_view.has_open_menu()
            || self.listen_later_view.has_open_menu()
            || self.playlist_view.has_open_menu();
        let on_subpage = matches!(
            self.nav,
            ActiveNav::Settings | ActiveNav::Search | ActiveNav::Genres | ActiveNav::ListenLater | ActiveNav::Tags
                | ActiveNav::Albums | ActiveNav::Artists | ActiveNav::Queue | ActiveNav::History
                | ActiveNav::Tracks | ActiveNav::Favorites | ActiveNav::Composers
                | ActiveNav::Compositions | ActiveNav::LiveRadio | ActiveNav::Playlist(_)
        );
        if !has_overlay && !on_subpage {
            return false;
        }
        if has_overlay {
            if self.modal.is_some() {
                self.close_modal();
            } else if self.karaoke_open {
                self.karaoke_open = false;
            }
            self.close_avatar_menu();
            self.ai_ui.model_menu.close();
            self.close_output_picker();
            self.compact_sidebar_open = false;
            self.queue_ui.close_menus();
            self.history_view.close_menus();
            self.listen_later_view.close_menus();
            self.playlist_view.close_menus();
        } else if matches!(self.nav, ActiveNav::Playlist(_)) && self.playlist_view.renaming {
            self.playlist_view.renaming = false;
            self.playlist_view.rename_buf.clear();
        } else if matches!(self.nav, ActiveNav::Playlist(_)) && self.playlist_view.add_drawer_open {
            self.playlist_view.add_drawer_open = false;
            self.playlist_view.add_query.clear();
        } else if matches!(self.nav, ActiveNav::Playlist(_)) && self.playlist_view.filter_active {
            self.playlist_view.clear_filter();
        } else if self.nav == ActiveNav::Tracks && (self.tracks_view.popover.is_some() || self.tracks_view.active_search.is_some()) {
            self.tracks_view.close_popovers();
            self.tracks_view.active_search = None;
        } else if self.nav == ActiveNav::Favorites && (self.favorites_view.table.popover.is_some() || self.favorites_view.table.active_search.is_some()) {
            self.favorites_view.table.close_popovers();
            self.favorites_view.table.active_search = None;
        } else if let Some(tv) = match self.nav {
            ActiveNav::Artists => Some(&mut self.artists_view.table),
            ActiveNav::Albums => Some(&mut self.album_table),
            ActiveNav::Genres => Some(&mut self.genre_table),
            _ => None,
        }
        .filter(|tv| tv.popover.is_some() || tv.active_search.is_some())
        {
            tv.close_popovers();
            tv.active_search = None;
        } else if self.nav == ActiveNav::Tracks && self.tracks_view.selected_track.is_some() {
            self.close_track_detail();
        } else if self.nav == ActiveNav::History && self.history_view.filter_active { self.history_view.clear_filter();
        } else if self.nav == ActiveNav::ListenLater && self.listen_later_view.filter_active { self.listen_later_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.album_filter_active { self.album_filter.clear(); self.album_filter_active = false;
        } else if self.nav == ActiveNav::Artists && self.artists_view.filter_active { self.artists_view.clear_filter();
        } else if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active { self.favorites_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.selected_album.is_some() { self.selected_album = None;
        } else if self.nav == ActiveNav::Artists && self.artists_view.selected_artist.is_some() { self.artists_view.selected_artist = None;
        } else if self.nav == ActiveNav::Settings && self.ai_ui.active_field.is_some() { self.flush_ai_config(); self.ai_ui.active_field = None;
        } else if self.nav == ActiveNav::Genres && self.selected_genre.is_some() { self.selected_genre = None; self.genre_bio_expanded = false;
        } else if self.handle_extra_view_escape() {
        } else {
            self.go_home();
        }
        true
    }

    fn handle_active_text_field(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.modal.is_some() { return false; }
        let key = ev.keystroke.key.as_str();
        for (nav, tv) in [(ActiveNav::Tracks, &mut self.tracks_view), (ActiveNav::Favorites, &mut self.favorites_view.table)] {
            if self.nav == nav && tv.active_search.is_some() {
                if key == "enter" { tv.active_search = None; cx.notify(); }
                return true;
            }
        }
        let simple_filter = match self.nav {
            ActiveNav::Albums if self.album_filter_active => Some(&mut self.album_filter_active),
            ActiveNav::Artists if self.artists_view.filter_active => Some(&mut self.artists_view.filter_active),
            ActiveNav::Favorites if self.favorites_view.filter_active => Some(&mut self.favorites_view.filter_active),
            ActiveNav::History if self.history_view.filter_active => Some(&mut self.history_view.filter_active),
            ActiveNav::ListenLater if self.listen_later_view.filter_active => Some(&mut self.listen_later_view.filter_active),
            _ => None,
        };
        if let Some(active) = simple_filter {
            if key == "enter" { *active = false; cx.notify(); }
            return true;
        }
        if let ActiveNav::Playlist(pl_key) = self.nav.clone() {
            if self.playlist_view.renaming {
                if key == "enter" { self.commit_playlist_rename(&pl_key); cx.notify(); }
                return true;
            }
            if self.playlist_view.add_drawer_open {
                if key == "enter" { self.playlist_view.add_drawer_open = false; self.playlist_view.add_query.clear(); cx.notify(); }
                return true;
            }
            if self.playlist_view.filter_active {
                if key == "enter" { self.playlist_view.filter_active = false; cx.notify(); }
                return true;
            }
        }
        if self.nav == ActiveNav::Settings && self.settings_tab == SettingsTab::AiEngine
            && let Some(field) = self.ai_ui.active_field
        {
            if key == "enter" {
                if field == AiInputField::ApiKey { self.save_ai_api_key(cx); } else { self.flush_ai_config(); self.ai_ui.active_field = None; }
                cx.notify();
            }
            return true;
        }
        self.handle_extra_view_text_field(ev, cx)
    }

    fn submit_modal_input(&mut self, modal: ModalKind, cx: &mut Context<Self>) {
        match modal {
            ModalKind::NewPlaylist(tid) => {
                let name = if self.input_text.trim().is_empty() { crate::i18n::t(self.session.locale, DEFAULT_NEW_PLAYLIST_NAME).into() } else { self.input_text.clone() };
                self.create_playlist(&name, tid);
            }
            ModalKind::Search => {
                let input = self.input_text.clone();
                self.run_slash_or_action(&input, cx);
            }
            _ => {}
        }
    }
}

impl OrbisApp {
    /// The plain text field taking keys right now — the single source for key editing and the IME.
    /// Mirrors the routing in `handle_active_text_field` / `handle_extra_view_text_field` (which keep Enter/Tab).
    /// Not the Search page input (own editor) nor mod inputs (shell_input).
    pub(crate) fn active_text_buf(&mut self) -> Option<&mut String> {
        match &self.modal {
            Some(ModalKind::TagEditor(_)) => return self.engine_ui.tag_editor.as_mut().map(|ed| ed.active_buf_mut()),
            Some(ModalKind::Search | ModalKind::NewPlaylist(_)) => return Some(&mut self.input_text),
            Some(_) => return None,
            None => {}
        }
        match self.nav {
            ActiveNav::Tracks => self.tracks_view.active_search.map(|col| self.tracks_view.query_mut(col)),
            ActiveNav::Albums if self.album_filter_active => Some(&mut self.album_filter),
            ActiveNav::Artists if self.artists_view.filter_active => Some(&mut self.artists_view.filter),
            ActiveNav::Favorites if let Some(col) = self.favorites_view.table.active_search => Some(self.favorites_view.table.query_mut(col)),
            ActiveNav::Favorites if self.favorites_view.filter_active => Some(&mut self.favorites_view.filter),
            ActiveNav::History if self.history_view.filter_active => Some(&mut self.history_view.filter),
            ActiveNav::ListenLater if self.listen_later_view.filter_active => Some(&mut self.listen_later_view.filter),
            ActiveNav::Playlist(_) if self.playlist_view.renaming => Some(&mut self.playlist_view.rename_buf),
            ActiveNav::Playlist(_) if self.playlist_view.add_drawer_open => Some(&mut self.playlist_view.add_query),
            ActiveNav::Playlist(_) if self.playlist_view.filter_active => Some(&mut self.playlist_view.filter),
            ActiveNav::Settings if self.settings_tab == SettingsTab::AiEngine => self.ai_ui.active_field.map(|f| self.ai_field_mut(f)),
            ActiveNav::LiveRadio => match self.radio_view.active_field {
                Some(f) => Some(self.radio_view.field_mut(f)),
                None => self.radio_view.filter_active.then_some(&mut self.radio_view.filter),
            },
            ActiveNav::Composers if self.composers_view.filter_active => Some(&mut self.composers_view.filter),
            ActiveNav::Compositions if self.compositions_view.filter_active => Some(&mut self.compositions_view.filter),
            ActiveNav::Tags if self.user_tags_view.creating => Some(&mut self.user_tags_view.draft_name),
            ActiveNav::Tags if self.user_tags_view.adding_tracks => Some(&mut self.user_tags_view.picker_query),
            ActiveNav::Tags if self.user_tags_view.filter_active => Some(&mut self.user_tags_view.filter),
            _ => None,
        }
    }

    /// Side effects of editing the active field (keys or IME).
    pub(crate) fn on_text_field_edited(&mut self) {
        match self.modal {
            Some(ModalKind::TagEditor(_)) => { if let Some(ed) = self.engine_ui.tag_editor.as_mut() { ed.preview_diffs.clear(); } }
            Some(ModalKind::Search) => self.refresh_search(),
            Some(_) => {}
            None => {
                if self.nav == ActiveNav::Settings && self.ai_ui.active_field.is_some_and(|f| f != AiInputField::ApiKey) {
                    self.ai_ui.config_dirty = true;
                }
            }
        }
    }
}
