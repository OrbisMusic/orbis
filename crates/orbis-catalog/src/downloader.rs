//! Bounded concurrent 1-click track downloader with atomic `.part` writes, cover fetch, and `lofty` tagging.

use crate::security::{build_download_path, shared_client, validate_allowed_url};
use crate::tagger::fill_missing_tags;
use crate::types::{AudioFormat, OnlineLicense, TransferEvent};
use anyhow::{Result, bail};
use async_channel::Sender;
use orbis_db::scanner::read_track_from_path;
use reqwest::Client;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

static PART_SEQ: AtomicU64 = AtomicU64::new(1);

pub const MAX_AUDIO_DOWNLOAD_BYTES: u64 = 500 * 1024 * 1024;
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const COVER_TIMEOUT: Duration = Duration::from_secs(10);

/// Metadata and URLs describing one 1-click download into the user's offline library.
#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub track_num: Option<u16>,
    pub format: AudioFormat,
    pub download_url: String,
    pub cover_url: Option<String>,
    pub license: OnlineLicense,
    pub source_label: String,
}

/// Pre-validated HTTP client and resolved URLs passed into [`CatalogDownloader::download_with_target`].
pub struct TransferTarget {
    pub client: Client,
    pub url: reqwest::Url,
    pub cover_url: Option<reqwest::Url>,
}

/// Coordinates bounded concurrent downloads into a target music directory.
#[derive(Clone)]
pub struct CatalogDownloader {
    semaphore: Arc<Semaphore>,
}

impl CatalogDownloader {
    /// Creates a downloader allowing at most `max_concurrent` simultaneous transfers (minimum 1).
    #[must_use]
    pub fn new(max_concurrent: usize) -> Self {
        Self { semaphore: Arc::new(Semaphore::new(max_concurrent.max(1))) }
    }

    /// Streams `req` into `base_dir`, tags missing metadata via `lofty`, and emits [`TransferEvent`] updates.
    pub async fn download_track(
        &self,
        req: DownloadRequest,
        base_dir: PathBuf,
        cancel: Arc<AtomicBool>,
        events: Sender<TransferEvent>,
    ) {
        let Ok(url) = validate_allowed_url(&req.download_url) else {
            let _ = events.send(TransferEvent::Failed("Disallowed download URL".into())).await;
            return;
        };
        let Ok(client) = shared_client().cloned() else {
            let _ = events.send(TransferEvent::Failed("Failed to initialize HTTP client".into())).await;
            return;
        };
        let cover_url = req.cover_url.as_deref().and_then(|u| validate_allowed_url(u).ok());
        self.download_with_target(TransferTarget { client, url, cover_url }, req, base_dir, cancel, events).await;
    }

    /// Internal entry point accepting a pre-validated [`TransferTarget`] for deterministic offline tests.
    pub async fn download_with_target(
        &self,
        target: TransferTarget,
        req: DownloadRequest,
        base_dir: PathBuf,
        cancel: Arc<AtomicBool>,
        events: Sender<TransferEvent>,
    ) {
        let _ = events.send(TransferEvent::Queued).await;
        let Ok(_permit) = self.semaphore.clone().acquire_owned().await else {
            let _ = events.send(TransferEvent::Failed("Downloader shut down".into())).await;
            return;
        };
        if cancel.load(Ordering::Relaxed) {
            let _ = events.send(TransferEvent::Cancelled).await;
            return;
        }
        match run_transfer(&target.client, target.url, target.cover_url, &req, &base_dir, &cancel, &events).await {
            Ok(Some(track)) => { let _ = events.send(TransferEvent::Completed { track: Box::new(track) }).await; }
            Ok(None) => { let _ = events.send(TransferEvent::Cancelled).await; }
            Err(err) => { let _ = events.send(TransferEvent::Failed(err.to_string())).await; }
        }
    }
}

