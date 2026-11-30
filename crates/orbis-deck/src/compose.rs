use crate::compose_load::{
    load_active_layout, load_active_theme, resolve_auto_docked, resolve_enabled_mods,
    resolve_mini_player, resolve_toast_mod,
};
use crate::config_home::OrbisHome;
use crate::layout_v2::{LayoutTree, load_layout_click_state, studio_reference_layout_v2};
use crate::mod_manifest::{ModManifest, ModPlace};
use crate::settings_file::{AppearanceMode, UserSettings};
use crate::theme_pack::{
    MiniPlayerOverride, SemanticColors, ThemeChrome, ThemeLayoutRef, ThemePack, ThemeTypography,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Fully resolved theme tokens, typography, chrome, takeover flag, and mini-player override.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResolvedTheme {
    pub id: String,
    pub name: String,
    pub colors: SemanticColors,
    pub typography: ThemeTypography,
    pub chrome: ThemeChrome,
    pub takeover: bool,
    pub mini_player: Option<MiniPlayerOverride>,
    #[serde(default)]
    pub widgets_skin: Option<String>,
}

/// Complete composed workspace state produced from settings, active theme, layout, `.state/`, and mods.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ComposedWorkspace {
    pub theme: ResolvedTheme,
    pub layout: LayoutTree,
    pub enabled_mods: Vec<String>,
    pub auto_docked: Vec<(ModPlace, String)>,
    pub active_toast_mod: Option<String>,
    pub active_context_menu_mod: Option<String>,
    pub has_stage_or_settings: bool,
    /// `.state/` slug used for click overrides (`layouts/.state/<slug>.json`).
    #[serde(default)]
    pub layout_state_slug: String,
    /// BLAKE3 hash of the layout source, matched against `LayoutClickState::source_hash`.
    #[serde(default)]
    pub layout_hash: String,
}

impl ComposedWorkspace {
    /// Built-in `studio-reference` workspace used when no user config home is present.
    #[must_use]
    pub fn studio_reference(is_light: bool) -> Self {
        let theme = ThemePack::studio_reference();
        let colors = theme.palette.resolve(theme.mode, is_light);
        let layout = studio_reference_layout_v2();
        let raw = serde_json::to_vec(&layout).unwrap_or_default();
        Self {
            theme: ResolvedTheme {
                id: theme.id,
                name: theme.name,
                colors,
                typography: theme.typography,
                chrome: theme.chrome,
                takeover: false,
                mini_player: None,
                widgets_skin: None,
            },
            has_stage_or_settings: layout.has_stage_or_settings(),
            layout_state_slug: layout.id.clone(),
            layout_hash: blake3::hash(&raw).to_hex().to_string(),
            layout,
            enabled_mods: Vec::new(),
            auto_docked: Vec::new(),
            active_toast_mod: None,
            active_context_menu_mod: None,
        }
    }
}

/// Resolves the active theme, layout, `.state/` click overrides, and mod mounting plan.
///
/// Invalid theme or layout JSON writes `<kind>/<name>.error` and falls back to `prev` (or built-in
/// `studio-reference` when `prev` is `None`). Valid files clear their `.error` file.
pub fn resolve_workspace(
    home: &OrbisHome,
    settings: &UserSettings,
    is_light: bool,
    installed_mods: &BTreeMap<String, ModManifest>,
    prev: Option<&ComposedWorkspace>,
) -> ComposedWorkspace {
    let effective_light = match settings.appearance {
        AppearanceMode::Light => true,
        AppearanceMode::Dark => false,
        AppearanceMode::System => is_light,
    };

    let (theme, theme_bytes) = match load_active_theme(home, &settings.theme) {
        Ok(loaded) => loaded,
        Err(err) => {
            home.write_error_file(&format!("themes/{}", settings.theme), &format!("{err:#}"));
            return fallback_workspace(prev, settings, effective_light);
        }
    };
    home.clear_error_file(&format!("themes/{}", settings.theme));

    let (mut layout, state_slug, layout_hash) = match load_active_layout(home, &theme, &theme_bytes)
    {
        Ok(loaded) => loaded,
        Err((slug, err)) => {
            home.write_error_file(&format!("layouts/{slug}"), &format!("{err:#}"));
            return fallback_workspace(prev, settings, effective_light);
        }
    };
    if let ThemeLayoutRef::Named(ref slug) = theme.layout {
        home.clear_error_file(&format!("layouts/{slug}"));
    }

    let enabled_mods = resolve_enabled_mods(&theme, settings);
    let user_disabled: BTreeSet<&str> = settings.mods.disable.iter().map(String::as_str).collect();

    layout.apply_slot_overrides(&theme.mods.slot_overrides);
    if let Some(clicks) = load_layout_click_state(home, &state_slug) {
        clicks.apply_to_tree(&mut layout, &layout_hash);
    }
    // Slot overrides come from the theme pack, so the merged tree must pass validation again.
    if let Err(err) = layout.validate_and_normalize() {
        home.write_error_file(&format!("layouts/{state_slug}"), &format!("{err:#}"));
        return fallback_workspace(prev, settings, effective_light);
    }

    let mut colors = theme.palette.resolve(theme.mode, effective_light);
    colors.apply_overrides(&settings.colors);

    let mut typography = theme.typography.clone();
    if let Some(ref f) = settings.ui_font {
        typography.ui_font = Some(f.clone());
    }
    if let Some(ref f) = settings.mono_font {
        typography.mono_font = Some(f.clone());
    }

    let mut chrome = theme.chrome.clone();
    if let Some(blur) = layout.window_blur {
        chrome.window_blur = blur;
    }

    let mini_player = resolve_mini_player(&theme, &layout, &user_disabled);
    let widgets_skin = theme.widgets.skin.clone();
    let mounted = layout.mounted_mod_names();
    let auto_docked = if theme.takeover {
        Vec::new()
    } else {
        resolve_auto_docked(&enabled_mods, &mounted, installed_mods)
    };
    let active_toast_mod = resolve_toast_mod(
        &theme,
        &layout,
        &enabled_mods,
        &user_disabled,
        installed_mods,
    );
    let active_context_menu_mod = layout
        .context_menu_mod
        .clone()
        .filter(|m| !user_disabled.contains(m.as_str()));
    let has_stage_or_settings = layout.has_stage_or_settings();

    ComposedWorkspace {
        theme: ResolvedTheme {
            id: theme.id,
            name: theme.name,
            colors,
            typography,
            chrome,
            takeover: theme.takeover,
            mini_player,
            widgets_skin,
        },
        layout,
        enabled_mods,
        auto_docked,
        active_toast_mod,
        active_context_menu_mod,
        has_stage_or_settings,
        layout_state_slug: state_slug,
        layout_hash,
    }
}

fn fallback_workspace(
    prev: Option<&ComposedWorkspace>,
    settings: &UserSettings,
    is_light: bool,
) -> ComposedWorkspace {
    if let Some(p) = prev {
        return p.clone();
    }
    let mut ws = ComposedWorkspace::studio_reference(is_light);
    ws.theme.colors.apply_overrides(&settings.colors);
    ws
}
