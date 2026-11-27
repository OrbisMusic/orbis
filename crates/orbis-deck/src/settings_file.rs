use crate::config_home::{OrbisHome, valid_slug, write_atomic};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;

/// Minimum allowed UI zoom factor.
pub const ZOOM_MIN: f32 = 0.5;
/// Maximum allowed UI zoom factor.
pub const ZOOM_MAX: f32 = 2.5;

/// Preferred color appearance mode stored in `settings.json`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceMode {
    #[default]
    System,
    Dark,
    Light,
}

/// User-level explicit mod enable/disable overrides (`settings.mods`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModOverrides {
    pub enable: Vec<String>,
    pub disable: Vec<String>,
}

/// Recorded user capability grant bound to a mod's canonical capability digest.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapabilityGrant {
    pub digest: String,
    pub granted: bool,
}

/// User UI, shell, appearance, and mod settings persisted in `~/.config/orbis-music/settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UserSettings {
    pub zoom: f32,
    pub appearance: AppearanceMode,
    pub theme: String,
    pub mods: ModOverrides,
    pub ui_font: Option<String>,
    pub mono_font: Option<String>,
    pub colors: BTreeMap<String, String>,
    pub locale: String,
    pub show_menubar_marquee: bool,
    pub capability_grants: BTreeMap<String, CapabilityGrant>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            appearance: AppearanceMode::System,
            theme: "studio-reference".into(),
            mods: ModOverrides::default(),
            ui_font: None,
            mono_font: None,
            colors: BTreeMap::new(),
            locale: "en".into(),
            show_menubar_marquee: true,
            capability_grants: BTreeMap::new(),
        }
    }
}

impl UserSettings {
    /// Returns a normalized copy with `zoom` clamped to `0.5..=2.5` and non-empty `locale`.
    pub fn normalized(mut self) -> Self {
        self.zoom = if self.zoom.is_finite() {
            self.zoom.clamp(ZOOM_MIN, ZOOM_MAX)
        } else {
            1.0
        };
        if self.locale.trim().is_empty() {
            self.locale = "en".into();
        }
        self
    }
}

fn validate_settings(s: &UserSettings) -> Result<()> {
    if !valid_slug(&s.theme) {
        bail!("invalid theme slug {:?}", s.theme);
    }
    for name in s.mods.enable.iter().chain(s.mods.disable.iter()) {
        if !valid_slug(name) {
            bail!("invalid mod slug {:?} in settings.mods", name);
        }
    }
    for name in s.capability_grants.keys() {
        if !valid_slug(name) {
            bail!("invalid mod slug {:?} in capability_grants", name);
        }
    }
    Ok(())
}

/// Loads `settings.json`, clearing `settings.error` on success or returning `prev` and writing
/// `settings.error` when malformed. Missing `settings.json` returns `prev` without erroring.
pub fn load_settings_or_last_good(home: &OrbisHome, prev: &UserSettings) -> UserSettings {
    let path = &home.paths().settings;
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            home.clear_error_file("settings");
            return prev.clone().normalized();
        }
        Err(err) => {
            home.write_error_file("settings", &format!("failed to read settings.json: {err}"));
            return prev.clone();
        }
    };

    let parsed = match serde_json::from_slice::<UserSettings>(&bytes) {
        Ok(s) => s,
        Err(err) => {
            home.write_error_file("settings", &format!("invalid settings.json: {err}"));
            return prev.clone();
        }
    };

    if let Err(err) = validate_settings(&parsed) {
        home.write_error_file("settings", &format!("invalid settings.json: {err}"));
        return prev.clone();
    }

    home.clear_error_file("settings");
    parsed.normalized()
}

/// Atomically writes normalized `UserSettings` to `settings.json` and clears `settings.error`.
///
/// # Errors
/// Returns an error if settings contain invalid slugs or if serialization/atomic write fails.
pub fn save_settings_atomic(home: &OrbisHome, s: &UserSettings) -> Result<()> {
    validate_settings(s)?;
    let clean = s.clone().normalized();
    let json = serde_json::to_vec_pretty(&clean).context("serialize settings.json")?;
    write_atomic(&home.paths().settings, &json)?;
    home.clear_error_file("settings");
    Ok(())
}

/// Maps legacy Phase 3 `DeckThemeId` or preset identifiers to canonical Phase 4 theme slugs.
pub fn migrate_legacy_theme_id(legacy: &str) -> &'static str {
    let key: String = legacy
        .trim()
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect();

    match key.as_str() {
        "obsidianlavender" | "studioreference" => "studio-reference",
        "warmanalogamber" | "analogvurack" => "analog-vu-rack",
        "graphitestudio" | "compactbar" | "minimalglass" => "minimal-glass",
        "midnightcyan" | "retrorack" | "retro98" => "retro-98",
        _ => "studio-reference",
    }
}
