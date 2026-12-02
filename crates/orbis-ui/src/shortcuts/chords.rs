use super::{CATALOG, Shortcut};
use orbis_deck::normalize_chord;
use std::collections::BTreeMap;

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
