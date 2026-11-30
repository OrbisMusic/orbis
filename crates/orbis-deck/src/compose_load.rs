use crate::config_home::{OrbisHome, valid_slug};
use crate::layout_v2::{BlockContent, LayoutTree, studio_reference_layout_v2};
use crate::layout_v2_ops::MAX_LAYOUT_BYTES;
use crate::mod_manifest::{ModManifest, ModPlace, OverlayKind};
use crate::settings_file::UserSettings;
use crate::theme_pack::{MiniPlayerOverride, ThemeLayoutRef, ThemePack};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;

pub(crate) fn load_active_theme(home: &OrbisHome, slug: &str) -> Result<(ThemePack, Vec<u8>)> {
    if !valid_slug(slug) {
        anyhow::bail!("invalid theme slug {slug:?}");
    }
    let path = home.paths().themes.join(format!("{slug}.json"));
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(err) if err.kind() == ErrorKind::NotFound && slug == "studio-reference" => {
            let builtin = ThemePack::studio_reference();
            let raw = serde_json::to_vec(&builtin).unwrap_or_default();
            return Ok((builtin, raw));
        }
        Err(err) => {
            return Err(err).with_context(|| format!("read theme {}", path.display()));
        }
    };
    let mut pack: ThemePack = serde_json::from_slice(&bytes)
        .with_context(|| format!("parse theme {}", path.display()))?;
    pack.validate(Some(slug))?;
    Ok((pack, bytes))
}

pub(crate) fn load_active_layout(
    home: &OrbisHome,
    theme: &ThemePack,
    theme_bytes: &[u8],
) -> std::result::Result<(LayoutTree, String, String), (String, anyhow::Error)> {
    match &theme.layout {
        ThemeLayoutRef::Inline(inline) => {
            let mut tree = (**inline).clone();
            if tree.id.is_empty() {
                tree.id = theme.id.clone();
            }
            if tree.name.is_empty() {
                tree.name = theme.name.clone();
            }
            tree.validate_and_normalize()
                .map_err(|e| (theme.id.clone(), e))?;
            let hash = blake3::hash(theme_bytes).to_hex().to_string();
            Ok((tree, theme.id.clone(), hash))
        }
        ThemeLayoutRef::Named(slug) => load_named_layout(home, slug),
    }
}

fn load_named_layout(
    home: &OrbisHome,
    slug: &str,
) -> std::result::Result<(LayoutTree, String, String), (String, anyhow::Error)> {
    let path = home.paths().layouts.join(format!("{slug}.json"));
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(err) if err.kind() == ErrorKind::NotFound && slug == "studio-reference" => {
            let builtin = studio_reference_layout_v2();
            let raw = serde_json::to_vec(&builtin).unwrap_or_default();
            let hash = blake3::hash(&raw).to_hex().to_string();
            return Ok((builtin, slug.to_string(), hash));
        }
        Err(err) => {
            return Err((
                slug.to_string(),
                anyhow::Error::new(err).context(format!("read layout {}", path.display())),
            ));
        }
    };
    if bytes.len() > MAX_LAYOUT_BYTES {
        return Err((
            slug.to_string(),
            anyhow::anyhow!("layout {} exceeds {MAX_LAYOUT_BYTES} bytes", path.display()),
        ));
    }
    let mut tree: LayoutTree = serde_json::from_slice(&bytes)
        .with_context(|| format!("parse layout {}", path.display()))
        .map_err(|e| (slug.to_string(), e))?;
    if tree.id.is_empty() {
        tree.id = slug.to_string();
    }
    if tree.name.is_empty() {
        tree.name = slug.to_string();
    }
    tree.validate_and_normalize()
        .map_err(|e| (slug.to_string(), e))?;
    let hash = blake3::hash(&bytes).to_hex().to_string();
    Ok((tree, slug.to_string(), hash))
}

pub(crate) fn resolve_enabled_mods(theme: &ThemePack, settings: &UserSettings) -> Vec<String> {
    let user_disable: BTreeSet<&str> = settings.mods.disable.iter().map(String::as_str).collect();
    let user_enable: BTreeSet<&str> = settings.mods.enable.iter().map(String::as_str).collect();
    let theme_disable: BTreeSet<&str> = theme.mods.disable.iter().map(String::as_str).collect();

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for name in theme.mods.enable.iter().chain(&settings.mods.enable) {
        let key = name.as_str();
        if user_disable.contains(key) || (!user_enable.contains(key) && theme_disable.contains(key))
        {
            continue;
        }
        if seen.insert(name.clone()) {
            out.push(name.clone());
        }
    }
    out
}

pub(crate) fn resolve_mini_player(
    theme: &ThemePack,
    layout: &LayoutTree,
    user_disabled: &BTreeSet<&str>,
) -> Option<MiniPlayerOverride> {
    let candidate = theme
        .mini_player
        .clone()
        .or_else(|| {
            layout.mini_player_mod.as_ref().map(|m| MiniPlayerOverride {
                mod_name: m.clone(),
                props: serde_json::json!({}),
                size: layout.mini_player_size,
            })
        })
        .or_else(|| match theme.mods.slot_overrides.get("mini_player") {
            Some(BlockContent::Mod { mod_name, props }) => Some(MiniPlayerOverride {
                mod_name: mod_name.clone(),
                props: props.clone(),
                size: layout.mini_player_size,
            }),
            _ => None,
        });
    candidate.filter(|mp| !user_disabled.contains(mp.mod_name.as_str()))
}

pub(crate) fn resolve_auto_docked(
    enabled_mods: &[String],
    mounted_in_layout: &BTreeSet<String>,
    installed_mods: &BTreeMap<String, ModManifest>,
) -> Vec<(ModPlace, String)> {
    let mut docked = Vec::new();
    for name in enabled_mods {
        if mounted_in_layout.contains(name) {
            continue;
        }
        let Some(manifest) = installed_mods.get(name) else {
            continue;
        };
        if matches!(
            manifest.place,
            ModPlace::Left
                | ModPlace::Right
                | ModPlace::Top
                | ModPlace::Bottom
                | ModPlace::Floating
        ) {
            docked.push((manifest.place, name.clone()));
        }
    }
    docked
}

pub(crate) fn resolve_toast_mod(
    theme: &ThemePack,
    layout: &LayoutTree,
    enabled_mods: &[String],
    user_disabled: &BTreeSet<&str>,
    installed_mods: &BTreeMap<String, ModManifest>,
) -> Option<String> {
    if let Some(ref toast) = layout.toast_mod
        && !user_disabled.contains(toast.as_str())
    {
        return Some(toast.clone());
    }
    if theme.takeover {
        return None;
    }
    enabled_mods.iter().find_map(|name| {
        installed_mods
            .get(name)
            .and_then(|m| m.overlay.as_ref())
            .filter(|o| o.kind == OverlayKind::Toast)
            .map(|_| name.clone())
    })
}
