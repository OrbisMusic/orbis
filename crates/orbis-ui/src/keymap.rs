use crate::i18n;
use crate::library_logic::{DEFAULT_NEW_PLAYLIST_NAME, track_matches_query};
use crate::settings::ai_state::AiInputField;
use crate::state::{ActiveNav, ModalKind, OrbisApp, SettingsTab};
use gpui::{Context, KeyDownEvent, Window};
use orbis_control::{GearProfileStore, parse_slash_command};
use orbis_types::{DspConfig, OrbisCommand};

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
            self.modal = Some(ModalKind::Search);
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
        if key == "escape" && (self.modal.is_some() || self.avatar_menu_open || self.output_picker.open || self.compact_sidebar_open || self.queue_ui.has_open_menu() || self.history_view.has_open_menu() || self.playlist_view.has_open_menu() || matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres | ActiveNav::Albums | ActiveNav::Queue | ActiveNav::History | ActiveNav::Tracks | ActiveNav::Favorites | ActiveNav::Playlist(_))) {
            if self.modal.is_some() || self.avatar_menu_open || self.output_picker.open || self.compact_sidebar_open || self.queue_ui.has_open_menu() || self.history_view.has_open_menu() || self.playlist_view.has_open_menu() {
                self.close_modal();
                self.close_avatar_menu();
                self.close_output_picker();
                self.compact_sidebar_open = false;
                self.queue_ui.close_menus();
                self.history_view.close_menus();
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
            } else if self.nav == ActiveNav::History && self.history_view.filter_active {
                self.history_view.clear_filter();
            } else if self.nav == ActiveNav::Albums && self.album_filter_active {
                self.album_filter.clear();
                self.album_filter_active = false;
            } else if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
                self.favorites_view.clear_filter();
            } else if self.nav == ActiveNav::Albums && self.selected_album.is_some() {
                self.selected_album = None;
            } else if self.nav == ActiveNav::Settings && self.ai_ui.active_field.is_some() {
                self.ai_ui.active_field = None;
            } else if self.nav == ActiveNav::Genres && self.selected_genre.is_some() {
                self.selected_genre = None;
                self.genre_bio_expanded = false;
            } else {
                self.go_home();
            }
            cx.notify();
            return;
        }

        if self.modal.is_none()
            && self.nav == ActiveNav::Tracks
            && let Some(col) = self.tracks_view.active_search
        {
            if key == "enter" {
                self.tracks_view.active_search = None;
                cx.notify();
            } else if apply_text_key(self.tracks_view.query_mut(col), ev) {
                cx.notify();
            }
            return;
        }

        if self.modal.is_none() && self.nav == ActiveNav::Albums && self.album_filter_active {
            if key == "enter" {
                self.album_filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.album_filter, ev) {
                cx.notify();
            }
            return;
        }

        if self.modal.is_none() && self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
            if key == "enter" {
                self.favorites_view.filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.favorites_view.filter, ev) {
                cx.notify();
            }
            return;
        }

        if self.modal.is_none() && self.nav == ActiveNav::History && self.history_view.filter_active {
            if key == "enter" {
                self.history_view.filter_active = false;
                cx.notify();
            } else if apply_text_key(&mut self.history_view.filter, ev) {
                cx.notify();
            }
            return;
        }

        if self.modal.is_none() && let ActiveNav::Playlist(pl_key) = self.nav.clone() {
            if self.playlist_view.renaming {
                if key == "enter" {
                    self.commit_playlist_rename(&pl_key);
                    cx.notify();
                } else if apply_text_key(&mut self.playlist_view.rename_buf, ev) {
                    cx.notify();
                }
                return;
            }
            if self.playlist_view.add_drawer_open {
                if key == "enter" {
                    self.playlist_view.add_drawer_open = false;
                    self.playlist_view.add_query.clear();
                    cx.notify();
                } else if apply_text_key(&mut self.playlist_view.add_query, ev) {
                    cx.notify();
                }
                return;
            }
            if self.playlist_view.filter_active {
                if key == "enter" {
                    self.playlist_view.filter_active = false;
                    cx.notify();
                } else if apply_text_key(&mut self.playlist_view.filter, ev) {
                    cx.notify();
                }
                return;
            }
        }

        if self.modal.is_none()
            && self.nav == ActiveNav::Settings
            && self.settings_tab == SettingsTab::AiEngine
            && let Some(field) = self.ai_ui.active_field
        {
            if mods.platform && key.eq_ignore_ascii_case("v") {
                self.paste_into_ai_field(field, cx);
                cx.notify();
            } else if key == "enter" {
                if field == AiInputField::ApiKey {
                    self.save_ai_api_key(cx);
                } else {
                    self.persist();
                    self.ai_ui.active_field = None;
                }
                cx.notify();
            } else if apply_text_key(self.ai_field_mut(field), ev) {
                if field != AiInputField::ApiKey {
                    self.persist();
                }
                cx.notify();
            }
            return;
        }

        if let Some(modal) = self.modal.clone()
            && matches!(modal, ModalKind::Search | ModalKind::NewPlaylist(_))
        {
            if key == "enter" {
                self.submit_modal_input(modal, cx);
                cx.notify();
            } else if apply_text_key(&mut self.input_text, ev) {
                cx.notify();
            }
            return;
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

    pub fn run_slash_or_action(&mut self, raw: &str, cx: &mut Context<Self>) {
        let cmd = raw.trim().to_lowercase();
        if cmd.is_empty() {
            return;
        }
        match cmd.as_str() {
            "/peq warm" => { self.apply_dsp(DspConfig::warm_late_night()); self.close_modal(); return; }
            "/peq bypass" => { self.apply_dsp(DspConfig::default()); self.close_modal(); return; }
            "/theme" => {
                self.session.theme = self.session.theme.next();
                self.persist();
                self.notify_toast(self.session.theme.name());
                self.close_modal();
                return;
            }
            "/mode" => { self.toggle_color_mode(); self.close_modal(); return; }
            "/lang" => {
                self.session.locale = self.session.locale.next();
                self.persist();
                self.notify_toast(i18n::locale_name(self.session.locale));
                self.close_modal();
                return;
            }
            "/vu" => { self.session.slots.show_vu_strip = !self.session.slots.show_vu_strip; self.persist(); self.close_modal(); return; }
            "/mini" => { self.close_modal(); self.toggle_mini_player(); return; }
            "/import" => { self.import_default_music_folder(cx); self.close_modal(); return; }
            "/genres" => { self.open_genres(); return; }
            "/albums" => { self.open_albums(); return; }
            "/tracks" => { self.open_tracks(); return; }
            "/favorites" | "/favs" => { self.open_favorites(); return; }
            "/history" => { self.open_history(); return; }
            "/queue" => { self.open_queue(); return; }
            "/settings" => { self.open_settings(); return; }
            "/ai" => { self.open_settings(); self.settings_tab = SettingsTab::AiEngine; self.scan_ai_engines(false, cx); return; }
            "/remote" => { self.open_remote_pair(); return; }
            "/lens" => { self.modal = Some(ModalKind::FacetLens); return; }
            _ => {}
        }

        if let Some(parsed) = parse_slash_command(raw) {
            match parsed {
                OrbisCommand::Play => { if !self.audio.is_playing() { self.toggle_play(); } }
                OrbisCommand::Pause => { if self.audio.is_playing() { self.toggle_play(); } }
                OrbisCommand::TogglePlay => self.toggle_play(),
                OrbisCommand::Next => self.move_track(1, false),
                OrbisCommand::Prev => self.move_track(-1, false),
                OrbisCommand::Seek { seconds } => self.seek_to(seconds),
                OrbisCommand::SetVolume { volume } => self.set_volume(volume),
                OrbisCommand::SetMute { muted } => {
                    self.session.muted = muted;
                    self.sync_audio_dsp();
                    self.persist();
                }
                OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
                OrbisCommand::ApplyGearProfile { profile_id } => {
                    if let Some(gp) = GearProfileStore::new().get(&profile_id) {
                        self.apply_dsp(gp.dsp.clone());
                        self.toast_success(format!("Gear: {}", gp.name));
                    } else {
                        self.toast_error(format!("Unknown gear profile: {profile_id}"));
                    }
                }
                OrbisCommand::QueryLens { criteria } => {
                    self.lens_filter = criteria.include_genres.first().cloned().unwrap_or_else(|| "lossless".into());
                    self.modal = Some(ModalKind::FacetLens);
                    return;
                }
                OrbisCommand::StartOrbitRadio { seed_track_id, .. } => {
                    let seed = if seed_track_id.is_empty() {
                        self.current_track().map(|t| t.id.clone()).unwrap_or_default()
                    } else {
                        seed_track_id
                    };
                    self.start_orbit_radio_from(&seed);
                }
                OrbisCommand::SwitchDeck { deck_id } => {
                    self.active_deck_id = deck_id.clone();
                    self.toast_success(format!("Deck: {deck_id}"));
                }
                OrbisCommand::ResetDeckSafe => self.reset_deck_safe(),
                _ => {}
            }
            self.close_modal();
            return;
        }

        if cmd.starts_with('/') {
            self.toast_error(format!("Unknown command: {cmd}"));
        } else if let Some(first) = self.tracks.iter().find(|t| track_matches_query(t, &cmd)).map(|t| t.id.clone()) {
            self.close_modal();
            self.start_track_from_shelf(&first);
        }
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

fn apply_text_key(buf: &mut String, ev: &KeyDownEvent) -> bool {
    let key = ev.keystroke.key.as_str();
    let mods = &ev.keystroke.modifiers;
    if key == "backspace" { buf.pop(); return true; }
    if mods.platform || mods.control || mods.alt { return false; }
    if key == "space" { buf.push(' '); true }
    else if let Some(ch) = ev.keystroke.key_char.as_deref() && !ch.is_empty() { buf.push_str(ch); true }
    else if key.len() == 1 { buf.push_str(key); true }
    else { false }
}
