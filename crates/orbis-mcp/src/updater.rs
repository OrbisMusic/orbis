use crate::ai_http::ensure_tls_provider;
use orbis_types::{APP_VERSION, is_newer_version, parse_latest_version_from_changelog};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const GITHUB_LATEST_RELEASE_API: &str = "https://api.github.com/repos/vunamhung/orbis-music/releases/latest";
const RAW_CHANGELOG_URL: &str = "https://raw.githubusercontent.com/vunamhung/orbis-music/main/CHANGELOG.md";
const REPO_RELEASES_WEB: &str = "https://github.com/vunamhung/orbis-music/releases";
const MAX_ASSET_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading(String),
    InstalledRelaunch(String),
    Error(String),
}

#[derive(Debug, Deserialize)]
struct GithubAsset { name: String, browser_download_url: String }

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)] body: String,
    #[serde(default)] html_url: String,
    #[serde(default)] assets: Vec<GithubAsset>,
}

pub fn parse_release_update(current_version: &str, json_body: &str) -> Result<Option<UpdateInfo>, String> {
    let rel: GithubRelease = serde_json::from_str(json_body).map_err(|e| format!("Invalid release JSON: {e}"))?;
    let clean_ver = rel.tag_name.trim().trim_start_matches('v').to_string();
    if clean_ver.is_empty() || !is_newer_version(current_version, &clean_ver) { return Ok(None); }
    let picked = pick_macos_asset(&rel.assets);
    Ok(Some(UpdateInfo {
        version: clean_ver,
        notes: rel.body.trim().to_string(),
        html_url: if rel.html_url.is_empty() { REPO_RELEASES_WEB.into() } else { rel.html_url },
        asset_name: picked.as_ref().map(|a| a.name.clone()),
        asset_url: picked.map(|a| a.browser_download_url.clone()),
    }))
}

fn pick_macos_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    let is_mac = |n: &str| {
        let l = n.to_ascii_lowercase();
        l.ends_with(".dmg") || l.ends_with(".zip") || l.contains("macos") || l.contains("darwin") || l.contains("universal")
    };
    assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".zip") && is_mac(&a.name))
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".dmg")))
        .or_else(|| assets.iter().find(|a| is_mac(&a.name)))
}

pub fn is_trusted_github_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw.trim()) else { return false };
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else { return false };
    url.scheme() == "https" && (matches!(host.as_str(), "github.com" | "api.github.com" | "raw.githubusercontent.com") || host.ends_with(".githubusercontent.com"))
}

/// Checks GitHub Releases API (`vunamhung/orbis-music`) with `CHANGELOG.md` fallback on `main`.
pub async fn check_for_updates(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    ensure_tls_provider();
    let client = reqwest::Client::builder().timeout(Duration::from_secs(7)).user_agent(format!("Orbis-Music/{APP_VERSION}")).build().map_err(|e| e.to_string())?;
    if let Ok(resp) = client.get(GITHUB_LATEST_RELEASE_API).header("Accept", "application/vnd.github+json").send().await
        && resp.status().is_success() && let Ok(body) = resp.text().await && let Ok(found) = parse_release_update(current_version, &body)
    {
        return Ok(found);
    }
    let resp = client.get(RAW_CHANGELOG_URL).send().await.map_err(|e| format!("Update check failed: {e}"))?;
    if !resp.status().is_success() { return Err(format!("Update server returned {}", resp.status())); }
    let md = resp.text().await.map_err(|e| format!("Read changelog failed: {e}"))?;
    if let Some((ver, notes)) = parse_latest_version_from_changelog(&md) && is_newer_version(current_version, &ver) {
        return Ok(Some(UpdateInfo { version: ver, notes, html_url: REPO_RELEASES_WEB.into(), asset_name: None, asset_url: None }));
    }
    Ok(None)
}

