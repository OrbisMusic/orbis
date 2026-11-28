use super::{AssetKind, ShippedAsset, SyncReport, blake3_hex};
use crate::config_home::OrbisHome;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub(super) fn rescue_edited_mods(
    home: &OrbisHome,
    items: &[(ShippedAsset, AssetKind<'_>, String)],
    installed: &BTreeMap<String, String>,
    report: &mut SyncReport,
) -> Result<()> {
    let mut dirty_mods = BTreeSet::new();
    for (asset, kind, new_hash) in items {
        let AssetKind::Mod(name) = kind else {
            continue;
        };
        let Ok(bytes) = fs::read(home.paths().root.join(asset.rel_path)) else {
            continue;
        };
        let current_hash = blake3_hex(&bytes);
        if current_hash != *new_hash
            && installed.get(asset.rel_path).map(String::as_str) != Some(current_hash.as_str())
        {
            dirty_mods.insert(*name);
        }
    }

    for name in dirty_mods {
        let src = home.paths().mods.join(name);
        if !src.exists() {
            continue;
        }
        let clone = unique_edited_slug(name, |c| home.paths().mods.join(c).exists());
        let dst = home.paths().mods.join(&clone);
        fs::rename(&src, &dst)
            .with_context(|| format!("rescue mod {} -> {}", src.display(), dst.display()))?;
        report.rescued.push(format!("mods/{clone}"));
    }
    Ok(())
}

pub(super) fn rescue_single_asset(
    home: &OrbisHome,
    rel_path: &str,
    kind: AssetKind<'_>,
    disk_path: &Path,
) -> Result<String> {
    match kind {
        AssetKind::Layout(name) => {
            let (clone, rescued_rel) =
                rescue_json_in(&home.paths().layouts, "layouts", name, disk_path)?;
            let state_src = home.paths().layout_state.join(format!("{name}.json"));
            if state_src.is_file() {
                let state_dst = home.paths().layout_state.join(format!("{clone}.json"));
                fs::copy(&state_src, &state_dst).with_context(|| {
                    format!(
                        "copy layout state {} -> {}",
                        state_src.display(),
                        state_dst.display()
                    )
                })?;
            }
            Ok(rescued_rel)
        }
        AssetKind::Theme(name) => {
            let (_, rescued_rel) = rescue_json_in(&home.paths().themes, "themes", name, disk_path)?;
            Ok(rescued_rel)
        }
        AssetKind::Mod(_) | AssetKind::Other => {
            rescue_generic_file(&home.paths().root, rel_path, disk_path)
        }
    }
}

fn rescue_json_in(
    dir: &Path,
    folder: &str,
    name: &str,
    disk_path: &Path,
) -> Result<(String, String)> {
    let clone = unique_edited_slug(name, |c| dir.join(format!("{c}.json")).exists());
    let dst = dir.join(format!("{clone}.json"));
    fs::rename(disk_path, &dst).with_context(|| {
        format!(
            "rescue {folder} {} -> {}",
            disk_path.display(),
            dst.display()
        )
    })?;
    let rel = format!("{folder}/{clone}.json");
    Ok((clone, rel))
}

fn rescue_generic_file(root: &Path, rel_path: &str, disk_path: &Path) -> Result<String> {
    let rel = Path::new(rel_path);
    let parent_rel = rel.parent().unwrap_or_else(|| Path::new(""));
    let stem = rel.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = rel.extension().and_then(|e| e.to_str());
    let clone = unique_edited_slug(stem, |c| {
        let name = ext.map_or_else(|| c.to_string(), |e| format!("{c}.{e}"));
        root.join(parent_rel).join(name).exists()
    });
    let file_name = match ext {
        Some(e) => format!("{clone}.{e}"),
        None => clone,
    };
    let dst_rel = if parent_rel.as_os_str().is_empty() {
        file_name
    } else {
        format!("{}/{file_name}", parent_rel.to_string_lossy())
    };
    let dst = root.join(&dst_rel);
    fs::rename(disk_path, &dst)
        .with_context(|| format!("rescue file {} -> {}", disk_path.display(), dst.display()))?;
    Ok(dst_rel)
}

fn unique_edited_slug(base: &str, exists: impl Fn(&str) -> bool) -> String {
    let first = format!("{base}-edited");
    if !exists(&first) {
        return first;
    }
    let mut idx = 2u64;
    loop {
        let candidate = format!("{base}-edited-{idx}");
        if !exists(&candidate) {
            return candidate;
        }
        idx += 1;
    }
}
