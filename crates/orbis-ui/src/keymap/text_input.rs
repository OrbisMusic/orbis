use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::settings::ai_state::AiInputField;
use crate::state::{ActiveNav, ModalKind, OrbisApp, SettingsTab};
use gpui::{Context, KeyDownEvent};

impl OrbisApp {
    pub(super) fn handle_active_text_field(
        &mut self,
        ev: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.modal.is_some() {
            return false;
        }
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;
        if self.nav == ActiveNav::Tracks
            && let Some(col) = self.tracks_view.active_search
        {
            if key == "enter" {
                self.tracks_view.active_search = None;
                cx.notify();
            } else if apply_text_key(self.tracks_view.query_mut(col), ev) {
                cx.notify();
            }
            return true;
        }
        if self.nav == ActiveNav::Albums && self.album_filter_active {
            if key == "enter" {
                self.album_filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.album_filter, ev) {
                cx.notify();
            }
            return true;
        }
        if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
            if key == "enter" {
                self.favorites_view.filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.favorites_view.filter, ev) {
                cx.notify();
            }
            return true;
        }
        if self.nav == ActiveNav::History && self.history_view.filter_active {
            if key == "enter" {
                self.history_view.filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.history_view.filter, ev) {
                cx.notify();
            }
            return true;
        }
        if self.nav == ActiveNav::ListenLater && self.listen_later_view.filter_active {
            if key == "enter" {
                self.listen_later_view.filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.listen_later_view.filter, ev) {
                cx.notify();
            }
            return true;
        }
        if let ActiveNav::Playlist(pl_key) = self.nav.clone() {
            if self.playlist_view.renaming {
                if key == "enter" {
                    self.commit_playlist_rename(&pl_key);
                    cx.notify();
                } else if apply_text_key(&mut self.playlist_view.rename_buf, ev) {
                    cx.notify();
                }
                return true;
            }
            if self.playlist_view.add_drawer_open {
                if key == "enter" {
                    self.playlist_view.add_drawer_open = false;
                    self.playlist_view.add_query.clear();
                    cx.notify();
                } else if apply_text_key(&mut self.playlist_view.add_query, ev) {
                    cx.notify();
                }
                return true;
            }
            if self.playlist_view.filter_active {
                if key == "enter" {
                    self.playlist_view.filter_active = false;
                    cx.notify();
                } else if apply_text_key(&mut self.playlist_view.filter, ev) {
                    cx.notify();
                }
                return true;
            }
        }
        if self.nav == ActiveNav::Settings
            && self.settings_tab == SettingsTab::AiEngine
            && let Some(field) = self.ai_ui.active_field
        {
            if mods.platform && key.eq_ignore_ascii_case("v") {
                self.paste_into_ai_field(field, cx);
                cx.notify();
            } else if mods.platform && key == "backspace" {
                self.ai_field_mut(field).clear();
                if field != AiInputField::ApiKey {
                    self.ai_ui.config_dirty = true;
                }
                cx.notify();
            } else if key == "enter" {
                if field == AiInputField::ApiKey {
                    self.save_ai_api_key(cx);
                } else {
                    self.flush_ai_config();
                    self.ai_ui.active_field = None;
                }
                cx.notify();
            } else if apply_text_key(self.ai_field_mut(field), ev) {
                if field != AiInputField::ApiKey {
                    self.ai_ui.config_dirty = true;
                }
                cx.notify();
            }
            return true;
        }
        false
    }

    pub(super) fn submit_modal_input(&mut self, modal: ModalKind, cx: &mut Context<Self>) {
        match modal {
            ModalKind::NewPlaylist(tid) => {
                let name = if self.input_text.trim().is_empty() {
                    DEFAULT_NEW_PLAYLIST_NAME.into()
                } else {
                    self.input_text.clone()
                };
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
    if key == "backspace" {
        buf.pop();
        return true;
    }
    if mods.platform || mods.control || mods.alt {
        return false;
    }
    if key == "space" {
        buf.push(' ');
        true
    } else if let Some(ch) = ev.keystroke.key_char.as_deref()
        && !ch.is_empty()
    {
        buf.push_str(ch);
        true
    } else if key.len() == 1 {
        buf.push_str(key);
        true
    } else {
        false
    }
}
