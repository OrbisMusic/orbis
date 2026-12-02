use crate::ai_http::ensure_tls_provider;
pub use crate::updater_install::swap_app_dir_atomic;
use crate::updater_install::{install_macos_archive, install_target};
use orbis_types::is_newer_version;
use serde::Deserialize;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const GITHUB_LATEST_RELEASE_API: &str = "https://api.github.com/repos/vunamhung/orbis-music/releases/latest";
const REPO_RELEASES_WEB: &str = "https://github.com/vunamhung/orbis-music/releases";
const MAX_ASSET_BYTES: usize = 256 * 1024 * 1024;
/// Maintainer: paste your minisign public key (base64 `RW...` line of `minisign.pub`); empty = updates are never auto-installed.
const UPDATE_PUBLIC_KEY: &str = "RWS4D7x7zNLplkPJtYEBkDc+vV+abOuhubHHJFchvFXHP12q0NjAFW+D";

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
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

pub fn parse_release_update(current_version: &str, json_body: &str) -> Result<Option<UpdateInfo>, String> {
    let rel: GithubRelease = serde_json::from_str(json_body).map_err(|e| format!("Invalid release JSON: {e}"))?;
    let clean_ver = rel.tag_name.trim().trim_start_matches('v').to_string();
    if clean_ver.is_empty() || !is_newer_version(current_version, &clean_ver) {
        return Ok(None);
    }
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
    assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().ends_with(".zip") && is_mac(&a.name))
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".dmg")))
        .or_else(|| assets.iter().find(|a| is_mac(&a.name)))
}

pub fn is_trusted_github_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw.trim()) else { return false };
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else { return false };
    url.scheme() == "https"
        && (matches!(host.as_str(), "github.com" | "api.github.com" | "raw.githubusercontent.com") || host.ends_with(".githubusercontent.com"))
}

/// Checks the GitHub Releases API (`vunamhung/orbis-music`); only published releases are announced.
pub async fn check_for_updates(current_version: &str) -> Result<Option<UpdateInfo>, String> {
    ensure_tls_provider();
    let client = reqwest::Client::builder().timeout(Duration::from_secs(7)).user_agent(orbis_catalog::USER_AGENT).build().map_err(|e| e.to_string())?;
    let resp =
        client.get(GITHUB_LATEST_RELEASE_API).header("Accept", "application/vnd.github+json").send().await.map_err(|e| format!("Update check failed: {e}"))?;
    // 404 = no published release yet.
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("Update server returned {}", resp.status()));
    }
    let body = resp.text().await.map_err(|e| format!("Read release failed: {e}"))?;
    parse_release_update(current_version, &body)
}

/// Verifies `data` against a `.minisig` file with `key`; an empty key always refuses. The signed trusted
/// comment must be exactly `orbis-music {version}`, so an older signed build can't be replayed as `version`.
fn verify_update_signature(key: &str, data: &[u8], minisig: &str, version: &str) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("no update signing key configured".into());
    }
    let pk = minisign_verify::PublicKey::from_base64(key.trim()).map_err(|e| format!("bad public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(minisig).map_err(|e| format!("bad signature file: {e}"))?;
    pk.verify(data, &sig, false).map_err(|e| format!("signature mismatch: {e}"))?;
    if sig.trusted_comment() != format!("orbis-music {version}") {
        return Err(format!("signature is not for v{version}"));
    }
    Ok(())
}

fn open_release_page(info: &UpdateInfo) {
    let url = if is_trusted_github_url(&info.html_url) { info.html_url.as_str() } else { REPO_RELEASES_WEB };
    let _ = Command::new("open").arg(url).status();
}

async fn fetch_capped(client: &reqwest::Client, url: &str, max: usize) -> Result<Vec<u8>, String> {
    let resp = client.get(url).send().await.map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status()));
    }
    orbis_catalog::read_response_bounded(resp, max).await
}

/// Downloads a minisign-verified `.zip` / `.dmg` release asset from trusted GitHub hosts (redirect-verified),
/// installs it atomically over the running bundle, and launches it.
/// Returns `(message, installed)`; `installed == true` means the new app was launched and the caller should quit.
pub async fn download_and_install_update(info: &UpdateInfo) -> Result<(String, bool), String> {
    let Some(ref asset_url) = info.asset_url else {
        open_release_page(info);
        return Ok((format!("v{} available — see release notes in browser", info.version), false));
    };
    if !is_trusted_github_url(asset_url) {
        return Err("Blocked untrusted update download host".into());
    }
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
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .redirect(policy)
        .user_agent(orbis_catalog::USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = fetch_capped(&client, asset_url, MAX_ASSET_BYTES).await?;
    let minisig = fetch_capped(&client, &format!("{asset_url}.minisig"), 64 * 1024)
        .await
        .and_then(|b| String::from_utf8(b).map_err(|_| "signature file is not text".to_string()));
    if let Err(e) = minisig.and_then(|sig| verify_update_signature(UPDATE_PUBLIC_KEY, &bytes, &sig, &info.version)) {
        open_release_page(info);
        return Err(format!("Update v{} could not be verified ({e}) — opened release page", info.version));
    }
    let name = Path::new(info.asset_name.as_deref().unwrap_or("orbis-update.zip")).file_name().and_then(|s| s.to_str()).unwrap_or("orbis-update.zip");
    let work_dir = std::env::temp_dir().join(format!("orbis-update-{}-{}", info.version, std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    let archive_path = work_dir.join(name);
    let res = std::fs::create_dir_all(&work_dir)
        .and_then(|()| std::fs::write(&archive_path, &bytes))
        .map_err(|e| e.to_string())
        .and_then(|()| install_macos_archive(&archive_path, &work_dir, &info.version, &install_target()));
    // Only the "opened archive/folder for the user" fallbacks still need the files.
    if !matches!(res, Ok((_, false))) {
        let _ = std::fs::remove_dir_all(&work_dir);
    }
    if res.is_err() {
        open_release_page(info);
    }
    res
}

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;
