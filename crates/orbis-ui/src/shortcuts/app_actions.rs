use super::{CATALOG, DISCOVER_PAGES, LIBRARY_PAGES, Shortcut, display, effective, find, reject_reason};
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use gpui::{Context, Keystroke};
use orbis_deck::{NativeSlot, normalize_chord, save_settings_atomic};
use std::time::Instant;

/// The sidebar: its ⌘ key hints.
const SIDEBAR: Dirty = Dirty::Local(ViewKey::Slot(NativeSlot::Sidebar));

impl OrbisApp {
    pub(crate) fn shortcut_label(&self, s: &Shortcut) -> String {
        let loc = self.session.locale;
        match s.id.strip_prefix("nav.playlist.").and_then(|n| n.parse::<usize>().ok()) {
            Some(n) => self.session.playlists.get(n - 1).map_or_else(|| tf(loc, s.label, &[("n", &n.to_string())]), |pl| pl.name.clone()),
            None => t(loc, s.label).to_string(),
        }
    }

    pub(crate) fn shortcut_chord(&self, id: &str) -> Option<String> {
        effective(&self.shell.settings.shortcuts, id)
    }

    /// Runs a catalog command (key binding or menu item) and redraws what it changed.
    pub(crate) fn run_shortcut(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        match id {
            "nav.search" => self.open_search(None, cx),
            "nav.settings" => {
                if self.nav == ActiveNav::Settings {
                    self.go_home()
                } else {
                    self.open_settings()
                }
            }
            "nav.back" => self.go_back(cx),
            "nav.forward" => self.go_forward(cx),
            "playback.toggle" => self.toggle_play(),
            "playback.next" => self.move_track(1, false),
            "playback.prev" => self.move_track(-1, false),
            "playback.volume_up" => {
                self.nudge_volume(5);
            }
            "playback.volume_down" => {
                self.nudge_volume(-5);
            }
            "playback.mute" => self.toggle_mute(),
            "playback.shuffle" => self.toggle_shuffle(),
            "playback.repeat" => {
                let next = self.session.repeat.next();
                self.session.repeat = next;
                self.mark_persist_dirty();
                self.notify_toast(crate::i18n::repeat_toast(self.session.locale, next));
            }
            "playback.like" => {
                if let Some(id) = self.current_track().map(|t| t.id.clone()) {
                    self.toggle_like_now(&id, cx)
                }
            }
            "app.command_palette" => self.open_command_palette(),
            "app.mini_player" => self.toggle_mini_player(cx),
            "app.visualizer" => {
                if crate::visualizer::VisualizerState::AVAILABLE && !self.audio.is_remote() {
                    self.toggle_visualizer()
                }
            }
            "app.bookmark" => self.toggle_bookmark_current(),
            "app.signal_path" => self.modal = Some(ModalKind::FidelityLedger),
            "app.tag_inspector" => self.open_tag_inspector_from_context(cx),
            "app.new_playlist" => {
                self.input_text.clear();
                self.modal = Some(ModalKind::NewPlaylist(None));
            }
            "app.import" => self.import_library_folders(cx),
            "app.next_layout" => self.switch_layout_from_menu(None, cx),
            "app.appearance" => self.toggle_color_mode(),
            "app.widgets" => {
                self.enter_widget_edit();
                self.apply_widget_edit(cx);
            }
            "app.lens" => {
                self.refresh_lens();
                self.modal = Some(ModalKind::FacetLens);
            }
            "app.shortcuts" => self.modal = Some(ModalKind::Shortcuts),
            _ => {
                if let Some(n) = id.strip_prefix("nav.playlist.").and_then(|n| n.parse::<usize>().ok()) {
                    if let Some(key) = self.session.playlists.get(n - 1).map(|pl| pl.key.clone()) {
                        self.open_sidebar_page(ActiveNav::Playlist(key));
                    }
                } else if let Some((_, nav)) = DISCOVER_PAGES.iter().chain(LIBRARY_PAGES.iter()).find(|(pid, _)| *pid == id) {
                    self.open_sidebar_page(nav.clone());
                }
            }
        }
        self.repaint_after_shortcut(id, cx);
    }

    /// What a sidebar click does: a page's root view, never a stale detail.
    pub(crate) fn open_sidebar_page(&mut self, nav: ActiveNav) {
        self.reset_overlays();
        self.search_view.input_focused = nav == ActiveNav::Search;
        match nav {
            ActiveNav::Tracks => {
                self.tracks_view.selected_track = None;
                self.tracks_view.detail_return_nav = None;
            }
            ActiveNav::Genres => self.selected_genre = None,
            ActiveNav::Albums => self.selected_album = None,
            ActiveNav::Composers => self.composers_view.selected = None,
            ActiveNav::Tags => {
                self.user_tags_view.selected_tag_id = None;
                self.refresh_user_tags();
            }
            ActiveNav::Artists => self.artists_view.selected_artist = None,
            _ => {}
        }
        self.nav = nav;
    }

