use crate::config_home::{OrbisHome, valid_slug};
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;

/// Keybinding evaluation scope ordered from narrowest (`Mod`) to broadest (`Global`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyScope {
    Global,
    Theme(String),
    Mod(String),
    Player,
}

impl KeyScope {
    fn parse_label(raw: &str) -> Result<Self> {
        match raw {
            "global" => Ok(Self::Global),
            "player" => Ok(Self::Player),
            _ if raw.starts_with("theme:") => parse_slug_scope(&raw[6..], "theme", Self::Theme),
            _ if raw.starts_with("mod:") => parse_slug_scope(&raw[4..], "mod", Self::Mod),
            _ => bail!("unknown key scope {raw:?}"),
        }
    }

    fn as_label(&self) -> String {
        match self {
            Self::Global => "global".into(),
            Self::Player => "player".into(),
            Self::Theme(name) => format!("theme:{name}"),
            Self::Mod(name) => format!("mod:{name}"),
        }
    }
}

fn parse_slug_scope(name: &str, kind: &str, ctor: fn(String) -> KeyScope) -> Result<KeyScope> {
    if !valid_slug(name) {
        bail!("invalid {kind} slug {name:?} in keys.json scope");
    }
    Ok(ctor(name.to_string()))
}

/// Command invocation bound to a normalized key chord.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KeyBindingAction {
    pub command: String,
    #[serde(default = "empty_args_object")]
    pub args: Value,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawBindingEntry {
    Command(String),
    Full {
        command: String,
        #[serde(default = "empty_args_object")]
        args: Value,
    },
}

/// Scoped keymap loaded from `~/.config/orbis-music/keys.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeymapConfig {
    bindings: BTreeMap<KeyScope, BTreeMap<String, KeyBindingAction>>,
}

impl KeymapConfig {
    /// Creates an empty keymap configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces a binding inside `scope` using a normalized key chord.
    pub fn bind(&mut self, scope: KeyScope, chord: &str, action: KeyBindingAction) {
        if let Some(norm) = normalize_chord(chord) {
            self.bindings.entry(scope).or_default().insert(norm, action);
        }
    }

    /// Returns normalized chord bindings for `scope`, if present.
    pub fn scope_bindings(&self, scope: &KeyScope) -> Option<&BTreeMap<String, KeyBindingAction>> {
        self.bindings.get(scope)
    }
}

impl Serialize for KeymapConfig {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let out: BTreeMap<String, &BTreeMap<String, KeyBindingAction>> =
            self.bindings.iter().map(|(scope, map)| (scope.as_label(), map)).collect();
        out.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for KeymapConfig {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = BTreeMap::<String, BTreeMap<String, RawBindingEntry>>::deserialize(deserializer)?;
        let mut bindings: BTreeMap<KeyScope, BTreeMap<String, KeyBindingAction>> = BTreeMap::new();
        for (scope_str, entries) in raw {
            let scope = KeyScope::parse_label(&scope_str).map_err(serde::de::Error::custom)?;
            let map = bindings.entry(scope).or_default();
            for (chord, entry) in entries {
                let norm = normalize_chord(&chord)
                    .ok_or_else(|| serde::de::Error::custom(format!("invalid chord {chord:?}")))?;
                let action = parse_binding_entry(&chord, entry).map_err(serde::de::Error::custom)?;
                map.insert(norm, action);
            }
        }
        Ok(Self { bindings })
    }
}

fn parse_binding_entry(chord: &str, entry: RawBindingEntry) -> Result<KeyBindingAction> {
    let action = match entry {
        RawBindingEntry::Command(command) => KeyBindingAction { command, args: empty_args_object() },
        RawBindingEntry::Full { command, args } => {
            if !args.is_object() {
                bail!("binding args for {chord:?} must be a JSON object");
            }
            KeyBindingAction { command, args }
        }
    };
    if action.command.trim().is_empty() {
        bail!("empty command for key chord {chord:?}");
    }
    Ok(action)
}

