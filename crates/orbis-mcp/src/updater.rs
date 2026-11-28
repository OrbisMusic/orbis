use crate::ai_http::ensure_tls_provider;
use orbis_types::{APP_VERSION, is_newer_version};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const GITHUB_LATEST_RELEASE_API: &str = "https://api.github.com/repos/vunamhung/orbis-music/releases/latest";
const REPO_RELEASES_WEB: &str = "https://github.com/vunamhung/orbis-music/releases";
const MAX_ASSET_BYTES: usize = 256 * 1024 * 1024;
/// Maintainer: paste your minisign public key (base64 `RW...` line of `minisign.pub`); empty = updates are never auto-installed.
const UPDATE_PUBLIC_KEY: &str = "";
const DEFAULT_INSTALL_PATH: &str = "/Applications/Orbis Music.app";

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

/// Checks the GitHub Releases API (`vunamhung/orbis-music`); only published releases are announced.
pub async fn check_for_updates(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    ensure_tls_provider();
    let client = reqwest::Client::builder().timeout(Duration::from_secs(7)).user_agent(format!("Orbis-Music/{APP_VERSION}")).build().map_err(|e| e.to_string())?;
    let resp = client.get(GITHUB_LATEST_RELEASE_API).header("Accept", "application/vnd.github+json").send().await
        .map_err(|e| format!("Update check failed: {e}"))?;
    // 404 = no published release yet.
    if resp.status() == reqwest::StatusCode::NOT_FOUND { return Ok(None); }
    if !resp.status().is_success() { return Err(format!("Update server returned {}", resp.status())); }
    let body = resp.text().await.map_err(|e| format!("Read release failed: {e}"))?;
    parse_release_update(current_version, &body)
}

/// Verifies `data` against a `.minisig` file with `key`; an empty key always refuses.
fn verify_update_signature(key: &str, data: &[u8], minisig: &str) -> Result<(), String> {
    if key.trim().is_empty() { return Err("no update signing key configured".into()); }
    let pk = minisign_verify::PublicKey::from_base64(key.trim()).map_err(|e| format!("bad public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(minisig).map_err(|e| format!("bad signature file: {e}"))?;
    pk.verify(data, &sig, false).map_err(|e| format!("signature mismatch: {e}"))
}

fn open_release_page(info: &UpdateInfo) {
    let url = if is_trusted_github_url(&info.html_url) { info.html_url.as_str() } else { REPO_RELEASES_WEB };
    let _ = Command::new("open").arg(url).status();
}

async fn fetch_capped(client: &reqwest::Client, url: &str, max: usize) -> Result<Vec<u8>, String> {
    let mut resp = client.get(url).send().await.map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() { return Err(format!("Download failed: HTTP {}", resp.status())); }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Stream failed: {e}"))? {
        if bytes.len().saturating_add(chunk.len()) > max { return Err("Update download exceeded size limit".into()); }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Downloads a minisign-verified `.zip` / `.dmg` release asset from trusted GitHub hosts (redirect-verified),
/// installs it atomically over the running bundle, and launches it.
/// Returns `(message, installed)`; `installed == true` means the new app was launched and the caller should quit.
pub async fn download_and_install_update(info: &UpdateInfo) -> Result<(String, bool), String> {
    let Some(ref asset_url) = info.asset_url else {
        open_release_page(info);
        return Ok((format!("v{} available — see release notes in browser", info.version), false));
    };
    if !is_trusted_github_url(asset_url) { return Err("Blocked untrusted update download host".into()); }
    if UPDATE_PUBLIC_KEY.trim().is_empty() {
        open_release_page(info);
        return Err(format!("Update v{} could not be verified (no signing key) — opened release page", info.version));
    }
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
        .connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30))
        .redirect(policy).user_agent(format!("Orbis-Music/{APP_VERSION}"))
        .build().map_err(|e| e.to_string())?;
    let bytes = fetch_capped(&client, asset_url, MAX_ASSET_BYTES).await?;
    let minisig = fetch_capped(&client, &format!("{asset_url}.minisig"), 64 * 1024).await
        .and_then(|b| String::from_utf8(b).map_err(|_| "signature file is not text".to_string()));
    if let Err(e) = minisig.and_then(|sig| verify_update_signature(UPDATE_PUBLIC_KEY, &bytes, &sig)) {
        open_release_page(info);
        return Err(format!("Update v{} could not be verified ({e}) — opened release page", info.version));
    }
    let name = Path::new(info.asset_name.as_deref().unwrap_or("orbis-update.zip"))
        .file_name().and_then(|s| s.to_str()).unwrap_or("orbis-update.zip");
    let work_dir = std::env::temp_dir().join(format!("orbis-update-{}-{}", info.version, std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    let archive_path = work_dir.join(name);
    let res = std::fs::create_dir_all(&work_dir)
        .and_then(|()| std::fs::write(&archive_path, &bytes))
        .map_err(|e| e.to_string())
        .and_then(|()| install_macos_archive(&archive_path, &work_dir, &info.version, &install_target()));
    // Only the "opened archive/folder for the user" fallbacks still need the files.
    if !matches!(res, Ok((_, false))) { let _ = std::fs::remove_dir_all(&work_dir); }
    if res.is_err() { open_release_page(info); }
    res
}

/// The running `.app` bundle if we are inside one, else the default `/Applications` location.
fn install_target() -> PathBuf {
    std::env::current_exe().ok()
        .and_then(|exe| exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_INSTALL_PATH))
}

/// Returns `(message, installed)`. `Ok((_, false))` means the archive/folder was opened for the user and must be kept.
fn install_macos_archive(archive: &Path, work_dir: &Path, ver: &str, dst: &Path) -> Result<(String, bool), String> {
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
fn find_app_bundle(dir: &Path, depth: u8) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) { continue; }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') { continue; }
        let p = entry.path();
        if name.ends_with(".app") {
            if is_orbis_bundle(&p) { return Some(p); }
        } else if depth > 0 && let Some(nested) = find_app_bundle(&p, depth - 1) {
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

    #[test]
    fn signature_check_refuses_empty_key_and_tampered_data() {
        // Prehashed test vector from the minisign-verify crate.
        let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let sig = "untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1556193335\tfile:test\ny/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";
        assert!(verify_update_signature(key, b"test", sig).is_ok());
        assert!(verify_update_signature("", b"test", sig).is_err());
        assert!(verify_update_signature(key, b"Test", sig).is_err());
        assert!(verify_update_signature(key, b"test", "garbage").is_err());
    }

    #[test]
    fn find_app_bundle_skips_symlinks_and_foreign_apps() {
        let tmp = std::env::temp_dir().join(format!("orbis-find-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let real_apps = tmp.join("real-apps");
        std::fs::create_dir_all(real_apps.join("Orbis Music.app")).unwrap();
        let mnt = tmp.join("mnt");
        std::fs::create_dir_all(mnt.join("Other.app")).unwrap();
        std::os::unix::fs::symlink(&real_apps, mnt.join("Applications")).unwrap();
        assert_eq!(find_app_bundle(&mnt, 1), None);
        std::fs::create_dir_all(mnt.join("wrap/Orbis Music.app")).unwrap();
        assert_eq!(find_app_bundle(&mnt, 0), None);
        assert_eq!(find_app_bundle(&mnt, 1), Some(mnt.join("wrap/Orbis Music.app")));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
