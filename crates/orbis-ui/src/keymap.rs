use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::settings::ai_state::AiInputField;
pub use crate::shell_input::keystroke_chord;
use crate::state::{ActiveNav, ModalKind, OrbisApp, SettingsTab};
use gpui::{Context, KeyDownEvent, Window};

mod routing;

impl OrbisApp {
    pub(crate) fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<'_, Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if orbis_deck::is_escape_hatch(&keystroke_chord(&ev.keystroke)) {
            self.reset_workspace_safe();
            self.invalidate(Dirty::All, cx);
            return;
        }
        if self.handle_mod_input_key(ev, cx) {
            return;
        }
        if self.mini_player.is_native() && !self.mini_player.page {
            if self.dispatch_bound_key(ev, true, cx) {
                return;
            }
            if !mods.platform && !mods.control && !mods.alt {
                match key {
                    "space" => self.toggle_play(),
                    "right" => self.seek_to(self.session.elapsed + 5.0),
                    "left" => self.seek_to(self.session.elapsed - 5.0),
                    "up" => self.adjust_mini_volume(5),
                    "down" => self.adjust_mini_volume(-5),
                    "m" | "M" => self.toggle_mini_mute(),
                    "p" | "P" => self.toggle_mini_sticky(),
                    _ => return,
                }
                // The mini player is the only view on screen; the core's events repaint the other windows.
                self.invalidate(Dirty::Layer(LayerKind::MiniPlayer), cx);
            }
            return;
        }
        if key == "escape" && self.handle_escape_key() {
            cx.stop_propagation();
            // Closes an overlay or a page's state, or leaves the page; the avatar menu takes the notification panel along.
            self.invalidate_each([Dirty::Nav, Dirty::Layer(LayerKind::Drawers), Dirty::Layer(LayerKind::VizOverlay), Dirty::Toast], cx);
            return;
        }
        // Every plain text field: editing keys here, typed text through the IME (see text_field). Enter/Tab stay per-field below.
        if let Some(buf) = self.active_text_buf() {
            if !matches!(key, "enter" | "tab") {
                if crate::text_field::apply_text_key(buf, ev, cx) {
                    self.on_text_field_edited(cx);
                }
                if !crate::text_field::passes_to_ime(ev) {
                    cx.stop_propagation();
                }
                self.repaint_text_field(cx);
                return;
            }
            cx.stop_propagation(); // or the IME would also insert "\n" / "\t"
        }
        if self.handle_active_text_field(ev, cx) {
            return;
        }
        if self.wizard.active {
            if key == "escape" && self.wizard.reopened {
                self.wizard.active = false;
                self.wizard.reopened = false;
                self.wizard.name_focused = false;
                self.invalidate(Dirty::All, cx);
                cx.stop_propagation();
            }
            return;
        }
        if let Some(modal) = self.modal.clone() {
            if matches!(modal, ModalKind::SmartPlaylist(_)) {
                if key == "enter" {
                    self.save_smart_playlist();
                    self.invalidate_each(Dirty::modal(), cx);
                    self.invalidate_each([Dirty::Library, Dirty::Nav], cx);
                }
                return;
            }
            if matches!(modal, ModalKind::Search | ModalKind::NewPlaylist(_) | ModalKind::NewTag) {
                if key == "enter" {
                    self.submit_modal_input(modal, cx);
                    self.invalidate_each(Dirty::modal(), cx);
                    self.invalidate_each([Dirty::Library, Dirty::Nav], cx);
                }
                return;
            }
        }
        if self.modal.is_none() && self.engine_ui.tag_inspector.open {
            if key == "tab" && self.engine_ui.tag_inspector.active_core_field().is_some() {
                self.engine_ui.tag_inspector.cycle_field(mods.shift);
                self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                return;
            }
            if key == "enter" && self.engine_ui.tag_inspector.focus.is_some() {
                self.handle_tag_inspector_enter(cx);
                return;
            }
            if mods.platform && key == "a" && self.engine_ui.tag_inspector.focus.is_none() {
                self.select_all_for_active_table(cx);
                cx.stop_propagation();
                return;
            }
        }
        if self.dispatch_bound_key(ev, false, cx) || mods.platform || mods.control || mods.alt {
            return;
        }
        match key {
            "]" | "[" if self.visualizer.open => {
                self.viz_step(key == "]");
                self.invalidate(Dirty::Layer(LayerKind::VizOverlay), cx);
            }
            "]" | "[" if self.karaoke_open => {
                if let Some(id) = self.current_track().map(|t| t.id.clone()) {
                    self.bump_karaoke_offset(&id, if key == "]" { 0.25 } else { -0.25 }, cx);
                    self.invalidate_each([Dirty::Layer(LayerKind::Karaoke), Dirty::Layer(LayerKind::Titlebar)], cx);
                }
            }
            "l" | "L" if self.visualizer.open => {
                self.viz_toggle_lock();
                self.invalidate_each([Dirty::Layer(LayerKind::VizOverlay), Dirty::Toast], cx);
                self.invalidate_each(Dirty::settings(), cx);
            }
            "f" | "F" if self.visualizer.open => {
                self.viz_toggle_fullscreen();
                self.invalidate(Dirty::Layer(LayerKind::VizOverlay), cx);
            }
            "h" | "H" if self.visualizer.open => {
                self.viz_favorite_current();
                self.invalidate_each([Dirty::Layer(LayerKind::VizOverlay), Dirty::Toast], cx);
                self.invalidate_each(Dirty::settings(), cx);
            }
            "space" => {
                self.toggle_play();
                self.invalidate(Dirty::Transport, cx);
            }
            "right" => {
                self.seek_to(self.session.elapsed + 5.0);
                self.invalidate(Dirty::ClockSecond, cx);
            }
            "left" => {
                self.seek_to(self.session.elapsed - 5.0);
                self.invalidate(Dirty::ClockSecond, cx);
            }
            "m" | "M" => {
                self.toggle_mute();
                self.invalidate_each([Dirty::Volume, Dirty::Toast], cx);
            }
            _ => {}
        }
    }

    /// The plain text field taking keys right now — the single source for key editing and the IME.
    /// Mirrors the routing in `handle_active_text_field` / `handle_extra_view_text_field` (which keep Enter/Tab).
    /// Not the Search page input (own editor) nor mod inputs (shell_input).
    pub(crate) fn active_text_buf(&mut self) -> Option<&mut String> {
        if self.wizard.active && self.wizard.step == crate::wizard::WizardStep::Profile && self.wizard.name_focused {
            return Some(&mut self.wizard.name_buf);
        }
        if matches!(self.modal, Some(ModalKind::ProfileEdit)) {
            return Some(&mut self.wizard.name_buf);
        }
        if self.spotlight.window.is_some() {
            return Some(&mut self.spotlight.query);
        }
        if matches!(self.modal, Some(ModalKind::SmartPlaylist(_))) {
            return self.smart_editor_mut().map(|ed| ed.active_buf_mut());
        }
        match &self.modal {
            Some(ModalKind::Search | ModalKind::NewPlaylist(_)) => return Some(&mut self.input_text),
            Some(ModalKind::NewTag) => return Some(&mut self.user_tags_view.draft_name),
            Some(_) => return None,
            None => {}
        }
        if self.engine_ui.tag_inspector.open && self.engine_ui.tag_inspector.focus.is_some() {
            return self.engine_ui.tag_inspector.active_buf_mut();
        }
        if self.amp_typing() {
            return Some(&mut self.amp.library.search);
        }
        if self.page_table_mut().is_some_and(|tv| tv.popover == Some(crate::tracks::TracksPopover::FormatSelect)) {
            return self.page_table_mut().map(|tv| &mut tv.format_search);
        }
        if let Some(col) = self.page_table_mut().and_then(|tv| tv.active_search) {
            return self.page_table_mut().map(|tv| tv.query_mut(col));
        }
        match self.nav {
            ActiveNav::Albums if self.album_filter_active => Some(&mut self.album_filter),
            ActiveNav::Artists if self.artists_view.filter_active => Some(&mut self.artists_view.filter),
            ActiveNav::Favorites if self.favorites_view.filter_active => Some(&mut self.favorites_view.filter),
            ActiveNav::History if self.history_view.filter_active => Some(&mut self.history_view.filter),
            ActiveNav::ListenLater if self.listen_later_view.filter_active => Some(&mut self.listen_later_view.filter),
            ActiveNav::Playlist(_) if self.playlist_view.renaming => Some(&mut self.playlist_view.rename_buf),
            ActiveNav::Playlist(_) if self.playlist_view.add_drawer_open => Some(&mut self.playlist_view.add_query),
            ActiveNav::Settings if matches!(self.settings_tab, SettingsTab::AiEngine | SettingsTab::Library) => {
                self.ai_ui.active_field.map(|f| self.ai_field_mut(f))
            }
            ActiveNav::Settings if self.settings_tab == SettingsTab::Visualizer && self.visualizer.filter_active => Some(&mut self.visualizer.filter),
            ActiveNav::LiveRadio => match self.radio_view.active_field {
                Some(f) => Some(self.radio_view.field_mut(f)),
                None => self.radio_view.filter_active.then_some(&mut self.radio_view.filter),
            },
            ActiveNav::Composers if self.composers_view.filter_active => Some(&mut self.composers_view.filter),
            ActiveNav::Compositions if self.compositions_view.filter_active => Some(&mut self.compositions_view.filter),
            ActiveNav::Tags if self.user_tags_view.adding_tracks => Some(&mut self.user_tags_view.picker_query),
            ActiveNav::Tags if self.user_tags_view.filter_active => Some(&mut self.user_tags_view.filter),
            _ => None,
        }
    }

    /// Redraws the view that shows the active field: the modal, or a page (Settings also in its modal); a Spotlight
    /// field is in another window.
    pub(crate) fn repaint_text_field(&mut self, cx: &mut Context<'_, Self>) {
        match (self.spotlight.window.is_some(), self.modal.is_some(), self.engine_ui.tag_inspector.open && self.engine_ui.tag_inspector.focus.is_some()) {
            (true, _, _) => self.notify_other_windows(cx),
            (false, true, _) => self.invalidate(Dirty::Layer(LayerKind::Modal), cx),
            (false, false, true) => self.invalidate(Dirty::Layer(LayerKind::Drawers), cx),
            (false, false, false) => self.invalidate(Dirty::Pages, cx),
        }
    }

    /// Side effects of editing the active field (keys or IME).
    pub(crate) fn on_text_field_edited(&mut self, cx: &mut Context<'_, Self>) {
        if self.spotlight.window.is_some() {
            self.schedule_spotlight_search(cx);
            return;
        }
        match self.modal {
            Some(ModalKind::Search) => self.schedule_search(cx),
            Some(_) => {}
            None if self.engine_ui.tag_inspector.open && self.engine_ui.tag_inspector.focus.is_some() => {
                self.engine_ui.tag_inspector.preview = None;
            }
            None if self.amp_typing() => self.amp.library.relist(),
            None => {
                if self.nav == ActiveNav::Settings
                    && self.ai_ui.active_field.is_some_and(|f| {
                        !matches!(f, AiInputField::ApiKey | AiInputField::AcoustIdKey | AiInputField::AcoustIdUserKey | AiInputField::DiscogsToken)
                    })
                {
                    self.ai_ui.config_dirty = true;
                }
            }
        }
    }
}