async fn run_transfer(
    client: &Client,
    url: reqwest::Url,
    cover_url: Option<reqwest::Url>,
    req: &DownloadRequest,
    base_dir: &Path,
    cancel: &AtomicBool,
    events: &Sender<TransferEvent>,
) -> Result<Option<orbis_types::Track>> {
    let dest = build_download_path(
        base_dir,
        &req.artist,
        &req.album,
        &req.title,
        req.track_num,
        req.format.extension(),
    )?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }

    if !dest.exists() {
        let part = part_path_for(&dest);
        let streamed = stream_to_part(client, url, &part, cancel, events).await;
        match streamed {
            Ok(true) => {
                if let Err(err) = fs::rename(&part, &dest) {
                    let _ = fs::remove_file(&part);
                    return Err(err.into());
                }
            }
            Ok(false) => {
                let _ = fs::remove_file(&part);
                return Ok(None);
            }
            Err(err) => {
                let _ = fs::remove_file(&part);
                return Err(err);
            }
        }
    }

    if let Some(cu) = cover_url
        && let Some(parent) = dest.parent()
    {
        let cover_dest = parent.join("cover.jpg");
        if !cover_dest.exists() {
            let _ = fetch_cover_best_effort(client, cu, &cover_dest).await;
        }
    }

    let _ = events.send(TransferEvent::Tagging).await;
    let dest_clone = dest.clone();
    let req_clone = req.clone();
    let track = tokio::task::spawn_blocking(move || {
        fill_missing_tags(&dest_clone, &req_clone);
        read_track_from_path(&dest_clone)
    })
    .await?
    .ok_or_else(|| anyhow::anyhow!("Downloaded file could not be scanned as supported audio"))?;

    Ok(Some(track))
}

async fn stream_to_part(
    client: &Client,
    url: reqwest::Url,
    part: &Path,
    cancel: &AtomicBool,
    events: &Sender<TransferEvent>,
) -> Result<bool> {
    let mut resp = client.get(url).timeout(DOWNLOAD_TIMEOUT).send().await?.error_for_status()?;
    let total = resp.content_length();
    if let Some(len) = total && len > MAX_AUDIO_DOWNLOAD_BYTES {
        bail!("file exceeds 500 MB safety limit");
    }
    let mut file = File::create(part)?;
    let mut done: u64 = 0;
    let mut last_emit = Instant::now();
    let _ = events.send(TransferEvent::Progress { done: 0, total }).await;

    while let Some(chunk) = resp.chunk().await? {
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        done = done.saturating_add(chunk.len() as u64);
        if done > MAX_AUDIO_DOWNLOAD_BYTES {
            bail!("download exceeded 500 MB safety limit");
        }
        file.write_all(&chunk)?;
        if last_emit.elapsed() >= Duration::from_millis(80) {
            let _ = events.send(TransferEvent::Progress { done, total }).await;
            last_emit = Instant::now();
        }
    }
    file.flush()?;
    let _ = events.send(TransferEvent::Progress { done, total: total.or(Some(done)) }).await;
    Ok(true)
}

async fn fetch_cover_best_effort(client: &Client, url: reqwest::Url, dest: &Path) -> Result<()> {
    let mut resp = client.get(url).timeout(COVER_TIMEOUT).send().await?.error_for_status()?;
    if resp.content_length().is_some_and(|n| n > MAX_COVER_BYTES) {
        return Ok(());
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if buf.len() + chunk.len() > MAX_COVER_BYTES as usize {
            return Ok(());
        }
        buf.extend_from_slice(&chunk);
    }
    if !buf.is_empty() {
        let tmp = part_path_for(dest);
        fs::write(&tmp, &buf)?;
        let _ = fs::rename(&tmp, dest);
    }
    Ok(())
}

fn part_path_for(dest: &Path) -> PathBuf {
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    dest.with_file_name(format!(".{name}.{}.{seq}.orbis-dl-part", std::process::id()))
}
