use crate::config_home::valid_slug;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

/// Shell placement zone for a mod.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModPlace {
    Left,
    Right,
    Top,
    Bottom,
    Floating,
    Overlay,
    #[default]
    None,
}

/// Overlay presentation mode for overlay-capable mods.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OverlayKind {
    Dialog,
    Popover,
    Toast,
}

/// Overlay geometry and presentation metadata declared in `mod.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OverlaySpec {
    pub kind: OverlayKind,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
}

/// Command palette entry exposed by a mod for `Cmd+K`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PaletteEntry {
    pub title: String,
    pub command: String,
    pub args: Value,
}

/// Filesystem access scope requested by a mod.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FsAccess {
    AppHome,
    ReadOnly,
    ReadWrite,
}

/// Declared runtime capabilities for a mod (`net`, `fs`, `exec`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CapabilitySpec {
    pub net: Vec<String>,
    pub fs: Option<FsAccess>,
    pub exec: Vec<String>,
}

impl CapabilitySpec {
    /// Returns `true` when the mod requests no network, filesystem, or exec capabilities.
    pub fn is_empty(&self) -> bool {
        self.net.is_empty() && self.fs.is_none() && self.exec.is_empty()
    }
}

/// Parsed `mods/<name>/mod.json` manifest.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ModManifest {
    pub name: String,
    pub title: String,
    pub version: String,
    pub description: String,
    pub place: ModPlace,
    pub size: Option<f32>,
    pub focusable: bool,
    pub overlay: Option<OverlaySpec>,
    pub palette: Vec<PaletteEntry>,
    pub capabilities: CapabilitySpec,
}

#[derive(Serialize)]
struct CanonicalCapabilities<'a> {
    net: Vec<&'a str>,
    fs: Option<FsAccess>,
    exec: Vec<&'a str>,
}

impl ModManifest {
    /// Computes a deterministic BLAKE3 hex digest over canonicalized capability declarations.
    pub fn capability_digest(&self) -> String {
        let mut net: Vec<&str> = self.capabilities.net.iter().map(String::as_str).collect();
        net.sort_unstable();
        net.dedup();

        let mut exec: Vec<&str> = self.capabilities.exec.iter().map(String::as_str).collect();
        exec.sort_unstable();
        exec.dedup();

        let canonical = CanonicalCapabilities {
            net,
            fs: self.capabilities.fs,
            exec,
        };
        let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
        blake3::hash(&bytes).to_hex().to_string()
    }
}

/// Loads and validates `mod.json` from `mod_dir`.
///
/// # Errors
/// Returns an error if `mod.json` cannot be read/parsed, if `name` is not a valid slug,
/// or if numeric dimensions are non-finite or non-positive.
pub fn load_mod_manifest(mod_dir: &Path) -> Result<ModManifest> {
    let manifest_path = mod_dir.join("mod.json");
    let bytes = fs::read(&manifest_path)
        .with_context(|| format!("read mod manifest {}", manifest_path.display()))?;
    let manifest: ModManifest = serde_json::from_slice(&bytes)
        .with_context(|| format!("parse mod manifest {}", manifest_path.display()))?;

    if !valid_slug(&manifest.name) {
        bail!("invalid mod manifest name {:?}", manifest.name);
    }
    if let Some(size) = manifest.size
        && (!size.is_finite() || size <= 0.0)
    {
        bail!("invalid mod size {size} in {}", manifest_path.display());
    }
    if let Some(ref overlay) = manifest.overlay {
        for dim in [overlay.width, overlay.height].into_iter().flatten() {
            if !dim.is_finite() || dim <= 0.0 {
                bail!(
                    "invalid overlay dimension {dim} in {}",
                    manifest_path.display()
                );
            }
        }
    }
    Ok(manifest)
}
