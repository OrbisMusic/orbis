use super::identity::album_track_match;
use super::merge::{apply_online_track, stamp_ai_track};
use super::{now_unix, run_json_llm, year_of};
use crate::Error;
use crate::ai_engine::DetectedCli;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::metadata_online::{MatchHints, OnlineRelease, download_image, lookup_release, lookup_track, lookup_track_acoustic};
use crate::metadata_parse::{clean_json_slice, fallback_track_metadata, finalize_track_meta, parse_track_metadata_json};
use orbis_types::{AiEngineConfig, AlbumMetadata, MatchConfidence, OnlineTrackInfo, Track, TrackMetadata, format_clock};
use serde_json::Value;
use std::path::Path;

#[allow(clippy::too_many_arguments)]
pub async fn generate_track_metadata(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    track: &Track,
    local_lyrics: Option<(String, String)>,
    media_dir: &Path,
    album: Option<&AlbumMetadata>,
    acoustid_keys: Option<&crate::keychain::AcoustIdKeys>,
) -> crate::Result<TrackMetadata> {
    let lyrics_fut = async {
        match local_lyrics {
            Some(found) => Some(found),
            None => fetch_lrclib_lyrics(&track.artist, &track.title, &track.album, track.duration).await,
        }
    };
    let online_fut = async {
        if let Some((ot, rel, conf)) = album.and_then(|a| album_track_match(a, &track.id)) {
            let cover = album.and_then(|a| a.cover_path.clone()).map(std::path::PathBuf::from);
            return Some((ot, rel, cover, conf));
        }
        // The sound itself beats tags that may be wrong (rips, "Track 01"); tags are the fallback.
        let heard = match acoustid_keys {
            Some(keys) => lookup_track_acoustic(&track.audio_path, track.duration, keys).await,
            None => None,
        };
        let (ot, rel, conf) = match heard {
            Some((ot, rel)) => (ot, rel, MatchConfidence::Fingerprint),
            None => {
                let (ot, rel) = lookup_track(&track.artist, &track.title).await?;
                (ot, rel, MatchConfidence::Text)
            }
        };
        let cover = fetch_cover(&rel, track, &orbis_types::OrbisPaths::from_root(media_dir).covers).await;
        Some((ot, rel, cover, conf))
    };
    let (real_lyrics, online) = tokio::join!(lyrics_fut, online_fut);
    let lyrics_hint = if real_lyrics.is_none() {
        "If vocal and you know accurate lyrics, set \"lyrics_lrc\" in synced LRC ([mm:ss.xx] line); else null."
    } else {
        "Set \"lyrics_lrc\": null (verified lyrics already attached)."
    };
    let system = "You are a concise audiophile musicologist and lyric archivist. Return ONLY one valid JSON object in English (keep original language for lyrics_lrc) with no prose outside JSON. Answer directly without calling any external tools, web search, file reads, or MCP servers.";
    let prompt = format!(
        "Title: {}\nArtist: {}\nAlbum: {}\nGenre: {}\nDuration: {} ({:.0}s)\nFormat: {} {}-bit/{:.1}kHz\n{lyrics_hint}\nTags on rips often hold an uploader name or \"Artist - Title\" in the title: in \"identified\", give the real recording artist, song title and its original album as you know them, or null. Set \"track_number\"/\"disc_number\" to its position on that album, or null if unsure. If the artist is a group, list every member who plays on it in \"performers\" with their role and instrument.\n\nReturn STRICT JSON:\n{{\"identified\":{{\"artist\":\"...\",\"title\":\"...\",\"album\":\"...\"}},\"track_number\":1,\"disc_number\":1,\"release_year\":2024,\"genre\":\"...\",\"subgenres\":[\"...\"],\"moods\":[\"...\"],\"bpm\":118.0,\"musical_key\":\"A minor\",\"energy\":65,\"language\":\"English\",\"is_instrumental\":false,\"composers\":[\"...\"],\"lyricists\":[\"...\"],\"producers\":[\"...\"],\"performers\":[{{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}}],\"instrumentation\":[\"...\"],\"time_signature\":\"4/4\",\"lyrical_themes\":[],\"featured_artists\":[],\"arrangers\":[],\"original_artist\":null,\"sonic_profile\":\"Concise 1-2 sentence sonic profile.\",\"liner_notes\":\"Concise 1-2 sentence liner notes.\",\"lyrics_lrc\":null}}",
        track.title,
        track.artist,
        track.album,
        track.genre,
        format_clock(track.duration),
        track.duration,
        track.format,
        track.bit_depth,
        f64::from(track.sample_rate) / 1000.0
    );
    let mut ident = None;
    let meta = match run_json_llm(cfg, clis, system, &prompt).await {
        Some((backend, Ok(raw))) => {
            ident = ai_identity(&raw);
            let mut parsed =
                parse_track_metadata_json(&raw).map_err(|source| Error::ParseMetadata { what: "track metadata", backend: backend.clone(), source })?;
            parsed.generated_by = backend;
            stamp_ai_track(&mut parsed);
            parsed
        }
        Some((backend, Err(err))) => {
            if real_lyrics.is_some() {
                fallback_track_metadata(track, &format!("LRCLIB ({backend} unavailable)"))
            } else {
                return Err(Error::Backend { backend, source: Box::new(err) });
            }
        }
        None => fallback_track_metadata(
            track,
            if real_lyrics.is_some() {
                "Local + LRCLIB"
            } else if online.is_some() {
                "Online catalog"
            } else {
                "Local Audio Inspector"
            },
        ),
    };
    let mut meta = finalize_track_meta(meta, track, real_lyrics, now_unix());
    // The AI numbers the track on the album it recognised: keep that only when it is this file's album.
    if !ident.as_ref().and_then(|i| i.2.as_deref()).is_some_and(|a| a.trim().to_lowercase() == track.album.trim().to_lowercase()) {
        (meta.track_number, meta.disc_number) = (None, None);
    }
    let covers = orbis_types::OrbisPaths::from_root(media_dir).covers;
    let mut online = online;
    // Raw tags missed: retry the catalog with the recording the AI recognised.
    if online.is_none()
        && let Some((a, t, _)) = &ident
        && !(a.eq_ignore_ascii_case(&track.artist) && t.eq_ignore_ascii_case(&track.title))
        && let Some((ot, rel)) = lookup_track(a, t).await
    {
        let cover = fetch_cover(&rel, track, &covers).await;
        online = Some((ot, rel, cover, MatchConfidence::AiAssisted));
    }
    if track.cover_path.is_none() && online.as_ref().is_none_or(|o| o.2.is_none()) {
        let mut albums: Vec<(String, String)> = Vec::new();
        if let Some((_, rel, ..)) = &online {
            albums.push((rel.artist.clone(), rel.album_title.clone()));
        }
        if let Some((a, _, Some(al))) = &ident {
            albums.push((a.clone(), al.clone()));
        }
        albums.push((track.artist.clone(), track.album.clone()));
        let rescued = find_album_cover(&albums, &covers).await;
        match (&mut online, rescued) {
            (Some(o), Some(c)) => o.2 = Some(c),
            (None, Some(c)) => meta.cover_path = Some(c.to_string_lossy().into_owned()),
            _ => {}
        }
    }
    if let Some((ot, rel, cover, conf)) = online {
        meta.match_confidence = Some(conf);
        let info = OnlineTrackInfo {
            track_id: track.id.clone(),
            title: ot.title.clone(),
            track_number: ot.track_number,
            disc_number: ot.disc_number,
            isrc: ot.isrc.clone(),
        };
        apply_online_track(&mut meta, &info, Some(rel.source));
        meta.canonical_album = Some(rel.album_title.clone());
        let src = rel.source.to_lowercase();
        if let Some(y) = rel.release_date.as_deref().and_then(year_of) {
            meta.release_year = Some(y);
            meta.field_sources.insert("release_year".into(), src.clone());
        }
        if meta.genre.is_none() && rel.genre.is_some() {
            meta.genre = rel.genre.clone();
            meta.field_sources.insert("genre".into(), src);
        }
        meta.cover_path = cover.map(|p| p.to_string_lossy().into_owned());
    } else if let Some((_, title, _)) = &ident {
        meta.canonical_title = Some(title.clone());
    }
    if let Some((disc, n)) = track.file_position() {
        (meta.track_number, meta.disc_number) = (Some(n), disc.or(meta.disc_number));
        meta.field_sources.insert("track_number".into(), "tags".into());
    }
    Ok(meta)
}

