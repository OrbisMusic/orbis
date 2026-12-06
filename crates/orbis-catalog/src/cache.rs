//! Size-bounded LRU caches for instant online audio previews (`<= 3 MiB`) and cover thumbnails (`<= 4 MiB`).

use crate::security::{shared_client, validate_allowed_url};
use crate::{Error, Result};
use reqwest::Client;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

pub const PREVIEW_CLIP_MAX_BYTES: usize = 3 * 1024 * 1024;
pub const PREVIEW_CACHE_CAP_BYTES: u64 = 40 * 1024 * 1024;
pub const THUMB_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const THUMB_CACHE_CAP_BYTES: u64 = 32 * 1024 * 1024;
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(12);
const THUMB_TIMEOUT: Duration = Duration::from_secs(8);

static CACHE_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Fetches (or returns cached) a bounded `<= 3 MiB` audio preview clip under `cache_dir`.
///
/// # Errors
/// Returns an error if the URL fails allowlist validation, network fails, or the response is empty.
pub async fn fetch_preview_clip(url_raw: &str, ext: &str, cache_dir: &Path) -> Result<PathBuf> {
    let url = validate_allowed_url(url_raw)?;
    fetch_preview_with_client(shared_client()?, url, ext, cache_dir, PREVIEW_CLIP_MAX_BYTES, PREVIEW_CACHE_CAP_BYTES).await
}

/// Internal preview fetcher allowing custom client/caps for deterministic offline tests.
pub async fn fetch_preview_with_client(client: &Client, url: reqwest::Url, ext: &str, cache_dir: &Path, max_bytes: usize, cap_bytes: u64) -> Result<PathBuf> {
    fs::create_dir_all(cache_dir)?;
    let clean_ext = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    let final_ext = if clean_ext.is_empty() { "mp3" } else { &clean_ext };
    let key = blake3::hash(url.as_str().as_bytes()).to_hex();
    let dest = cache_dir.join(format!("{key}.{final_ext}"));
    if dest.is_file() && fs::metadata(&dest).is_ok_and(|m| m.len() > 0) {
        touch(&dest);
        return Ok(dest);
    }

    let range_hdr = format!("bytes=0-{}", max_bytes.saturating_sub(1));
    let mut resp = client.get(url).timeout(PREVIEW_TIMEOUT).header(reqwest::header::RANGE, range_hdr).send().await?.error_for_status()?;

    let seq = CACHE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = cache_dir.join(format!(".{key}.{}.{seq}.preview-part", std::process::id()));
    let mut written: usize = 0;
    let streamed: Result<()> = async {
        let mut file = File::create(&tmp)?;
        while let Some(chunk) = resp.chunk().await? {
            let take = chunk.len().min(max_bytes.saturating_sub(written));
            if take > 0 {
                file.write_all(&chunk[..take])?;
                written += take;
            }
            if written >= max_bytes {
                break;
            }
        }
        file.flush()?;
        Ok(())
    }
    .await;
    // prune_cache_dir skips dotfiles, so a part file left by a timeout would stay forever.
    if let Err(e) = streamed {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if written == 0 {
        let _ = fs::remove_file(&tmp);
        return Err(Error::EmptyPreview);
    }
    fs::rename(&tmp, &dest)?;
    let _ = prune_cache_dir(cache_dir, cap_bytes);
    Ok(dest)
}

/// Fetches (or returns cached) an online cover artwork thumbnail under `cache_dir`.
///
/// # Errors
/// Returns an error if the URL fails allowlist validation or exceeds the 4 MiB thumbnail cap.
pub async fn fetch_online_thumb(url_raw: &str, cache_dir: &Path) -> Result<PathBuf> {
    let url = validate_allowed_url(url_raw)?;
    fetch_thumb_with_client(shared_client()?, url, cache_dir, THUMB_MAX_BYTES, THUMB_CACHE_CAP_BYTES).await
}

/// A hit counts as use: the prune evicts the oldest mtime, so a file in use must not look old.
fn touch(path: &Path) {
    let _ = File::options().append(true).open(path).and_then(|f| f.set_modified(SystemTime::now()));
}

/// Internal thumbnail fetcher allowing custom client/caps for deterministic offline tests.
pub async fn fetch_thumb_with_client(client: &Client, url: reqwest::Url, cache_dir: &Path, max_bytes: usize, cap_bytes: u64) -> Result<PathBuf> {
    fs::create_dir_all(cache_dir)?;
    let key = blake3::hash(url.as_str().as_bytes()).to_hex();
    let dest = cache_dir.join(format!("{key}.img"));
    if dest.is_file() && fs::metadata(&dest).is_ok_and(|m| m.len() > 0) {
        touch(&dest);
        return Ok(dest);
    }

    let mut resp = client.get(url).timeout(THUMB_TIMEOUT).send().await?.error_for_status()?;
    if resp.content_length().is_some_and(|n| n > max_bytes as u64) {
        return Err(Error::ThumbTooLarge);
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buf.len() + chunk.len() > max_bytes {
            return Err(Error::ThumbGrewTooLarge);
        }
        buf.extend_from_slice(&chunk);
    }
    if buf.is_empty() {
        return Err(Error::EmptyThumb);
    }
    let seq = CACHE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = cache_dir.join(format!(".{key}.{}.{seq}.thumb-part", std::process::id()));
    fs::write(&tmp, &buf)?;
    fs::rename(&tmp, &dest)?;
    let _ = prune_cache_dir(cache_dir, cap_bytes);
    Ok(dest)
}

/// Evicts oldest files in `dir` until total disk usage is at or below `cap_bytes`.
pub fn prune_cache_dir(dir: &Path, cap_bytes: u64) -> Result<usize> {
    let Ok(entries) = fs::read_dir(dir) else { return Ok(0) };
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total: u64 = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let len = meta.len();
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        total = total.saturating_add(len);
        files.push((path, len, mtime));
    }
    if total <= cap_bytes {
        return Ok(0);
    }
    files.sort_by_key(|(_, _, t)| *t);
    let mut removed = 0_usize;
    for (path, len, _) in files {
        if total <= cap_bytes {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
            removed += 1;
        }
    }
    Ok(removed)
}