/// Downloads `.zip` / `.dmg` release asset from trusted GitHub hosts (redirect-verified), installs atomically, and launches.
pub async fn download_and_install_update(info: &UpdateInfo) -> Result<String, String> {
    let Some(ref asset_url) = info.asset_url else {
        if is_trusted_github_url(&info.html_url) { let _ = Command::new("open").arg(&info.html_url).status(); }
        return Ok(format!("v{} detected — opened release page in browser", info.version));
    };
    if !is_trusted_github_url(asset_url) { return Err("Blocked untrusted update download host".into()); }
    ensure_tls_provider();
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 6 {
            attempt.error("Too many redirects")
        } else if !is_trusted_github_url(attempt.url().as_str()) {
            attempt.error("Blocked redirect to untrusted host")
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120)).redirect(policy).user_agent(format!("Orbis-Music/{APP_VERSION}"))
        .build().map_err(|e| e.to_string())?;
    let mut resp = client.get(asset_url).send().await.map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() { return Err(format!("Download failed: HTTP {}", resp.status())); }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Stream failed: {e}"))? {
        if bytes.len().saturating_add(chunk.len()) > MAX_ASSET_BYTES { return Err("Update archive exceeded 256 MB limit".into()); }
        bytes.extend_from_slice(&chunk);
    }
    let name = Path::new(info.asset_name.as_deref().unwrap_or("orbis-update.zip"))
        .file_name().and_then(|s| s.to_str()).unwrap_or("orbis-update.zip");
    let work_dir = std::env::temp_dir().join(format!("orbis-update-{}-{}", info.version, std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;
    let archive_path = work_dir.join(name);
    std::fs::write(&archive_path, &bytes).map_err(|e| e.to_string())?;

    let (msg, cleanup) = install_macos_archive(&archive_path, &work_dir, &info.version)?;
    if cleanup { let _ = std::fs::remove_dir_all(&work_dir); }
    Ok(msg)
}

fn install_macos_archive(archive: &Path, work_dir: &Path, ver: &str) -> Result<(String, bool), String> {
    let lower = archive.to_string_lossy().to_ascii_lowercase();
    let dst = Path::new("/Applications/Orbis Music.app");
    if lower.ends_with(".zip") {
        let extract = work_dir.join("extracted");
        if !Command::new("ditto").args(["-x", "-k"]).arg(archive).arg(&extract).status().is_ok_and(|s| s.success()) {
            let _ = Command::new("open").arg(archive).status();
            return Ok((format!("Downloaded update v{ver} (opened archive)"), false));
        }
        if let Some(app_src) = find_app_bundle(&extract) {
            return replace_and_launch_app(&app_src, dst, ver);
        }
        let _ = Command::new("open").arg(&extract).status();
        return Ok((format!("Extracted update v{ver}"), false));
    }
    if lower.ends_with(".dmg") {
        let mnt = work_dir.join("mnt");
        if Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-mountpoint"]).arg(&mnt).arg(archive).status().is_ok_and(|s| s.success()) {
            let res = if let Some(app_src) = find_app_bundle(&mnt) {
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

fn find_app_bundle(dir: &Path) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("app") { return Some(p); }
        if p.is_dir() && p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.'))
            && let Some(nested) = find_app_bundle(&p) { return Some(nested); }
    }
    None
}
fn replace_and_launch_app(app_src: &Path, dst: &Path, ver: &str) -> Result<(String, bool), String> {
    match swap_app_dir_atomic(app_src, dst) {
        Ok(()) => {
            let _ = Command::new("open").args(["-n"]).arg(dst).status();
            Ok((format!("Installed Orbis Music v{ver} into /Applications"), true))
        }
        Err(_) => {
            let _ = Command::new("open").arg(app_src).status();
            Ok((format!("Downloaded Orbis Music v{ver} (permission needed for /Applications)"), false))
        }
    }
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
        if had_old { let _ = std::fs::rename(&backup, dst); }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("swap failed: {e}"));
    }
    if had_old { let _ = std::fs::remove_dir_all(&backup); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_prefers_macos_asset_checks_hosts_and_swaps_atomically() {
        let json = r#"{
            "tag_name": "v0.2.0", "body": "Faster DSP",
            "html_url": "https://github.com/vunamhung/orbis-music/releases/tag/v0.2.0",
            "assets": [
                {"name": "Orbis-Music.dmg", "browser_download_url": "https://github.com/vunamhung/orbis-music/releases/download/v0.2.0/Orbis-Music.dmg"},
                {"name": "Orbis-Music-macos.zip", "browser_download_url": "https://github.com/vunamhung/orbis-music/releases/download/v0.2.0/Orbis-Music-macos.zip"}
            ]
        }"#;
        let info = parse_release_update("0.1.0", json).unwrap().expect("update available");
        assert_eq!(info.asset_name.as_deref(), Some("Orbis-Music-macos.zip"));
        assert!(parse_release_update("0.2.0", json).unwrap().is_none());
        assert!(is_trusted_github_url("https://objects.githubusercontent.com/file.zip"));
        assert!(!is_trusted_github_url("http://github.com/file.zip"));
        assert!(!is_trusted_github_url("https://evil.example/file.zip"));

        let tmp = std::env::temp_dir().join(format!("orbis-swap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let dst = tmp.join("Orbis Music.app");
        let new_src = tmp.join("src.app");
        std::fs::create_dir_all(dst.join("Contents")).unwrap();
        std::fs::write(dst.join("Contents/ver"), "0.1.0").unwrap();
        std::fs::create_dir_all(new_src.join("Contents")).unwrap();
        std::fs::write(new_src.join("Contents/ver"), "0.2.0").unwrap();

        // Missing source must preserve the existing app untouched.
        assert!(swap_app_dir_atomic(&tmp.join("missing.app"), &dst).is_err());
        assert_eq!(std::fs::read_to_string(dst.join("Contents/ver")).unwrap(), "0.1.0");
        // Valid source swaps cleanly without leaving staging/backup dirs.
        swap_app_dir_atomic(&new_src, &dst).unwrap();
        assert_eq!(std::fs::read_to_string(dst.join("Contents/ver")).unwrap(), "0.2.0");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
