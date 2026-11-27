//! Openverse Jamendo Creative Commons music provider (`api.openverse.org`).

use crate::security::validate_allowed_url;
use crate::types::{AudioFormat, OnlineItem, OnlineLicense, OnlineSource};
use anyhow::Result;
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const ENDPOINT: &str = "https://api.openverse.org/v1/audio/";
const SEARCH_TIMEOUT: Duration = Duration::from_secs(7);

#[derive(Debug, Deserialize)]
struct OpenverseEnvelope {
    #[serde(default)]
    results: Vec<OpenverseAudio>,
}

#[derive(Debug, Deserialize)]
struct OpenverseAudio {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    creator: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    thumbnail: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    filesize: Option<u64>,
    #[serde(default)]
    filetype: Option<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    license_version: Option<String>,
    #[serde(default)]
    license_url: Option<String>,
    #[serde(default)]
    attribution: Option<String>,
    #[serde(default)]
    genres: Option<Vec<String>>,
    #[serde(default)]
    audio_set: Option<OpenverseAudioSet>,
}

#[derive(Debug, Deserialize)]
struct OpenverseAudioSet {
    #[serde(default)]
    title: Option<String>,
}

/// Queries Openverse for Creative Commons studio tracks sourced from Jamendo.
pub async fn search(client: &Client, query: &str, limit: usize) -> Result<Vec<OnlineItem>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let page_size = limit.clamp(1, 20).to_string();
    let resp = client
        .get(ENDPOINT)
        .timeout(SEARCH_TIMEOUT)
        .query(&[
            ("q", trimmed),
            ("category", "music"),
            ("source", "jamendo"),
            ("page_size", page_size.as_str()),
        ])
        .send()
        .await?
        .error_for_status()?;
    let body = resp.text().await?;
    parse_search_json(&body)
}

/// Parses Openverse `/v1/audio/` JSON into [`OnlineItem`] direct-download tracks.
pub fn parse_search_json(raw: &str) -> Result<Vec<OnlineItem>> {
    let env: OpenverseEnvelope = serde_json::from_str(raw)?;
    let mut out = Vec::with_capacity(env.results.len());
    for rec in env.results {
        let Some(url) = rec.url.filter(|u| validate_allowed_url(u).is_ok()) else {
            continue;
        };
        let title = rec.title.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Untitled Track".into());
        let artist = rec.creator.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Jamendo Artist".into());
        let album = rec
            .audio_set
            .and_then(|s| s.title)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Jamendo Singles".into());
        let genre = rec
            .genres
            .and_then(|g| g.into_iter().next())
            .map(|g| capitalize_first(&g))
            .unwrap_or_else(|| "Independent".into());
        let duration_sec = rec.duration.filter(|&d| d.is_finite() && d > 0.0).map(|ms| ms / 1000.0);
        let format = parse_format(rec.filetype.as_deref());
        let cover_url = rec.thumbnail.filter(|u| validate_allowed_url(u).is_ok());

        out.push(OnlineItem {
            id: format!("ov:{}", rec.id),
            source: OnlineSource::Jamendo,
            is_release: false,
            title,
            artist,
            album,
            genre,
            duration_sec,
            format,
            file_size_bytes: rec.filesize,
            license: build_license(rec.license.as_deref(), rec.license_version.as_deref(), rec.license_url, rec.attribution),
            cover_url,
            download_url: Some(url.clone()),
            preview_url: Some(url),
            ia_identifier: None,
        });
    }
    Ok(out)
}

fn parse_format(ft: Option<&str>) -> AudioFormat {
    let low = ft.unwrap_or("mp3").to_ascii_lowercase();
    if low.contains("flac") {
        AudioFormat::Flac
    } else if low.contains("wav") {
        AudioFormat::Wav
    } else if low.contains("ogg") {
        AudioFormat::Ogg
    } else {
        AudioFormat::Mp3
    }
}

fn build_license(
    code: Option<&str>,
    version: Option<&str>,
    url: Option<String>,
    attribution: Option<String>,
) -> OnlineLicense {
    let c = code.unwrap_or("by").trim().to_ascii_lowercase();
    let label = match c.as_str() {
        "cc0" => "CC0".into(),
        "pdm" => "Public Domain".into(),
        other => match version.map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => format!("CC {} {v}", other.to_ascii_uppercase()),
            None => format!("CC {}", other.to_ascii_uppercase()),
        },
    };
    OnlineLicense { label, url, attribution }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
