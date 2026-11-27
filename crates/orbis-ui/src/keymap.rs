use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::settings::ai_state::AiInputField;
use crate::state::{ActiveNav, ModalKind, OrbisApp, SettingsTab};
use gpui::{Context, KeyDownEvent, Window};

impl OrbisApp {
    pub(crate) fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if mods.platform && mods.shift && key.eq_ignore_ascii_case("m") {
            self.toggle_mini_player();
            cx.notify();
            return;
        }
        if self.mini_player.active {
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
        if mods.platform && key.eq_ignore_ascii_case("k") {
            self.close_avatar_menu();
            self.close_output_picker();
            self.input_text.clear();
            self.engine_ui.search_hits.clear();
            self.engine_ui.ai_reply = None;
            self.modal = Some(ModalKind::Search);
            cx.notify();
            return;
        }
        if mods.platform && key.eq_ignore_ascii_case("f") {
            self.open_search(None, cx);
            cx.notify();
            return;
        }
        if mods.platform && key == "," {
            if self.nav == ActiveNav::Settings { self.go_home(); } else { self.open_settings(); }
            cx.notify();
            return;
        }
        if mods.platform && mods.shift && key.eq_ignore_ascii_case("r") {
            self.reset_deck_safe();
            cx.notify();
            return;
        }
        if key == "escape" && self.handle_escape_key() {
            cx.notify();
            return;
        }
        if self.handle_active_text_field(ev, cx) {
            return;
        }
        if let Some(modal) = self.modal.clone() {
            if matches!(modal, ModalKind::TagEditor(_)) {
                if key == "tab" { if let Some(ref mut ed) = self.engine_ui.tag_editor { ed.cycle_field(); cx.notify(); } }
                else if key == "enter" { self.preview_tag_edits(); cx.notify(); }
                else if let Some(ref mut ed) = self.engine_ui.tag_editor && apply_text_key(ed.active_buf_mut(), ev) { ed.preview_diffs.clear(); cx.notify(); }
                return;
            }
            if matches!(modal, ModalKind::Search | ModalKind::NewPlaylist(_)) {
                if key == "enter" {
                    self.submit_modal_input(modal, cx);
                    cx.notify();
                } else if apply_text_key(&mut self.input_text, ev) {
                    if matches!(modal, ModalKind::Search) { self.refresh_search(); }
                    cx.notify();
                }
                return;
            }
        }
        if mods.platform || mods.control || mods.alt {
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
        } else if self.nav == ActiveNav::Tracks && self.tracks_view.selected_track.is_some() {
            self.close_track_detail();
        } else if self.nav == ActiveNav::History && self.history_view.filter_active {
            self.history_view.clear_filter();
        } else if self.nav == ActiveNav::ListenLater && self.listen_later_view.filter_active {
            self.listen_later_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.album_filter_active {
            self.album_filter.clear();
            self.album_filter_active = false;
        } else if self.nav == ActiveNav::Artists && self.artists_view.filter_active {
            self.artists_view.clear_filter();
        } else if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
            self.favorites_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.selected_album.is_some() {
            self.selected_album = None;
        } else if self.nav == ActiveNav::Artists && self.artists_view.selected_artist.is_some() {
            self.artists_view.selected_artist = None;
        } else if self.nav == ActiveNav::Settings && self.ai_ui.active_field.is_some() {
            self.flush_ai_config();
            self.ai_ui.active_field = None;
        } else if self.nav == ActiveNav::Genres && self.selected_genre.is_some() {
            self.selected_genre = None;
            self.genre_bio_expanded = false;
        } else if self.handle_extra_view_escape() {
        } else {
            self.go_home();
        }
        true
    }

    fn handle_active_text_field(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.modal.is_some() { return false; }
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;
        if self.nav == ActiveNav::Tracks && let Some(col) = self.tracks_view.active_search {
            if key == "enter" { self.tracks_view.active_search = None; cx.notify(); }
            else if apply_text_key(self.tracks_view.query_mut(col), ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::Albums && self.album_filter_active {
            if key == "enter" { self.album_filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.album_filter, ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::Artists && self.artists_view.filter_active {
            if key == "enter" { self.artists_view.filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.artists_view.filter, ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
            if key == "enter" { self.favorites_view.filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.favorites_view.filter, ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::History && self.history_view.filter_active {
            if key == "enter" { self.history_view.filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.history_view.filter, ev) { cx.notify(); }
            return true;
        }
        if self.nav == ActiveNav::ListenLater && self.listen_later_view.filter_active {
            if key == "enter" { self.listen_later_view.filter_active = false; cx.notify(); }
            else if apply_text_key(&mut self.listen_later_view.filter, ev) { cx.notify(); }
            return true;
        }
        if let ActiveNav::Playlist(pl_key) = self.nav.clone() {
            if self.playlist_view.renaming {
                if key == "enter" { self.commit_playlist_rename(&pl_key); cx.notify(); }
                else if apply_text_key(&mut self.playlist_view.rename_buf, ev) { cx.notify(); }
                return true;
            }
            if self.playlist_view.add_drawer_open {
                if key == "enter" { self.playlist_view.add_drawer_open = false; self.playlist_view.add_query.clear(); cx.notify(); }
                else if apply_text_key(&mut self.playlist_view.add_query, ev) { cx.notify(); }
                return true;
            }
            if self.playlist_view.filter_active {
                if key == "enter" { self.playlist_view.filter_active = false; cx.notify(); }
                else if apply_text_key(&mut self.playlist_view.filter, ev) { cx.notify(); }
                return true;
            }
        }
        if self.nav == ActiveNav::Settings && self.settings_tab == SettingsTab::AiEngine
            && let Some(field) = self.ai_ui.active_field
        {
            if mods.platform && key.eq_ignore_ascii_case("v") {
                self.paste_into_ai_field(field, cx);
                cx.notify();
            } else if mods.platform && key == "backspace" {
                self.ai_field_mut(field).clear();
                if field != AiInputField::ApiKey { self.ai_ui.config_dirty = true; }
                cx.notify();
            } else if key == "enter" {
                if field == AiInputField::ApiKey { self.save_ai_api_key(cx); } else { self.flush_ai_config(); self.ai_ui.active_field = None; }
                cx.notify();
            } else if apply_text_key(self.ai_field_mut(field), ev) {
                if field != AiInputField::ApiKey { self.ai_ui.config_dirty = true; }
                cx.notify();
            }
            return true;
        }
        if self.handle_extra_view_text_field(ev, cx) {
            return true;
        }
        false
    }

    fn submit_modal_input(&mut self, modal: ModalKind, cx: &mut Context<Self>) {
        match modal {
            ModalKind::NewPlaylist(tid) => {
                let name = if self.input_text.trim().is_empty() { DEFAULT_NEW_PLAYLIST_NAME.into() } else { self.input_text.clone() };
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

pub(crate) fn apply_text_key(buf: &mut String, ev: &KeyDownEvent) -> bool {
    let key = ev.keystroke.key.as_str();
    let mods = &ev.keystroke.modifiers;
    if key == "backspace" { buf.pop(); return true; }
    if mods.platform || mods.control || mods.alt { return false; }
    if key == "space" { buf.push(' '); true }
    else if let Some(ch) = ev.keystroke.key_char.as_deref() && !ch.is_empty() { buf.push_str(ch); true }
    else if key.len() == 1 { buf.push_str(key); true }
    else { false }
}
