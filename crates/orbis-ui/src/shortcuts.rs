//! Editable in-app shortcuts: one catalog (id, label, default chord), user overrides in `settings.json`
//! (`shortcuts`), recording from Settings ▸ Shortcuts, and the ⌘-hold hints on the sidebar.
use crate::state::ActiveNav;

mod app_actions;
mod chords;
mod repaint;
#[cfg(test)]
mod tests;

pub use chords::{bindings, cmd_only_key, display, effective, find, glyphs, is_text_chord, reject_reason};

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
pub static CATALOG: [Shortcut; 50] = [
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
    sc("app.tag_inspector", "tags.edit_tags", "cmd-e", App),
    sc("app.new_playlist", "modal.create_playlist_title", "cmd-n", App),
    sc("app.import", "modal.profile_import", "cmd-o", App),
    sc("app.next_layout", "menu.layout_next", "shift-cmd-l", App),
    sc("app.appearance", "menu.bar.toggle_mode", "shift-cmd-a", App),
    sc("app.widgets", "widgets.cmd_edit", "", App),
    sc("app.lens", "menu.lens_radio", "", App),
    sc("app.shortcuts", "modal.shortcuts_title", "cmd-/", App),
];