    /// Writes one override (`None` = back to default, `Some("")` = unbound). A chord taken by another
    /// command moves here and that command becomes unbound (toasted), so no chord ever runs two things.
    pub(crate) fn set_shortcut(&mut self, id: &str, chord: Option<String>) {
        let Some(def) = find(id) else { return };
        let mut next = self.shell.settings.clone();
        if let Some(c) = chord.as_deref().filter(|c| !c.is_empty()) {
            for other in CATALOG.iter().filter(|s| s.id != id) {
                if effective(&next.shortcuts, other.id).as_deref() == Some(c) {
                    next.shortcuts.insert(other.id.into(), String::new());
                    let loc = self.session.locale;
                    let msg = tf(loc, "shortcuts.moved", &[("keys", &display(c)), ("from", &self.shortcut_label(other))]);
                    self.notify_toast(msg);
                }
            }
        }
        match chord {
            Some(c) if c != normalize_chord(def.default).unwrap_or_default() => {
                next.shortcuts.insert(id.into(), c);
            }
            _ => {
                next.shortcuts.remove(id);
            }
        }
        self.save_shortcut_settings(next);
    }

    pub(crate) fn reset_all_shortcuts(&mut self) {
        let mut next = self.shell.settings.clone();
        next.shortcuts.clear();
        self.save_shortcut_settings(next);
    }

    fn save_shortcut_settings(&mut self, next: orbis_deck::UserSettings) {
        if let Some(home) = self.shell.home.clone()
            && let Err(e) = save_settings_atomic(&home, &next)
        {
            self.toast_error(format!("settings.json: {e:#}"));
            return;
        }
        self.shell.settings = next;
    }

    /// Re-binds keys and menus when the overrides changed (UI edit or a hand-edited settings.json).
    pub(crate) fn sync_key_bindings(&mut self, cx: &mut Context<'_, Self>) {
        if self.applied_shortcuts.as_ref() == Some(&self.shell.settings.shortcuts) {
            return;
        }
        let map = self.shell.settings.shortcuts.clone();
        crate::app_menus::bind_all_keys(cx, &map);
        crate::app_menus::set_localized_menus(cx, self.session.locale);
        self.applied_shortcuts = Some(map);
    }

    /// Runs before key bindings: while recording it swallows every keystroke. `true` = stop dispatch.
    pub(crate) fn intercept_keystroke(&mut self, ks: &Keystroke, cx: &mut Context<'_, Self>) -> bool {
        if matches!(ks.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
            return false;
        }
        if self.cmd_down_at.take().is_some() {
            self.invalidate(SIDEBAR, cx);
        }
        let Some(id) = self.shortcut_rec else { return false };
        let m = &ks.modifiers;
        let plain = !(m.platform || m.control || m.alt || m.shift);
        match ks.key.as_str() {
            "escape" if plain => self.shortcut_rec = None,
            "backspace" | "delete" if plain => {
                self.shortcut_rec = None;
                self.set_shortcut(id, Some(String::new()));
            }
            _ => {
                let chord = crate::keymap::keystroke_chord(ks);
                match reject_reason(&chord) {
                    Some(key) => self.shortcut_rec_error = Some(tf(self.session.locale, key, &[("keys", &display(&chord))])),
                    None => {
                        self.shortcut_rec = None;
                        self.set_shortcut(id, Some(chord));
                    }
                }
            }
        }
        if self.shortcut_rec.is_none() {
            self.shortcut_rec_error = None;
        }
        // The editor on the Settings page; a new chord also shows in the sidebar's hints, the cheat sheet and a toast.
        self.invalidate_each(Dirty::settings(), cx);
        self.invalidate_each([SIDEBAR, Dirty::Layer(LayerKind::Modal), Dirty::Toast], cx);
        true
    }

    pub(crate) fn start_shortcut_recording(&mut self, id: &'static str) {
        self.shortcut_rec = (self.shortcut_rec != Some(id)).then_some(id);
        self.shortcut_rec_error = None;
    }

    /// ⌘ held alone shows the sidebar's key hints; any key or release hides them.
    pub(crate) fn on_modifiers(&mut self, mods: gpui::Modifiers, cx: &mut Context<'_, Self>) {
        self.held_mods = mods;
        // ⌘ alone (no ⌥/⌃/⇧): the sidebar shows its ⌘<key> hints at once.
        let cmd_alone = mods.platform && !mods.alt && !mods.control && !mods.shift;
        if cmd_alone != self.cmd_down_at.is_some() {
            self.cmd_down_at = cmd_alone.then(Instant::now);
            self.invalidate(SIDEBAR, cx);
        }
        // The recorder shows the held modifiers.
        if self.shortcut_rec.is_some() {
            self.invalidate_each(Dirty::settings(), cx);
        }
    }

    pub(crate) fn cmd_hint_visible(&self) -> bool {
        self.shortcut_rec.is_none() && self.cmd_down_at.is_some()
    }
}
