//! Wikimedia Commons (`commons.wikimedia.org`) Public Domain & CC audio provider.

use crate::Result;
use crate::security::{read_body_bounded, validate_allowed_url};
use crate::types::{AudioFormat, OnlineItem, OnlineLicense, OnlineSource};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

const MAX_WIKI_JSON_BYTES: usize = 8 * 1024 * 1024;

const ENDPOINT: &str = "https://commons.wikimedia.org/w/api.php";
const SEARCH_TIMEOUT: Duration = Duration::from_secs(7);

#[derive(Debug, Deserialize)]
struct WikiEnvelope {
    #[serde(default)]
    query: Option<WikiQuery>,
}

#[derive(Debug, Deserialize)]
struct WikiQuery {
    #[serde(default)]
    pages: HashMap<String, WikiPage>,
}

#[derive(Debug, Deserialize)]
struct WikiPage {
    pageid: u64,
    title: String,
    #[serde(default)]
    index: usize,
    #[serde(default)]
    imageinfo: Vec<WikiImageInfo>,
}

#[derive(Debug, Deserialize)]
struct WikiImageInfo {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    mime: Option<String>,
    #[serde(default)]
    extmetadata: HashMap<String, WikiMetaValue>,
}

#[derive(Debug, Deserialize)]
struct WikiMetaValue {
    #[serde(default)]
    value: Option<serde_json::Value>,
}

/// Queries Wikimedia Commons for open-licensed audio recordings (`.flac`, `.ogg`, `.wav`, `.mp3`).
pub async fn search(client: &Client, query: &str, lossless_only: bool, limit: usize) -> Result<Vec<OnlineItem>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let gsrsearch = format!("filetype:audio {trimmed}");
    let gsrlimit = limit.clamp(1, 20).to_string();
    let resp = client
        .get(ENDPOINT)
        .timeout(SEARCH_TIMEOUT)
        .query(&[
            ("action", "query"),
            ("generator", "search"),
            ("gsrnamespace", "6"),
            ("gsrsearch", gsrsearch.as_str()),
            ("gsrlimit", gsrlimit.as_str()),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|mime|extmetadata"),
            ("format", "json"),
        ])
        .send()
        .await?
        .error_for_status()?;
    let bytes = read_body_bounded(resp, MAX_WIKI_JSON_BYTES).await?;
    let body = String::from_utf8_lossy(&bytes);
    parse_search_json(&body, lossless_only)
}

/// Parses Wikimedia Commons `action=query` JSON into [`OnlineItem`] direct-download tracks.
pub fn parse_search_json(raw: &str, lossless_only: bool) -> Result<Vec<OnlineItem>> {
    let env: WikiEnvelope = serde_json::from_str(raw)?;
    let Some(q) = env.query else { return Ok(Vec::new()) };
    let mut pages: Vec<WikiPage> = q.pages.into_values().collect();
    pages.sort_by_key(|p| p.index);

    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        let Some(info) = page.imageinfo.into_iter().next() else { continue };
        let Some(url) = info.url.filter(|u| validate_allowed_url(u).is_ok()) else { continue };
        let Some(format) = detect_format(&page.title, info.mime.as_deref()) else { continue };
        if lossless_only && !format.is_lossless() {
            continue;
        }
        let title = clean_file_title(&page.title);
        let artist = meta_text(&info.extmetadata, "Artist").or_else(|| meta_text(&info.extmetadata, "Credit")).unwrap_or_else(|| "Wikimedia Commons".into());
        let license_label = meta_text(&info.extmetadata, "LicenseShortName").unwrap_or_else(|| "Public Domain".into());
        let license_url = meta_text(&info.extmetadata, "LicenseUrl");
        let attribution = meta_text(&info.extmetadata, "Attribution");

        out.push(OnlineItem {
            id: format!("wm:{}", page.pageid),
            source: OnlineSource::Wikimedia,
            is_release: false,
            title,
            artist,
            album: "Wikimedia Commons".into(),
            genre: "Classical & Archive".into(),
            duration_sec: info.duration.filter(|&d| d.is_finite() && d > 0.0),
            format,
            file_size_bytes: info.size,
            license: OnlineLicense { label: license_label, url: license_url, attribution },
            cover_url: None,
            download_url: Some(url.clone()),
            preview_url: Some(url),
            ia_identifier: None,
        });
    }
    Ok(out)
}

fn detect_format(title: &str, mime: Option<&str>) -> Option<AudioFormat> {
    let ext = title.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let m = mime.unwrap_or("").to_ascii_lowercase();
    if ext == "flac" || m.contains("flac") {
        Some(AudioFormat::Flac)
    } else if ext == "wav" || m.contains("wav") {
        Some(AudioFormat::Wav)
    } else if ext == "ogg" || ext == "oga" || m.contains("ogg") {
        Some(AudioFormat::Ogg)
    } else if ext == "mp3" || m.contains("mpeg") {
        Some(AudioFormat::Mp3)
    } else {
        None
    }
}

fn clean_file_title(raw: &str) -> String {
    let no_prefix = raw.strip_prefix("File:").unwrap_or(raw);
    let no_ext = match no_prefix.rfind('.') {
        Some(dot) => &no_prefix[..dot],
        None => no_prefix,
    };
    no_ext.replace('_', " ").trim().to_string()
}

fn meta_text(map: &HashMap<String, WikiMetaValue>, key: &str) -> Option<String> {
    let raw = map.get(key)?.value.as_ref()?;
    let s = match raw {
        serde_json::Value::String(v) => v.as_str(),
        _ => return None,
    };
    let stripped = strip_html(s);
    let cleaned = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Strips basic HTML tags and decodes common entities from Wikimedia `extmetadata` fields.
#[must_use]
pub fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}
