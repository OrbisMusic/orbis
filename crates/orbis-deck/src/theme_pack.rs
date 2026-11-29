use crate::layout_v2::{BlockContent, LayoutTree};
pub use crate::theme_palette::SemanticColors;
use crate::theme_tokens::ShaderMode;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Theme appearance behavior (`dark`, `light`, or `adaptive` switching with OS/user mode).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    Adaptive,
}

/// Either a single semantic token map or an adaptive `{ light, dark }` pair.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
#[allow(clippy::large_enum_variant)]
pub enum ThemePalette {
    Pair {
        light: SemanticColors,
        dark: SemanticColors,
    },
    Single(SemanticColors),
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self::Single(SemanticColors::default_dark())
    }
}

impl ThemePalette {
    /// Selects the resolved palette for `mode` and `is_light`.
    pub fn resolve(&self, mode: ThemeMode, is_light: bool) -> SemanticColors {
        match self {
            Self::Single(colors) => colors.clone(),
            Self::Pair { light, dark } => match mode {
                ThemeMode::Light => light.clone(),
                ThemeMode::Dark => dark.clone(),
                ThemeMode::Adaptive => {
                    if is_light {
                        light.clone()
                    } else {
                        dark.clone()
                    }
                }
            },
        }
    }
}

/// Theme font family and base body text size specification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeTypography {
    pub ui_font: Option<String>,
    pub mono_font: Option<String>,
    pub base_size: f32,
}

impl Default for ThemeTypography {
    fn default() -> Self {
        Self {
            ui_font: None,
            mono_font: None,
            base_size: 13.0,
        }
    }
}

/// Surface geometry, blur, and shader parameters shared across native views and mods.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeChrome {
    pub corner_radius: f32,
    pub border_width: f32,
    pub vibrancy_opacity: f32,
    pub window_blur: bool,
    pub shader_mode: ShaderMode,
    pub shader_params: Value,
}

impl Default for ThemeChrome {
    fn default() -> Self {
        Self {
            corner_radius: 12.0,
            border_width: 1.0,
            vibrancy_opacity: 0.82,
            window_blur: true,
            shader_mode: ShaderMode::None,
            shader_params: Value::Object(Default::default()),
        }
    }
}

/// Theme layout reference — either a layout slug in `layouts/` or an embedded tree.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ThemeLayoutRef {
    Named(String),
    Inline(Box<LayoutTree>),
}

impl Default for ThemeLayoutRef {
    fn default() -> Self {
        Self::Named("studio-reference".into())
    }
}

/// Optional `Cmd+Shift+M` Mini Player replacement mod and window size.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MiniPlayerOverride {
    #[serde(rename = "mod")]
    pub mod_name: String,
    #[serde(default = "empty_obj")]
    pub props: Value,
    #[serde(default)]
    pub size: Option<[f32; 2]>,
}

/// Theme-level mod enable/disable directives, slot overrides, and per-mod configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeModsSpec {
    pub enable: Vec<String>,
    pub disable: Vec<String>,
    pub slot_overrides: BTreeMap<String, BlockContent>,
    pub config: BTreeMap<String, Value>,
}

/// Desktop-widget preferences a theme can suggest (`"widgets": { "skin": "analog" }`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThemeWidgets {
    pub skin: Option<String>,
}

/// Complete theme bundle loaded from `themes/<name>.json`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ThemePack {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub preview: Option<String>,
    pub mode: ThemeMode,
    pub takeover: bool,
    pub palette: ThemePalette,
    pub typography: ThemeTypography,
    pub chrome: ThemeChrome,
    pub layout: ThemeLayoutRef,
    pub mini_player: Option<MiniPlayerOverride>,
    pub widgets: ThemeWidgets,
    pub mods: ThemeModsSpec,
}

impl Default for ThemePack {
    fn default() -> Self {
        Self::studio_reference()
    }
}

impl ThemePack {
    /// Built-in safe `studio-reference` theme fallback.
    pub fn studio_reference() -> Self {
        Self {
            id: "studio-reference".into(),
            name: "Default".into(),
            author: "Orbis".into(),
            version: "1.0.0".into(),
            preview: None,
            mode: ThemeMode::Adaptive,
            takeover: false,
            palette: ThemePalette::Pair {
                light: SemanticColors::default_light(),
                dark: SemanticColors::default_dark(),
            },
            typography: ThemeTypography::default(),
            chrome: ThemeChrome::default(),
            layout: ThemeLayoutRef::Named("studio-reference".into()),
            mini_player: None,
            widgets: ThemeWidgets::default(),
            mods: ThemeModsSpec::default(),
        }
    }

    /// Validates slugs and numeric ranges on this theme pack.
    ///
    /// # Errors
    /// Returns an error if identifiers/slugs are invalid or numeric chrome/typography values are invalid.
    pub fn validate(&mut self, fallback_slug: Option<&str>) -> Result<()> {
        crate::theme_pack_de::validate_theme_pack(self, fallback_slug)
    }
}

fn empty_obj() -> Value {
    Value::Object(Default::default())
}
