//! SSRF host allowlist, hardened HTTP client builder, and safe download path sanitization.

use anyhow::{Result, bail};
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, Url};
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub const USER_AGENT: &str = "Orbis-Music/0.1 (https://orbis.music)";
const MAX_REDIRECT_HOPS: usize = 5;
const MAX_COMPONENT_CHARS: usize = 96;

/// Returns `true` when `host` belongs to one of the vetted open-licensed catalog domains.
#[must_use]
pub fn is_allowed_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() || h.parse::<IpAddr>().is_ok() {
        return false;
    }
    h == "archive.org"
        || h.ends_with(".archive.org")
        || h == "api.openverse.org"
        || h == "jamendo.com"
        || h.ends_with(".jamendo.com")
        || h == "commons.wikimedia.org"
        || h == "upload.wikimedia.org"
}

/// Validates that `raw` is an `https://` URL targeting an allowlisted catalog host with no embedded credentials.
///
/// # Errors
/// Returns an error if the URL cannot be parsed, is not HTTPS, contains credentials, or targets a disallowed host.
pub fn validate_allowed_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw.trim()).map_err(|e| anyhow::anyhow!("invalid URL: {e}"))?;
    if url.scheme() != "https" {
        bail!("disallowed URL scheme: {}", url.scheme());
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("URL credentials are not allowed");
    }
    let host = url.host_str().ok_or_else(|| anyhow::anyhow!("missing URL host"))?;
    if !is_allowed_host(host) {
        bail!("disallowed catalog host: {host}");
    }
    Ok(url)
}

fn redirect_policy() -> Policy {
    Policy::custom(|attempt: Attempt| {
        if attempt.previous().len() >= MAX_REDIRECT_HOPS {
            return attempt.error("too many redirects");
        }
        if let Err(err) = validate_allowed_url(attempt.url().as_str()) {
            return attempt.error(err);
        }
        attempt.follow()
    })
}

fn ensure_tls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Returns a lazily initialized shared `reqwest::Client` reusing TLS roots and HTTP connection pools.
/// Callers should apply per-request `.timeout(...)` on each request built from this client.
///
/// # Errors
/// Returns an error if the underlying TLS/HTTP client fails to initialize.
pub fn shared_client() -> Result<&'static Client> {
    static CLIENT: OnceLock<std::result::Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            ensure_tls_provider();
            Client::builder()
                .user_agent(USER_AGENT)
                .redirect(redirect_policy())
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Builds a hardened `reqwest::Client` that enforces the catalog HTTPS allowlist on every redirect hop.
///
/// # Errors
/// Returns an error if the underlying TLS/HTTP client fails to initialize.
pub fn build_client(timeout: Duration) -> Result<Client> {
    ensure_tls_provider();
    Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT)
        .redirect(redirect_policy())
        .build()
        .map_err(Into::into)
}

/// Sanitizes an untrusted artist, album, or track title into a safe single path component.
#[must_use]
pub fn sanitize_component(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    while collapsed.contains("..") {
        collapsed = collapsed.replace("..", " ");
    }
    let collapsed = collapsed.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let capped: String = trimmed.chars().take(MAX_COMPONENT_CHARS).collect();
    let final_str = capped.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if final_str.is_empty() { fallback.to_string() } else { final_str.to_string() }
}

/// Returns the default `~/Music/Orbis Downloads` directory for 1-click catalog downloads.
#[must_use]
pub fn default_downloads_dir() -> PathBuf {
    dirs::audio_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Music")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Orbis Downloads")
}

/// Builds a containment-verified file path `<base_dir>/<Artist>/<Album>/<[NN - ]Title>.<ext>`.
///
/// # Errors
/// Returns an error if the resulting path escapes `base_dir` or contains parent-dir traversal.
pub fn build_download_path(
    base_dir: &Path,
    artist: &str,
    album: &str,
    title: &str,
    track_num: Option<u16>,
    ext: &str,
) -> Result<PathBuf> {
    let safe_artist = sanitize_component(artist, "Unknown Artist");
    let safe_album = sanitize_component(album, "Singles");
    let safe_title = sanitize_component(title, "Track");
    let safe_ext = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    let ext_final = if safe_ext.is_empty() { "mp3".to_string() } else { safe_ext };
    let stem = match track_num {
        Some(n) if n > 0 => format!("{n:02} - {safe_title}"),
        _ => safe_title,
    };
    let rel = PathBuf::from(safe_artist).join(safe_album).join(format!("{stem}.{ext_final}"));
    if rel.components().any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_))) {
        bail!("unsafe relative download path");
    }
    let full = base_dir.join(&rel);
    if !full.starts_with(base_dir) {
        bail!("download path escaped base directory");
    }
    Ok(full)
}

/// Percent-encodes each path segment for safe Internet Archive download URLs.
#[must_use]
pub fn encode_url_path(path: &str) -> String {
    path.split('/')
        .map(|seg| {
            let mut out = String::with_capacity(seg.len());
            for b in seg.as_bytes() {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                    out.push(*b as char);
                } else {
                    out.push_str(&format!("%{b:02X}"));
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("/")
}