/// The recording the AI recognised: (artist, title, album). Rip tags are often uploader names.
pub(super) fn ai_identity(raw: &str) -> Option<(String, String, Option<String>)> {
    let v: Value = serde_json::from_str(clean_json_slice(raw)).ok()?;
    let field =
        |k: &str| v.pointer(&format!("/identified/{k}")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && *s != "...").map(str::to_string);
    Some((field("artist")?, field("title")?, field("album")))
}

/// Downloads the release cover unless the file already carries embedded art.
async fn fetch_cover(rel: &OnlineRelease, track: &Track, dir: &Path) -> Option<std::path::PathBuf> {
    match rel.cover_url.as_deref() {
        Some(url) if track.cover_path.is_none() => download_image(url, dir).await,
        _ => None,
    }
}

/// First cover found across candidate (artist, album) releases, skipping blanks and repeats.
async fn find_album_cover(candidates: &[(String, String)], dir: &Path) -> Option<std::path::PathBuf> {
    let mut seen = std::collections::HashSet::new();
    for (artist, album) in candidates {
        if album.trim().is_empty() || !seen.insert((artist.to_lowercase(), album.to_lowercase())) {
            continue;
        }
        if let Some(url) = lookup_release(artist, album, &MatchHints::default()).await.and_then(|r| r.cover_url)
            && let Some(p) = download_image(&url, dir).await
        {
            return Some(p);
        }
    }
    None
}
