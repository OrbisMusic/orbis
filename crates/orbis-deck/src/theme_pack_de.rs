use crate::config_home::valid_slug;
use crate::layout_v2::BlockContent;
use crate::theme_pack::{
    MiniPlayerOverride, SemanticColors, ThemeChrome, ThemeLayoutRef, ThemeMode, ThemeModsSpec,
    ThemePack, ThemePalette, ThemeTypography,
};
use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(untagged)]
enum RawPalette {
    Pair {
        light: BTreeMap<String, String>,
        dark: BTreeMap<String, String>,
    },
    Single(BTreeMap<String, String>),
}

#[derive(Deserialize)]
#[serde(default)]
struct RawThemePack {
    id: String,
    name: String,
    author: String,
    version: String,
    preview: Option<String>,
    mode: ThemeMode,
    takeover: bool,
    palette: Option<RawPalette>,
    typography: ThemeTypography,
    chrome: ThemeChrome,
    layout: ThemeLayoutRef,
    mini_player: Option<MiniPlayerOverride>,
    widgets: crate::theme_pack::ThemeWidgets,
    mods: ThemeModsSpec,
}

impl Default for RawThemePack {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            author: String::new(),
            version: "1.0.0".into(),
            preview: None,
            mode: ThemeMode::Dark,
            takeover: false,
            palette: None,
            typography: ThemeTypography::default(),
            chrome: ThemeChrome::default(),
            layout: ThemeLayoutRef::default(),
            mini_player: None,
            widgets: Default::default(),
            mods: ThemeModsSpec::default(),
        }
    }
}

impl<'de> Deserialize<'de> for ThemePack {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = RawThemePack::deserialize(deserializer)?;
        let palette = match raw.palette {
            None => match raw.mode {
                ThemeMode::Light => ThemePalette::Single(SemanticColors::default_light()),
                ThemeMode::Dark => ThemePalette::Single(SemanticColors::default_dark()),
                ThemeMode::Adaptive => ThemePalette::Pair {
                    light: SemanticColors::default_light(),
                    dark: SemanticColors::default_dark(),
                },
            },
            Some(RawPalette::Pair { light, dark }) => ThemePalette::Pair {
                light: SemanticColors::default_light().with_overrides(&light),
                dark: SemanticColors::default_dark().with_overrides(&dark),
            },
            Some(RawPalette::Single(map)) => {
                let base = if raw.mode == ThemeMode::Light {
                    SemanticColors::default_light()
                } else {
                    SemanticColors::default_dark()
                };
                ThemePalette::Single(base.with_overrides(&map))
            }
        };
        Ok(Self {
            id: raw.id,
            name: raw.name,
            author: raw.author,
            version: raw.version,
            preview: raw.preview,
            mode: raw.mode,
            takeover: raw.takeover,
            palette,
            typography: raw.typography,
            chrome: raw.chrome,
            layout: raw.layout,
            mini_player: raw.mini_player,
            widgets: raw.widgets,
            mods: raw.mods,
        })
    }
}

pub(crate) fn validate_theme_pack(pack: &mut ThemePack, fallback_slug: Option<&str>) -> Result<()> {
    if pack.id.is_empty() && pack.name.trim().is_empty() {
        bail!("theme must specify id or name");
    }
    if pack.id.is_empty()
        && let Some(slug) = fallback_slug
    {
        pack.id = slug.to_string();
    }
    if pack.name.trim().is_empty() {
        pack.name = pack.id.clone();
    }
    if !valid_slug(&pack.id) {
        bail!("invalid theme id {:?}", pack.id);
    }
    for slug in pack
        .mods
        .enable
        .iter()
        .chain(&pack.mods.disable)
        .chain(pack.mods.config.keys())
    {
        if !valid_slug(slug) {
            bail!("invalid mod slug {slug:?} in theme.mods");
        }
    }
    for content in pack.mods.slot_overrides.values() {
        if let BlockContent::Mod { mod_name, .. } = content
            && !valid_slug(mod_name)
        {
            bail!("invalid mod slug {mod_name:?} in slot_overrides");
        }
    }
    if let Some(ref mp) = pack.mini_player {
        if !valid_slug(&mp.mod_name) {
            bail!("invalid mini_player mod slug {:?}", mp.mod_name);
        }
        if let Some([w, h]) = mp.size
            && (!w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0)
        {
            bail!("invalid mini_player size [{w}, {h}]");
        }
    }
    match &mut pack.layout {
        ThemeLayoutRef::Named(slug) if !valid_slug(slug) => {
            bail!("invalid layout slug {slug:?} in theme");
        }
        ThemeLayoutRef::Named(_) => {}
        ThemeLayoutRef::Inline(tree) => tree.validate_and_normalize()?,
    }
    if !pack.typography.base_size.is_finite() || pack.typography.base_size <= 0.0 {
        bail!("invalid typography.base_size {}", pack.typography.base_size);
    }
    if !pack.chrome.corner_radius.is_finite()
        || pack.chrome.corner_radius < 0.0
        || !pack.chrome.border_width.is_finite()
        || pack.chrome.border_width < 0.0
        || !pack.chrome.vibrancy_opacity.is_finite()
        || !(0.0..=1.0).contains(&pack.chrome.vibrancy_opacity)
    {
        bail!("invalid theme chrome numeric property");
    }
    Ok(())
}
