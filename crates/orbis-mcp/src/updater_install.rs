use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_INSTALL_PATH: &str = "/Applications/Orbis Music.app";

/// The running `.app` bundle if we are inside one, else the default `/Applications` location.
pub(crate) fn install_target() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_INSTALL_PATH))
}

/// Returns `(message, installed)`. `Ok((_, false))` means the archive/folder was opened for the user and must be kept.
pub(crate) fn install_macos_archive(archive: &Path, work_dir: &Path, ver: &str, dst: &Path) -> Result<(String, bool), String> {
    let lower = archive.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".zip") {
        let extract = work_dir.join("extracted");
        if !Command::new("ditto").args(["-x", "-k"]).arg(archive).arg(&extract).status().is_ok_and(|s| s.success()) {
            let _ = Command::new("open").arg(archive).status();
            return Ok((format!("Downloaded update v{ver} (opened archive)"), false));
        }
        // Depth 1: zips may wrap the bundle in a folder.
        if let Some(app_src) = find_app_bundle(&extract, 1) {
            return replace_and_launch_app(&app_src, dst, ver);
        }
        let _ = Command::new("open").arg(&extract).status();
        return Ok((format!("Extracted update v{ver}"), false));
    }
    if lower.ends_with(".dmg") {
        let mnt = work_dir.join("mnt");
        if Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-mountpoint"]).arg(&mnt).arg(archive).status().is_ok_and(|s| s.success()) {
            let res = if let Some(app_src) = find_app_bundle(&mnt, 0) {
                replace_and_launch_app(&app_src, dst, ver)
            } else {
                let _ = Command::new("open").arg(&mnt).status();
                return Ok((format!("Mounted Orbis Music v{ver} installer"), false));
            };
            let _ = Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mnt).status();
            return res;
        }
    }
    let _ = Command::new("open").arg(archive).status();
    Ok((format!("Downloaded update v{ver}"), false))
}

/// Finds the Orbis bundle in `dir` (descending `depth` extra levels), never following symlinks
/// (a DMG's `Applications` link would otherwise lead into the real /Applications).
pub(crate) fn find_app_bundle(dir: &Path, depth: u8) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let p = entry.path();
        if name.ends_with(".app") {
            if is_orbis_bundle(&p) {
                return Some(p);
            }
        } else if depth > 0
            && let Some(nested) = find_app_bundle(&p, depth - 1)
        {
            return Some(nested);
        }
    }
    None
}

fn is_orbis_bundle(app: &Path) -> bool {
    // shortcut: text-plist grep only (binary plists fall back to the name check); fine while we build the bundle ourselves.
    app.file_name().is_some_and(|n| n == "Orbis Music.app")
        || std::fs::read_to_string(app.join("Contents/Info.plist")).is_ok_and(|s| s.contains("<string>app.orbis.music</string>"))
}

fn replace_and_launch_app(app_src: &Path, dst: &Path, ver: &str) -> Result<(String, bool), String> {
    swap_app_dir_atomic(app_src, dst)
        .map_err(|e| format!("Could not install v{ver} into {} ({e}; permission needed?) — opened release page", dst.display()))?;
    // `-n`: the old instance is still running until the UI quits.
    let _ = Command::new("open").args(["-n"]).arg(dst).status();
    Ok((format!("Installed Orbis Music v{ver} into {}", dst.display()), true))
}

/// Atomically swap `app_src` into `dst`; restores backup on failure.
pub fn swap_app_dir_atomic(app_src: &Path, dst: &Path) -> Result<(), String> {
    let parent = dst.parent().ok_or_else(|| "invalid install target".to_string())?;
    let name = dst.file_name().and_then(|s| s.to_str()).ok_or_else(|| "invalid bundle name".to_string())?;
    let staging = parent.join(format!(".{name}.staging-{}", std::process::id()));
    let backup = parent.join(format!(".{name}.backup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    if !Command::new("ditto").arg(app_src).arg(&staging).status().is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("failed to stage new app bundle".into());
    }
    let had_old = dst.exists();
    if had_old && std::fs::rename(dst, &backup).is_err() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err("cannot replace existing app bundle".into());
    }
    if let Err(e) = std::fs::rename(&staging, dst) {
        if had_old {
            let _ = std::fs::rename(&backup, dst);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("swap failed: {e}"));
    }
    if had_old {
        let _ = std::fs::remove_dir_all(&backup);
    }
    Ok(())
}
