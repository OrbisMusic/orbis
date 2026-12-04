//! Internet Archive (`archive.org`) open-licensed audio & lossless FLAC release search provider.

use crate::Result;
use crate::security::{encode_url_path, read_body_bounded};
use crate::types::{AudioFormat, OnlineItem, OnlineLicense, OnlineSource};
use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const MAX_SEARCH_JSON_BYTES: usize = 8 * 1024 * 1024;

pub use super::archive_meta::{fetch_release_tracks, parse_release_metadata};

const SEARCH_ENDPOINT: &str = "https://archive.org/advancedsearch.php";
const SEARCH_TIMEOUT: Duration = Duration::from_secs(7);

#[derive(Debug, Deserialize)]
struct IaSearchEnvelope {
    #[serde(default)]
    response: IaSearchResponse,
}

#[derive(Debug, Default, Deserialize)]
struct IaSearchResponse {
    #[serde(default)]
    docs: Vec<IaDoc>,
}

#[derive(Debug, Deserialize)]
struct IaDoc {
    identifier: String,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    title: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    creator: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    licenseurl: Option<String>,
    #[serde(default, deserialize_with = "de_string_vec")]
    collection: Vec<String>,
    #[serde(default, deserialize_with = "de_string_vec")]
    format: Vec<String>,
}

/// Searches Internet Archive music collections (`etree`, `netlabels`, `audio_music`, `musopen`).
pub async fn search(client: &Client, query: &str, lossless_only: bool, limit: usize) -> Result<Vec<OnlineItem>> {
    let safe_q: String = query.chars().map(|c| if c.is_alphanumeric() || c.is_whitespace() || c == '-' { c } else { ' ' }).collect();
    let trimmed = safe_q.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let fmt_clause = if lossless_only { r#" AND (format:Flac OR format:"24bit Flac" OR format:Wave)"# } else { "" };
    let solr =
        format!("mediatype:audio AND (collection:etree OR collection:netlabels OR collection:audio_music OR collection:musopen){fmt_clause} AND ({trimmed})");
    let rows = limit.clamp(1, 24).to_string();
    let resp = client
        .get(SEARCH_ENDPOINT)
        .timeout(SEARCH_TIMEOUT)
        .query(&[
            ("q", solr.as_str()),
            ("fl[]", "identifier"),
            ("fl[]", "title"),
            ("fl[]", "creator"),
            ("fl[]", "licenseurl"),
            ("fl[]", "collection"),
            ("fl[]", "format"),
            ("sort[]", "downloads desc"),
            ("rows", rows.as_str()),
            ("output", "json"),
        ])
        .send()
        .await?
        .error_for_status()?;
    let bytes = read_body_bounded(resp, MAX_SEARCH_JSON_BYTES).await?;
    let body = String::from_utf8_lossy(&bytes);
    parse_search_json(&body, lossless_only)
}

/// Parses Internet Archive `advancedsearch.php` JSON into [`OnlineItem`] release cards.
pub fn parse_search_json(raw: &str, lossless_only: bool) -> Result<Vec<OnlineItem>> {
    let env: IaSearchEnvelope = serde_json::from_str(raw)?;
    let mut out = Vec::with_capacity(env.response.docs.len());
    for doc in env.response.docs {
        let fmt = best_item_format(&doc.format);
        if lossless_only && !fmt.is_lossless() {
            continue;
        }
        let id_enc = encode_url_path(&doc.identifier);
        let title = doc.title.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| doc.identifier.clone());
        let artist = doc.creator.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Internet Archive".into());
        let genre = infer_genre(&doc.collection);
        let license = normalize_license(doc.licenseurl.as_deref(), &doc.collection);
        out.push(OnlineItem {
            id: format!("ia:{}", doc.identifier),
            source: OnlineSource::InternetArchive,
            is_release: true,
            title: title.clone(),
            artist,
            album: title,
            genre,
            duration_sec: None,
            format: fmt,
            file_size_bytes: None,
            license,
            cover_url: Some(format!("https://archive.org/services/img/{id_enc}")),
            download_url: None,
            preview_url: None,
            ia_identifier: Some(doc.identifier),
        });
    }
    Ok(out)
}

fn best_item_format(formats: &[String]) -> AudioFormat {
    let mut best = AudioFormat::Mp3;
    for raw in formats {
        let low = raw.to_ascii_lowercase();
        let candidate = if low.contains("24bit flac") || low.contains("24-bit flac") {
            AudioFormat::Flac24
        } else if low.contains("flac") {
            AudioFormat::Flac
        } else if low.contains("wave") || low == "wav" {
            AudioFormat::Wav
        } else if low.contains("ogg") {
            AudioFormat::Ogg
        } else if low.contains("mp3") {
            AudioFormat::Mp3
        } else {
            continue;
        };
        if candidate.quality_rank() > best.quality_rank() {
            best = candidate;
        }
    }
    best
}

fn infer_genre(collections: &[String]) -> String {
    if collections.iter().any(|c| c.eq_ignore_ascii_case("etree")) {
        "Live Concert".into()
    } else if collections.iter().any(|c| c.eq_ignore_ascii_case("musopen")) {
        "Classical".into()
    } else if collections.iter().any(|c| c.eq_ignore_ascii_case("netlabels")) {
        "Netlabel".into()
    } else {
        "Archive Audio".into()
    }
}

fn normalize_license(url: Option<&str>, collections: &[String]) -> OnlineLicense {
    let u = url.map(str::trim).filter(|s| !s.is_empty());
    let label = match u {
        Some(raw) => {
            let low = raw.to_ascii_lowercase();
            if low.contains("publicdomain/zero") || low.contains("cc0") {
                "CC0".into()
            } else if low.contains("publicdomain") {
                "Public Domain".into()
            } else if let Some(rest) = low.split("/licenses/").nth(1) {
                let mut segs = rest.split('/').filter(|s| !s.is_empty());
                let kind = segs.next().unwrap_or("by").to_ascii_uppercase();
                let ver = segs.next().unwrap_or("");
                if ver.is_empty() { format!("CC {kind}") } else { format!("CC {kind} {ver}") }
            } else {
                "Open License".into()
            }
        }
        None if collections.iter().any(|c| c.eq_ignore_ascii_case("etree")) => "Live Archive".into(),
        None => "Open Archive".into(),
    };
    OnlineLicense { label, url: u.map(str::to_string), attribution: None }
}

pub(super) fn de_opt_first_string<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::String(s)) => Some(s),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        Some(serde_json::Value::Array(arr)) => arr.into_iter().find_map(|el| match el {
            serde_json::Value::String(s) => Some(s),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        }),
        _ => None,
    })
}

fn de_string_vec<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Vec<String>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::String(s)) => vec![s],
        Some(serde_json::Value::Array(arr)) => arr.into_iter().filter_map(|el| el.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    })
}
