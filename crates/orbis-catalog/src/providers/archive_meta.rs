//! Internet Archive `/metadata/{identifier}` release tracklist parser pairing lossless masters with light previews.

use super::archive::de_opt_first_string;
use crate::Result;
use crate::security::{encode_url_path, read_body_bounded, validate_allowed_url};
use crate::types::{AudioFormat, ReleaseTrack};
use reqwest::Client;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

const META_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_META_JSON_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct IaMetaEnvelope {
    #[serde(default)]
    metadata: IaItemMeta,
    #[serde(default)]
    files: Vec<IaFileEntry>,
}

#[derive(Debug, Default, Deserialize)]
struct IaItemMeta {
    #[serde(default, deserialize_with = "de_opt_first_string")]
    title: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    creator: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    genre: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IaFileEntry {
    name: String,
    #[serde(default)]
    format: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    title: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    artist: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    creator: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    album: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    genre: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    track: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    length: Option<String>,
    #[serde(default, deserialize_with = "de_opt_first_string")]
    size: Option<String>,
}

/// Fetches and deduplicates playable tracks inside an Internet Archive release.
pub async fn fetch_release_tracks(client: &Client, identifier: &str) -> Result<Vec<ReleaseTrack>> {
    let url_str = format!("https://archive.org/metadata/{}", encode_url_path(identifier));
    let url = validate_allowed_url(&url_str)?;
    let resp = client.get(url).timeout(META_TIMEOUT).send().await?.error_for_status()?;
    let bytes = read_body_bounded(resp, MAX_META_JSON_BYTES).await?;
    let body = String::from_utf8_lossy(&bytes);
    parse_release_metadata(&body, identifier)
}

/// Parses `/metadata/{identifier}` JSON, picking the best master per stem and pairing a lightweight preview URL.
pub fn parse_release_metadata(raw: &str, identifier: &str) -> Result<Vec<ReleaseTrack>> {
    let env: IaMetaEnvelope = serde_json::from_str(raw)?;
    let id_enc = encode_url_path(identifier);
    let fallback_album = env.metadata.title.unwrap_or_else(|| identifier.to_string());
    let fallback_artist = env.metadata.creator.unwrap_or_else(|| "Internet Archive".into());
    let fallback_genre = env.metadata.genre.unwrap_or_default();

    let mut groups: BTreeMap<String, Vec<(AudioFormat, &IaFileEntry)>> = BTreeMap::new();
    for file in &env.files {
        if let Some(fmt) = classify_file_format(&file.name, file.format.as_deref()) {
            let stem = file_stem_key(&file.name);
            groups.entry(stem).or_default().push((fmt, file));
        }
    }

    let mut tracks = Vec::with_capacity(groups.len());
    for (idx, (stem, mut variants)) in groups.into_iter().enumerate() {
        variants.sort_by_key(|a| std::cmp::Reverse(a.0.quality_rank()));
        let (best_fmt, best) = variants[0].clone();
        let (preview_fmt, preview_entry) = variants
            .iter()
            .rev()
            .find(|(f, _)| matches!(f, AudioFormat::Mp3 | AudioFormat::Ogg))
            .map(|(f, e)| (f.clone(), *e))
            .unwrap_or_else(|| (best_fmt.clone(), best));

        let dl_url = format!("https://archive.org/download/{id_enc}/{}", encode_url_path(&best.name));
        let prev_url = format!("https://archive.org/download/{id_enc}/{}", encode_url_path(&preview_entry.name));
        let title = best
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| stem.rsplit('/').next().unwrap_or(&stem).replace(['_', '-'], " "));
        let artist = best
            .artist
            .as_deref()
            .or(best.creator.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| fallback_artist.clone());
        let album = best.album.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| fallback_album.clone());
        let genre = best.genre.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| fallback_genre.clone());
        let track_num = best.track.as_deref().and_then(parse_track_num).or(Some((idx + 1) as u16));

        tracks.push(ReleaseTrack {
            id: format!("ia:{identifier}:{}", best.name),
            track_num,
            title,
            artist,
            album,
            genre,
            duration_sec: best.length.as_deref().and_then(parse_duration_str),
            format: best_fmt,
            preview_format: preview_fmt,
            file_size_bytes: best.size.as_deref().and_then(|s| s.trim().parse::<u64>().ok()),
            download_url: dl_url,
            preview_url: prev_url,
        });
    }
    tracks.sort_by_key(|t| t.track_num.unwrap_or(u16::MAX));
    Ok(tracks)
}

fn classify_file_format(name: &str, fmt: Option<&str>) -> Option<AudioFormat> {
    let low_fmt = fmt.unwrap_or("").to_ascii_lowercase();
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "flac" => Some(if low_fmt.contains("24") { AudioFormat::Flac24 } else { AudioFormat::Flac }),
        "wav" => Some(AudioFormat::Wav),
        "ogg" => Some(AudioFormat::Ogg),
        "mp3" => Some(AudioFormat::Mp3),
        _ => None,
    }
}

fn file_stem_key(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) => name[..dot].to_ascii_lowercase(),
        None => name.to_ascii_lowercase(),
    }
}

fn parse_track_num(raw: &str) -> Option<u16> {
    raw.split('/').next()?.trim().parse::<u16>().ok()
}

fn parse_duration_str(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if let Ok(v) = s.parse::<f64>()
        && v.is_finite()
        && v > 0.0
    {
        return Some(v);
    }
    let parts: Vec<f64> = s.split(':').filter_map(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [m, sec] => Some(m * 60.0 + sec),
        [h, m, sec] => Some(h * 3600.0 + m * 60.0 + sec),
        _ => None,
    }
}
