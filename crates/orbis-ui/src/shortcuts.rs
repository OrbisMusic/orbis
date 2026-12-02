//! Editable in-app shortcuts: one catalog (id, label, default chord), user overrides in `settings.json`
//! (`shortcuts`), recording from Settings ▸ Shortcuts, and the ⌘-hold hints on the sidebar.
use crate::i18n::{t, tf};
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use gpui::{Context, Keystroke};
use orbis_deck::{normalize_chord, save_settings_atomic};
use std::collections::BTreeMap;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Navigate,
    Playlists,
    Playback,
    App,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Navigate, Group::Playlists, Group::Playback, Group::App];
    pub fn label_key(self) -> &'static str {
        match self {
            Group::Navigate => "shortcuts.group_navigate",
            Group::Playlists => "shortcuts.group_playlists",
            Group::Playback => "shortcuts.group_playback",
            Group::App => "shortcuts.group_app",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Shortcut {
    pub id: &'static str,
    /// i18n key; playlist slots show the playlist's own name instead.
    pub label: &'static str,
    pub default: &'static str,
    pub group: Group,
}

const fn sc(id: &'static str, label: &'static str, default: &'static str, group: Group) -> Shortcut {
    Shortcut { id, label, default, group }
}

/// Sidebar pages in visual order; the id doubles as the page's i18n label key.
pub const DISCOVER_PAGES: [(&str, ActiveNav); 7] = [
    ("nav.home", ActiveNav::Home),
    ("nav.genres", ActiveNav::Genres),
    ("nav.listen_later", ActiveNav::ListenLater),
    ("nav.bookmarks", ActiveNav::Bookmarks),
    ("nav.tags", ActiveNav::Tags),
    ("nav.queue", ActiveNav::Queue),
    ("nav.history", ActiveNav::History),
];
pub const LIBRARY_PAGES: [(&str, ActiveNav); 8] = [
    ("nav.albums", ActiveNav::Albums),
    ("nav.artists", ActiveNav::Artists),
    ("nav.tracks", ActiveNav::Tracks),
    ("nav.favorites", ActiveNav::Favorites),
    ("nav.made_for_you", ActiveNav::MadeForYou),
    ("nav.composers", ActiveNav::Composers),
    ("nav.compositions", ActiveNav::Compositions),
    ("nav.live_radio", ActiveNav::LiveRadio),
];
pub const PLAYLIST_SLOTS: usize = 9;

use Group::{App, Navigate, Playback, Playlists};
pub static CATALOG: [Shortcut; 49] = [
    // Sidebar: ⌘1–7 Discover, ⌥⌘1–7 Library, ⌃⌘1–9 playlists.
    sc("nav.home", "nav.home", "cmd-1", Navigate),
    sc("nav.genres", "nav.genres", "cmd-2", Navigate),
    sc("nav.listen_later", "nav.listen_later", "cmd-3", Navigate),
    sc("nav.bookmarks", "nav.bookmarks", "cmd-4", Navigate),
    sc("nav.tags", "nav.tags", "cmd-5", Navigate),
    sc("nav.queue", "nav.queue", "cmd-6", Navigate),
    sc("nav.history", "nav.history", "cmd-7", Navigate),
    sc("nav.albums", "nav.albums", "alt-cmd-1", Navigate),
    sc("nav.artists", "nav.artists", "alt-cmd-2", Navigate),
    sc("nav.tracks", "nav.tracks", "alt-cmd-3", Navigate),
    sc("nav.favorites", "nav.favorites", "alt-cmd-4", Navigate),
    sc("nav.made_for_you", "nav.made_for_you", "", Navigate),
    sc("nav.composers", "nav.composers", "alt-cmd-5", Navigate),
    sc("nav.compositions", "nav.compositions", "alt-cmd-6", Navigate),
    sc("nav.live_radio", "nav.live_radio", "alt-cmd-7", Navigate),
    sc("nav.search", "nav.search", "cmd-f", Navigate),
    sc("nav.settings", "shortcut.settings", "cmd-,", Navigate),
    sc("nav.back", "menu.bar.back", "cmd-[", Navigate),
    sc("nav.forward", "menu.bar.forward", "cmd-]", Navigate),
    sc("nav.playlist.1", "shortcuts.playlist_n", "ctrl-cmd-1", Playlists),
    sc("nav.playlist.2", "shortcuts.playlist_n", "ctrl-cmd-2", Playlists),
    sc("nav.playlist.3", "shortcuts.playlist_n", "ctrl-cmd-3", Playlists),
    sc("nav.playlist.4", "shortcuts.playlist_n", "ctrl-cmd-4", Playlists),
    sc("nav.playlist.5", "shortcuts.playlist_n", "ctrl-cmd-5", Playlists),
    sc("nav.playlist.6", "shortcuts.playlist_n", "ctrl-cmd-6", Playlists),
    sc("nav.playlist.7", "shortcuts.playlist_n", "ctrl-cmd-7", Playlists),
    sc("nav.playlist.8", "shortcuts.playlist_n", "ctrl-cmd-8", Playlists),
    sc("nav.playlist.9", "shortcuts.playlist_n", "ctrl-cmd-9", Playlists),
    sc("playback.toggle", "shortcut.play", "cmd-enter", Playback),
    sc("playback.next", "menu.bar.next", "cmd-right", Playback),
    sc("playback.prev", "menu.bar.prev", "cmd-left", Playback),
    sc("playback.volume_up", "shortcuts.volume_up", "cmd-up", Playback),
    sc("playback.volume_down", "shortcuts.volume_down", "cmd-down", Playback),
    sc("playback.mute", "shortcut.mute", "alt-cmd-down", Playback),
    sc("playback.shuffle", "settings.shuffle", "cmd-s", Playback),
    sc("playback.repeat", "settings.repeat", "cmd-r", Playback),
    sc("playback.like", "menu.bar.toggle_fav", "cmd-l", Playback),
    sc("app.command_palette", "shortcut.search", "cmd-k", App),
    sc("app.mini_player", "shortcut.mini_player", "shift-cmd-m", App),
    sc("app.visualizer", "tip.visualizer", "shift-cmd-v", App),
    sc("app.bookmark", "menu.bar.bookmark_page", "cmd-d", App),
    sc("app.signal_path", "modal.fidelity_title", "cmd-i", App),
    sc("app.new_playlist", "modal.create_playlist_title", "cmd-n", App),
    sc("app.import", "modal.profile_import", "cmd-o", App),
    sc("app.next_layout", "menu.layout_next", "shift-cmd-l", App),
    sc("app.appearance", "menu.bar.toggle_mode", "shift-cmd-a", App),
    sc("app.widgets", "widgets.cmd_edit", "", App),
    sc("app.lens", "menu.lens_radio", "", App),
    sc("app.shortcuts", "modal.shortcuts_title", "cmd-/", App),
];

/// Chords the system or the escape hatch own; recording them is refused.
const RESERVED: [&str; 12] =
    ["cmd-q", "cmd-h", "alt-cmd-h", "cmd-m", "cmd-w", "cmd-tab", "cmd-space", "ctrl-space", "shift-cmd-3", "shift-cmd-4", "shift-cmd-5", "shift-cmd-r"];

pub fn find(id: &str) -> Option<&'static Shortcut> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The chord `id` runs on now (`None` = unbound).
pub fn effective(overrides: &BTreeMap<String, String>, id: &str) -> Option<String> {
    let raw = match overrides.get(id) {
        Some(v) => v.as_str(),
        None => find(id)?.default,
    };
    normalize_chord(raw)
}

/// Every bound `(id, chord)`; when two ids claim one chord (hand-edited settings), the first wins.
pub fn bindings(overrides: &BTreeMap<String, String>) -> Vec<(&'static str, String)> {
    let mut seen = std::collections::HashSet::new();
    CATALOG.iter().filter_map(|s| effective(overrides, s.id).map(|c| (s.id, c))).filter(|(_, c)| seen.insert(c.clone())).collect()
}

/// Chords a focused text field needs (caret moves, clipboard, submit): bound with `!editing` so typing keeps them.
pub fn is_text_chord(chord: &str) -> bool {
    let (mods, key) = split(chord);
    let only_cmd_shift = !mods.contains(&"ctrl") && !mods.contains(&"alt");
    matches!(key, "left" | "right" | "up" | "down" | "home" | "end" | "backspace" | "delete" | "enter" | "tab")
        || (only_cmd_shift && matches!(key, "a" | "c" | "v" | "x" | "z"))
}

fn split(chord: &str) -> (Vec<&'static str>, &str) {
    let mut rest = chord;
    let mut mods = Vec::new();
    for m in ["ctrl", "alt", "shift", "cmd"] {
        if let Some(r) = rest.strip_prefix(m).and_then(|r| r.strip_prefix('-')).filter(|r| !r.is_empty()) {
            mods.push(m);
            rest = r;
        }
    }
    (mods, rest)
}

/// macOS glyphs in menu order (⌃⌥⇧⌘) then the key: `alt-cmd-down` → `["⌥", "⌘", "↓"]`.
pub fn glyphs(chord: &str) -> Vec<String> {
    let (mods, key) = split(chord);
    let mut out: Vec<String> = mods
        .iter()
        .map(|m| {
            match *m {
                "ctrl" => "⌃",
                "alt" => "⌥",
                "shift" => "⇧",
                _ => "⌘",
            }
            .to_string()
        })
        .collect();
    out.push(match key {
        "left" => "←".into(),
        "right" => "→".into(),
        "up" => "↑".into(),
        "down" => "↓".into(),
        "enter" => "↩".into(),
        "backspace" => "⌫".into(),
        "delete" => "⌦".into(),
        "escape" => "⎋".into(),
        "tab" => "⇥".into(),
        "space" => "Space".into(),
        "pageup" => "⇞".into(),
        "pagedown" => "⇟".into(),
        "home" => "↖".into(),
        "end" => "↘".into(),
        k => k.to_uppercase(),
    });
    out
}

pub fn display(chord: &str) -> String {
    glyphs(chord).concat()
}

/// The key of a plain `⌘<key>` chord (`cmd-1` → `1`); `None` when other modifiers are involved.
pub fn cmd_only_key(chord: &str) -> Option<String> {
    (split(chord).0 == ["cmd"]).then(|| glyphs(chord).pop()).flatten()
}

/// Why `chord` can't be recorded, as an i18n key; `None` = accepted.
pub fn reject_reason(chord: &str) -> Option<&'static str> {
    let (mods, key) = split(chord);
    let has_mod = mods.iter().any(|m| *m != "shift");
    let fn_key = key.len() > 1 && key.starts_with('f') && key[1..].parse::<u8>().is_ok();
    if RESERVED.contains(&chord) {
        return Some("shortcuts.err_reserved");
    }
    if !has_mod && !fn_key {
        return Some("shortcuts.err_needs_mod");
    }
    if gpui::Keystroke::parse(chord).is_err() {
        return Some("shortcuts.err_invalid");
    }
    None
}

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

    /// Runs a catalog command (key binding or menu item).
    pub(crate) fn run_shortcut(&mut self, id: &str, cx: &mut Context<Self>) {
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
                    self.toggle_like(&id)
                }
            }
            "app.command_palette" => self.open_command_palette(),
            "app.mini_player" => self.toggle_mini_player(),
            "app.visualizer" => {
                if crate::visualizer::VisualizerState::AVAILABLE && !self.audio.is_remote() {
                    self.toggle_visualizer()
                }
            }
            "app.bookmark" => self.toggle_bookmark_current(),
            "app.signal_path" => self.modal = Some(ModalKind::FidelityLedger),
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
    pub(crate) fn sync_key_bindings(&mut self, cx: &mut Context<Self>) {
        if self.applied_shortcuts.as_ref() == Some(&self.shell.settings.shortcuts) {
            return;
        }
        let map = self.shell.settings.shortcuts.clone();
        crate::app_menus::bind_all_keys(cx, &map);
        crate::app_menus::set_localized_menus(cx, self.session.locale);
        self.applied_shortcuts = Some(map);
    }

    /// Runs before key bindings: while recording it swallows every keystroke. `true` = stop dispatch.
    pub(crate) fn intercept_keystroke(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        if matches!(ks.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
            return false;
        }
        if self.cmd_down_at.take().is_some() {
            cx.notify();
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
        cx.notify();
        true
    }

    pub(crate) fn start_shortcut_recording(&mut self, id: &'static str) {
        self.shortcut_rec = (self.shortcut_rec != Some(id)).then_some(id);
        self.shortcut_rec_error = None;
    }

    /// ⌘ held alone shows the sidebar's key hints; any key or release hides them.
    pub(crate) fn on_modifiers(&mut self, mods: gpui::Modifiers, cx: &mut Context<Self>) {
        self.held_mods = mods;
        // ⌘ alone (no ⌥/⌃/⇧): the sidebar shows its ⌘<key> hints at once.
        let cmd_alone = mods.platform && !mods.alt && !mods.control && !mods.shift;
        if cmd_alone != self.cmd_down_at.is_some() {
            self.cmd_down_at = cmd_alone.then(Instant::now);
            cx.notify();
        }
        if self.shortcut_rec.is_some() {
            cx.notify();
        }
    }

    pub(crate) fn cmd_hint_visible(&self) -> bool {
        self.shortcut_rec.is_none() && self.cmd_down_at.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_unique_and_defaults_valid() {
        let mut ids = std::collections::HashSet::new();
        let mut chords = std::collections::HashSet::new();
        for s in &CATALOG {
            assert!(ids.insert(s.id), "dup id {}", s.id);
            if s.default.is_empty() {
                continue;
            }
            let c = normalize_chord(s.default).unwrap();
            assert_eq!(c, s.default, "default not normalized: {}", s.id);
            assert!(chords.insert(c.clone()), "dup default {c}");
            assert_eq!(reject_reason(&c), None, "{c}");
        }
        for (id, _) in DISCOVER_PAGES.iter().chain(LIBRARY_PAGES.iter()) {
            assert!(find(id).is_some(), "sidebar page {id} has no shortcut");
        }
        assert_eq!(CATALOG.iter().filter(|s| s.group == Playlists).count(), PLAYLIST_SLOTS);
    }

    #[test]
    fn overrides_and_glyphs() {
        let mut o = BTreeMap::new();
        assert_eq!(effective(&o, "playback.mute").as_deref(), Some("alt-cmd-down"));
        o.insert("playback.mute".into(), String::new());
        assert_eq!(effective(&o, "playback.mute"), None);
        o.insert("playback.next".into(), "cmd-k".into());
        let b = bindings(&o);
        assert_eq!(b.iter().filter(|(_, c)| c == "cmd-k").count(), 1);
        assert_eq!(display("alt-cmd-down"), "⌥⌘↓");
        assert_eq!(display("ctrl-alt-shift-cmd-k"), "⌃⌥⇧⌘K");
        assert_eq!(display("cmd--"), "⌘-");
        assert_eq!(cmd_only_key("cmd-1").as_deref(), Some("1"));
        assert_eq!(cmd_only_key("alt-cmd-1"), None);
        assert_eq!(cmd_only_key("ctrl-k"), None);
    }

    #[test]
    fn recording_rules() {
        assert_eq!(reject_reason("cmd-q"), Some("shortcuts.err_reserved"));
        assert_eq!(reject_reason("k"), Some("shortcuts.err_needs_mod"));
        assert_eq!(reject_reason("shift-k"), Some("shortcuts.err_needs_mod"));
        assert_eq!(reject_reason("f5"), None);
        assert_eq!(reject_reason("ctrl-alt-p"), None);
        assert!(is_text_chord("cmd-left") && is_text_chord("cmd-enter") && !is_text_chord("cmd-k") && !is_text_chord("alt-cmd-c"));
    }
}
