#![allow(clippy::unwrap_used)]

use super::*;
use orbis_deck::normalize_chord;
use std::collections::BTreeMap;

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
    assert_eq!(CATALOG.iter().filter(|s| s.group == Group::Playlists).count(), PLAYLIST_SLOTS);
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
