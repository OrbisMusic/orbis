use crate::config_home::{OrbisHome, valid_slug, write_atomic};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path};

mod rescue;
use rescue::{rescue_edited_mods, rescue_single_asset};

/// Embedded shipped asset targeting a relative path under `~/.config/orbis-music/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShippedAsset {
    pub rel_path: &'static str,
    pub bytes: &'static [u8],
}

/// Summary of files updated or rescued during [`sync_shipped_workspace`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub updated: Vec<String>,
    pub rescued: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetKind<'a> {
    Mod(&'a str),
    Layout(&'a str),
    Theme(&'a str),
    Other,
}

/// Syncs shipped assets into `home`, silently updating unmodified files and rescuing user edits.
///
/// # Errors
/// Returns an error if an asset uses an unsafe path or if filesystem I/O fails.
pub fn sync_shipped_workspace(home: &OrbisHome, assets: &[ShippedAsset]) -> Result<SyncReport> {
    let mut installed = load_installed_map(&home.paths().installed);
    let initial = installed.clone();
    let mut report = SyncReport::default();

    let mut validated = Vec::with_capacity(assets.len());
    for asset in assets {
        if asset.rel_path == "AGENTS.local.md" {
            continue;
        }
        if !is_safe_rel_path(asset.rel_path) {
            bail!("unsafe shipped asset path: {}", asset.rel_path);
        }
        validated.push((
            *asset,
            classify_asset(asset.rel_path),
            blake3_hex(asset.bytes),
        ));
    }

    rescue_edited_mods(home, &validated, &installed, &mut report)?;

    for (asset, kind, new_hash) in &validated {
        let disk_path = home.paths().root.join(asset.rel_path);
        let disk_hash = match fs::read(&disk_path) {
            Ok(bytes) => Some(blake3_hex(&bytes)),
            Err(err) if err.kind() == ErrorKind::NotFound => None,
            Err(err) => {
                return Err(err).with_context(|| format!("read {}", disk_path.display()));
            }
        };

        if let Some(ref current_hash) = disk_hash {
            if current_hash == new_hash {
                installed.insert(asset.rel_path.to_string(), new_hash.clone());
                continue;
            }
            let recorded = installed.get(asset.rel_path).map(String::as_str);
            if recorded != Some(current_hash.as_str()) {
                let rescued = rescue_single_asset(home, asset.rel_path, *kind, &disk_path)?;
                report.rescued.push(rescued);
            }
        }

        write_atomic(&disk_path, asset.bytes)?;
        installed.insert(asset.rel_path.to_string(), new_hash.clone());
        report.updated.push(asset.rel_path.to_string());
    }

    if installed != initial || !home.paths().installed.exists() {
        let json = serde_json::to_vec_pretty(&installed).context("serialize installed.json")?;
        write_atomic(&home.paths().installed, &json)?;
    }
    Ok(report)
}

fn classify_asset(rel_path: &str) -> AssetKind<'_> {
    let mut parts = rel_path.split('/');
    let (Some(first), Some(second)) = (parts.next(), parts.next()) else {
        return AssetKind::Other;
    };
    match (first, parts.next()) {
        ("mods", Some(_)) if valid_slug(second) => AssetKind::Mod(second),
        ("layouts", None) => second
            .strip_suffix(".json")
            .filter(|name| valid_slug(name))
            .map_or(AssetKind::Other, AssetKind::Layout),
        ("themes", None) => second
            .strip_suffix(".json")
            .filter(|name| valid_slug(name))
            .map_or(AssetKind::Other, AssetKind::Theme),
        _ => AssetKind::Other,
    }
}

fn is_safe_rel_path(rel_path: &str) -> bool {
    !rel_path.is_empty()
        && !rel_path.contains('\0')
        && !rel_path.contains('\\')
        && !Path::new(rel_path).is_absolute()
        && Path::new(rel_path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn load_installed_map(path: &Path) -> BTreeMap<String, String> {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn blake3_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}