/// Normalizes a chord into canonical `ctrl-alt-shift-cmd-<key>` order (lowercase).
pub fn normalize_chord(chord: &str) -> Option<String> {
    let trimmed = chord.trim();
    let parts = split_chord_parts(trimmed)?;
    let (key_raw, mods_raw) = parts.split_last()?;
    let key = normalize_key_token(key_raw)?;

    let (mut ctrl, mut alt, mut shift, mut cmd) = (false, false, false, false);
    for m in mods_raw {
        match m.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "opt" | "option" => alt = true,
            "shift" => shift = true,
            "cmd" | "command" | "meta" | "super" | "platform" => cmd = true,
            _ => return None,
        }
    }

    let mut out: Vec<&str> = Vec::with_capacity(5);
    for (present, label) in [(ctrl, "ctrl"), (alt, "alt"), (shift, "shift"), (cmd, "cmd")] {
        if present { out.push(label); }
    }
    out.push(&key);
    Some(out.join("-"))
}

fn split_chord_parts(raw: &str) -> Option<Vec<&str>> {
    if raw.is_empty() {
        return None;
    }
    if raw == "-" || raw == "+" {
        return Some(vec![raw]);
    }
    for (suffix, key_tok) in [("--", "-"), ("+-", "-"), ("-+", "+"), ("++", "+")] {
        if let Some(prefix) = raw.strip_suffix(suffix) {
            if prefix.is_empty() { return None; }
            let mut v: Vec<&str> = prefix.split(['-', '+']).collect();
            v.push(key_tok);
            return Some(v);
        }
    }
    Some(raw.split(['-', '+']).collect())
}

fn normalize_key_token(raw: &str) -> Option<String> {
    let k = if raw == " " { "space".to_string() } else { raw.trim().to_ascii_lowercase() };
    (!k.is_empty()).then(|| match k.as_str() {
        "esc" => "escape".into(),
        "return" => "enter".into(),
        _ => k,
    })
}

/// Returns `true` if `chord` matches either un-rebindable safe-reset escape hatch
/// (`cmd-shift-r` or `ctrl-alt-shift-escape`).
pub fn is_escape_hatch(chord: &str) -> bool {
    matches!(normalize_chord(chord).as_deref(), Some("shift-cmd-r" | "ctrl-alt-shift-escape"))
}

/// Resolves a chord with precedence: un-rebindable escape hatches > `mod:<name>` > `theme:<name>` > `player` > `global`.
pub fn resolve_key_action(
    cfg: &KeymapConfig,
    chord: &str,
    active_theme: &str,
    focused_mod: Option<&str>,
    in_player: bool,
) -> Option<KeyBindingAction> {
    if is_escape_hatch(chord) {
        return Some(KeyBindingAction { command: "app.reset".into(), args: empty_args_object() });
    }
    let norm = normalize_chord(chord)?;
    let candidates = [
        focused_mod.map(|m| KeyScope::Mod(m.to_string())),
        (!active_theme.is_empty()).then(|| KeyScope::Theme(active_theme.to_string())),
        in_player.then_some(KeyScope::Player),
        Some(KeyScope::Global),
    ];
    candidates
        .into_iter()
        .flatten()
        .find_map(|scope| cfg.bindings.get(&scope).and_then(|map| map.get(&norm)))
        .cloned()
}

/// Loads `keys.json`, clearing `keys.error` on success or preserving `prev` and writing `keys.error`.
pub fn load_keymap_or_last_good(home: &OrbisHome, prev: &KeymapConfig) -> KeymapConfig {
    let bytes = match fs::read(&home.paths().keys) {
        Ok(b) => b,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            home.clear_error_file("keys");
            return prev.clone();
        }
        Err(err) => {
            home.write_error_file("keys", &format!("failed to read keys.json: {err}"));
            return prev.clone();
        }
    };
    match serde_json::from_slice::<KeymapConfig>(&bytes) {
        Ok(cfg) => { home.clear_error_file("keys"); cfg }
        Err(err) => { home.write_error_file("keys", &format!("invalid keys.json: {err}")); prev.clone() }
    }
}

fn empty_args_object() -> Value {
    Value::Object(Default::default())
}
