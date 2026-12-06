use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub(super) const MAX_JSON_BYTES: usize = 2 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = orbis_types::MAX_COVER_IMAGE_BYTES;
/// MusicBrainz asks for at most one request per second per client.
const MB_INTERVAL: Duration = Duration::from_millis(1_050);

fn host_allowed(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    let exact = [
        "itunes.apple.com",
        "musicbrainz.org",
        "coverartarchive.org",
        "archive.org",
        "www.wikidata.org",
        "api.acoustid.org",
        "api.discogs.com",
        "i.discogs.com",
    ];
    exact.contains(&h.as_str()) || [".mzstatic.com", ".archive.org", ".wikipedia.org", ".wikimedia.org"].iter().any(|s| h.ends_with(s))
}

pub(super) fn url_allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(host_allowed)
}

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    // Cover Art Archive and Commons answer with redirects to their storage hosts; only follow known hosts.
    let policy = reqwest::redirect::Policy::custom(|a| if a.previous().len() >= 5 || !url_allowed(a.url()) { a.stop() } else { a.follow() });
    reqwest::Client::builder()
        .user_agent(orbis_catalog::USER_AGENT)
        .redirect(policy)
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

static MB_NEXT_SLOT: Mutex<Option<Instant>> = Mutex::new(None);
static DISCOGS_NEXT_SLOT: Mutex<Option<Instant>> = Mutex::new(None);

pub(super) async fn get_bytes(url: reqwest::Url, max: usize) -> Option<Vec<u8>> {
    if !url_allowed(&url) {
        return None;
    }
    let is_mb = url.host_str() == Some("musicbrainz.org");
    // MusicBrainz answers 503 when it is busy or throttling; spaced retries usually get through.
    for attempt in 0..if is_mb { 3 } else { 1 } {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(2_000)).await;
        }
        match fetch_once(url.clone(), max, is_mb).await {
            Err(true) => continue,
            Err(false) => return None,
            Ok(bytes) => return Some(bytes),
        }
    }
    None
}

/// `Err(true)` = retryable (503), `Err(false)` = give up.
async fn fetch_once(url: reqwest::Url, max: usize, is_mb: bool) -> Result<Vec<u8>, bool> {
    if is_mb {
        let wait = {
            let mut next = MB_NEXT_SLOT.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let slot = next.map_or(now, |t| t.max(now));
            *next = Some(slot + MB_INTERVAL);
            slot - now
        };
        tokio::time::sleep(wait).await;
    }
    let resp = CLIENT.get(url).send().await.map_err(|_| false)?;
    if resp.status() == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        return Err(true);
    }
    if !resp.status().is_success() {
        return Err(false);
    }
    orbis_catalog::read_body_bounded(resp, max).await.map_err(|_| false)
}

pub(super) async fn get_json(base: &str, query: &[(&str, &str)]) -> Option<Value> {
    let url = reqwest::Url::parse_with_params(base, query).ok()?;
    serde_json::from_slice(&get_bytes(url, MAX_JSON_BYTES).await?).ok()
}

pub(super) async fn discogs_get_json(base: &str, query: &[(&str, &str)], token: Option<&str>) -> Option<Value> {
    let url = reqwest::Url::parse_with_params(base, query).ok()?;
    if !url_allowed(&url) {
        return None;
    }
    let wait = {
        let mut next = DISCOGS_NEXT_SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let slot = next.map_or(now, |t| t.max(now));
        *next = Some(slot + MB_INTERVAL);
        slot - now
    };
    tokio::time::sleep(wait).await;
    let mut req = CLIENT.get(url);
    if let Some(tok) = token.map(str::trim).filter(|t| !t.is_empty() && !t.contains(['\r', '\n'])) {
        req = req.header(reqwest::header::AUTHORIZATION, format!("Discogs token={tok}"));
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = orbis_catalog::read_body_bounded(resp, MAX_JSON_BYTES).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub async fn download_image_bytes(url: &str) -> Option<(Vec<u8>, String)> {
    let bytes = get_bytes(reqwest::Url::parse(url).ok()?, MAX_IMAGE_BYTES).await?;
    let mime = match image_ext(&bytes)? {
        "png" => "image/png",
        _ => "image/jpeg",
    };
    Some((bytes, mime.into()))
}

fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else {
        None
    }
}

/// Downloads a JPEG/PNG into `dir` (content-addressed, so re-runs reuse the file). Returns the saved path.
pub async fn download_image(url: &str, dir: &Path) -> Option<PathBuf> {
    let bytes = get_bytes(reqwest::Url::parse(url).ok()?, MAX_IMAGE_BYTES).await?;
    let ext = image_ext(&bytes)?;
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || save_content_addressed(&bytes, ext, &dir)).await.ok().flatten()
}

pub(super) fn save_content_addressed(bytes: &[u8], ext: &str, dir: &Path) -> Option<PathBuf> {
    static PART_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::fs::create_dir_all(dir).ok()?;
    let hash = blake3::hash(bytes).to_hex();
    let path = dir.join(format!("{hash}.{ext}"));
    if !path.exists() {
        let seq = PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = dir.join(format!(".{hash}.{}.{seq}.part", std::process::id()));
        std::fs::write(&tmp, bytes).ok()?;
        std::fs::rename(&tmp, &path).ok()?;
    }
    Some(path)
}
