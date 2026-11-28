mod text_input;

pub use crate::shell_input::keystroke_chord;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use gpui::{Context, KeyDownEvent, Window};
pub(crate) use text_input::apply_text_key;

impl OrbisApp {
    pub(crate) fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if orbis_deck::is_escape_hatch(&keystroke_chord(&ev.keystroke)) {
            self.reset_workspace_safe();
            cx.notify();
            return;
        }
        if mods.platform && mods.shift && key.eq_ignore_ascii_case("m") {
            self.toggle_mini_player();
            cx.notify();
            return;
        }
        if self.handle_mod_input_key(ev, cx) {
            return;
        }
        if self.mini_player.active {
            if self.dispatch_bound_key(ev, true, cx) {
                return;
            }
            if !mods.platform && !mods.control && !mods.alt {
                match key {
                    "space" => {
                        self.toggle_play();
                        cx.notify();
                    }
                    "right" => {
                        self.seek_to(self.session.elapsed + 5.0);
                        cx.notify();
                    }
                    "left" => {
                        self.seek_to(self.session.elapsed - 5.0);
                        cx.notify();
                    }
                    "up" => {
                        self.adjust_mini_volume(5);
                        cx.notify();
                    }
                    "down" => {
                        self.adjust_mini_volume(-5);
                        cx.notify();
                    }
                    "m" | "M" => {
                        self.toggle_mini_mute();
                        cx.notify();
                    }
                    "p" | "P" => {
                        self.toggle_mini_sticky();
                        cx.notify();
                    }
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
        if mods.platform && key == "," {
            if self.nav == ActiveNav::Settings {
                self.go_home();
            } else {
                self.open_settings();
            }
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
                if key == "tab" {
                    if let Some(ref mut ed) = self.engine_ui.tag_editor {
                        ed.cycle_field();
                        cx.notify();
                    }
                } else if key == "enter" {
                    self.preview_tag_edits();
                    cx.notify();
                } else if let Some(ref mut ed) = self.engine_ui.tag_editor
                    && apply_text_key(ed.active_buf_mut(), ev)
                {
                    ed.preview_diffs.clear();
                    cx.notify();
                }
                return;
            }
            if matches!(modal, ModalKind::Search | ModalKind::NewPlaylist(_)) {
                if key == "enter" {
                    self.submit_modal_input(modal, cx);
                    cx.notify();
                } else if apply_text_key(&mut self.input_text, ev) {
                    if matches!(modal, ModalKind::Search) {
                        self.refresh_search();
                    }
                    cx.notify();
                }
                return;
            }
        }
        if self.dispatch_bound_key(ev, false, cx) || mods.platform || mods.control || mods.alt {
            return;
        }
        match key {
            "space" => {
                self.toggle_play();
                cx.notify();
            }
            "right" => {
                self.seek_to(self.session.elapsed + 5.0);
                cx.notify();
            }
            "left" => {
                self.seek_to(self.session.elapsed - 5.0);
                cx.notify();
            }
            "m" | "M" => {
                self.toggle_mute();
                cx.notify();
            }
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
            ActiveNav::Settings
                | ActiveNav::Genres
                | ActiveNav::ListenLater
                | ActiveNav::Albums
                | ActiveNav::Queue
                | ActiveNav::History
                | ActiveNav::Tracks
                | ActiveNav::Favorites
                | ActiveNav::Playlist(_)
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
        } else if self.nav == ActiveNav::Tracks
            && (self.tracks_view.popover.is_some() || self.tracks_view.active_search.is_some())
        {
            self.tracks_view.close_popovers();
            self.tracks_view.active_search = None;
        } else if self.nav == ActiveNav::History && self.history_view.filter_active {
            self.history_view.clear_filter();
        } else if self.nav == ActiveNav::ListenLater && self.listen_later_view.filter_active {
            self.listen_later_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.album_filter_active {
            self.album_filter.clear();
            self.album_filter_active = false;
        } else if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
            self.favorites_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.selected_album.is_some() {
            self.selected_album = None;
        } else if self.nav == ActiveNav::Settings && self.ai_ui.active_field.is_some() {
            self.flush_ai_config();
            self.ai_ui.active_field = None;
        } else if self.nav == ActiveNav::Genres && self.selected_genre.is_some() {
            self.selected_genre = None;
            self.genre_bio_expanded = false;
        } else {
            self.go_home();
        }
        true
    }
}
