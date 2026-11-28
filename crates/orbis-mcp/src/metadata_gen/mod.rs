use crate::ai_engine::DetectedCli;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::sonic_assistant::extract_json_object;
use orbis_types::{AiEngineConfig, AlbumMetadata, Track, TrackMetadata, format_clock, parse_lrc};
use std::time::{SystemTime, UNIX_EPOCH};

mod fallback;
mod llm;
use fallback::{fallback_album_metadata, fallback_track_metadata};
use llm::run_json_llm;

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn clean_json_slice(raw: &str) -> &str {
    let s = raw.trim();
    let unfenced = if let Some(rest) = s.strip_prefix("```json") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else if let Some(rest) = s.strip_prefix("```") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else {
        s
    };
    extract_json_object(unfenced)
}

pub fn parse_album_metadata_json(raw: &str) -> Result<AlbumMetadata, String> {
    serde_json::from_str::<AlbumMetadata>(clean_json_slice(raw)).map_err(|e| e.to_string())
}

pub fn parse_track_metadata_json(raw: &str) -> Result<TrackMetadata, String> {
    serde_json::from_str::<TrackMetadata>(clean_json_slice(raw)).map_err(|e| e.to_string())
}

/// Generates a comprehensive, audiophile-grade album metadata dossier via the active AI engine.
pub async fn generate_album_metadata(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    cluster_key: &str,
    tracks: &[Track],
) -> Result<AlbumMetadata, String> {
    let Some(lead) = tracks.first() else {
        return Err("Album has no tracks".into());
    };
    let tracklist = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "{}. {} ({}, {} {}-bit/{:.1}kHz)",
                i + 1,
                t.title,
                format_clock(t.duration),
                t.format,
                t.bit_depth,
                f64::from(t.sample_rate) / 1000.0
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let system = "You are an encyclopedic audiophile musicologist and mastering archivist. \
        Return ONLY one valid JSON object with no markdown prose outside JSON. All fields must be in English, accurate, richly detailed, and never invent false historical facts if the release is obscure or private (describe sonic/stylistic qualities thoughtfully instead).";
    let prompt = format!(
        "Generate comprehensive audiophile metadata for this album:\n\
         Album: {}\nArtist: {}\nGenre Tag: {}\nFormat: {} {}-bit / {:.1} kHz\nTracks:\n{tracklist}\n\n\
         Return STRICT JSON matching this exact schema:\n\
         {{\"release_date\":\"YYYY-MM-DD or YYYY\",\"record_label\":\"...\",\"catalog_number\":\"...\",\"country\":\"...\",\
         \"recording_studio\":\"...\",\"edition_notes\":\"...\",\"genres\":[\"...\"],\"styles\":[\"...\"],\"moods\":[\"...\"],\
         \"producers\":[\"...\"],\"engineers\":[\"...\"],\"personnel\":[{{\"name\":\"...\",\"role\":\"...\",\"instrument\":\"...\"}}],\
         \"review_summary\":\"Detailed 2-paragraph editorial album review and liner notes.\",\
         \"production_notes\":\"Detailed mastering, mixing, dynamic range, and acoustic presentation notes.\",\
         \"highlights\":[\"Key listening highlight 1\",\"Key listening highlight 2\",\"Key listening highlight 3\"],\
         \"similar_artists\":[\"Artist 1\",\"Artist 2\",\"Artist 3\",\"Artist 4\"]}}",
        lead.album,
        lead.artist,
        lead.genre,
        lead.format,
        lead.bit_depth,
        f64::from(lead.sample_rate) / 1000.0
    );

    let mut meta = match run_json_llm(cfg, clis, system, &prompt).await {
        Some((backend, Ok(raw))) => {
            let mut parsed = parse_album_metadata_json(&raw)
                .map_err(|e| format!("Failed to parse album metadata JSON from {backend}: {e}"))?;
            parsed.generated_by = backend;
            parsed
        }
        Some((backend, Err(err))) => return Err(format!("{backend}: {err}")),
        None => fallback_album_metadata(tracks),
    };
    meta.cluster_key = cluster_key.to_string();
    meta.album_title = lead.album.clone();
    meta.artist = lead.artist.clone();
    if meta.genres.is_empty() && !lead.genre.trim().is_empty() {
        meta.genres.push(lead.genre.clone());
    }
    meta.updated_at_unix = now_unix();
    Ok(meta)
}

/// Generates comprehensive track metadata AND resolves synced karaoke lyrics (Local -> LRCLIB -> AI).
pub async fn generate_track_metadata(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    track: &Track,
    local_lyrics: Option<(String, String)>,
) -> Result<TrackMetadata, String> {
    let real_lyrics = match local_lyrics {
        Some(found) => Some(found),
        None => {
            fetch_lrclib_lyrics(&track.artist, &track.title, &track.album, track.duration).await
        }
    };
    let need_ai_lyrics = real_lyrics.is_none();
    let lyrics_instruction = if need_ai_lyrics {
        "If this is a known vocal song and you know its lyrics accurately, include \"lyrics_lrc\" in standard synced LRC format ([mm:ss.xx] line) spanning its duration; if instrumental or lyrics are unknown, set \"lyrics_lrc\": null."
    } else {
        "Set \"lyrics_lrc\": null (verified lyrics are already attached from local/LRCLIB source)."
    };
    let system = "You are an audiophile musicologist, sound engineer, and lyric archivist. \
        Return ONLY one valid JSON object with no prose outside JSON. All editorial fields must be detailed and in English (keep original song language for lyrics_lrc if provided).";
    let prompt = format!(
        "Generate comprehensive metadata for this track:\n\
         Title: {}\nArtist: {}\nAlbum: {}\nGenre Tag: {}\nDuration: {} ({:.0}s)\nFormat: {} {}-bit / {:.1} kHz\n\n\
         {lyrics_instruction}\n\n\
         Return STRICT JSON matching this exact schema:\n\
         {{\"release_year\":2024,\"genre\":\"Primary Genre\",\"subgenres\":[\"Subgenre 1\",\"Subgenre 2\"],\
         \"moods\":[\"Mood 1\",\"Mood 2\",\"Mood 3\"],\"bpm\":118.0,\"musical_key\":\"A minor\",\"energy\":65,\
         \"language\":\"English\",\"is_instrumental\":false,\
         \"composers\":[\"...\"],\"lyricists\":[\"...\"],\"producers\":[\"...\"],\
         \"performers\":[{{\"name\":\"...\",\"role\":\"...\",\"instrument\":\"...\"}}],\
         \"instrumentation\":[\"Instrument 1\",\"Instrument 2\",\"Instrument 3\"],\
         \"sonic_profile\":\"Detailed soundstage, timbre, dynamic range, and frequency balance profile.\",\
         \"liner_notes\":\"Detailed editorial liner notes covering arrangement, context, and musical highlights.\",\
         \"lyrics_lrc\":null}}",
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

    let mut meta = match run_json_llm(cfg, clis, system, &prompt).await {
        Some((backend, Ok(raw))) => {
            let mut parsed = parse_track_metadata_json(&raw)
                .map_err(|e| format!("Failed to parse track metadata JSON from {backend}: {e}"))?;
            parsed.generated_by = backend;
            parsed
        }
        Some((backend, Err(err))) => {
            if real_lyrics.is_some() {
                fallback_track_metadata(track, &format!("LRCLIB ({backend} unavailable)"))
            } else {
                return Err(format!("{backend}: {err}"));
            }
        }
        None => fallback_track_metadata(
            track,
            if real_lyrics.is_some() {
                "Local + LRCLIB"
            } else {
                "Local Audio Inspector"
            },
        ),
    };

    meta.track_id = track.id.clone();
    meta.title = track.title.clone();
    meta.artist = track.artist.clone();
    meta.album = track.album.clone();
    if let Some(bpm) = meta.bpm {
        meta.bpm = Some(bpm.clamp(20.0, 300.0));
    }
    if let Some(e) = meta.energy {
        meta.energy = Some(e.min(100));
    }

    if let Some((text, src)) = real_lyrics {
        meta.lyrics_lrc = Some(text);
        meta.lyrics_source = Some(src);
        meta.is_instrumental = false;
    } else if let Some(ref lrc) = meta.lyrics_lrc
        && !lrc.trim().is_empty()
    {
        let parsed = parse_lrc(lrc);
        meta.lyrics_source = Some(if parsed.synced {
            "AI Synced LRC".into()
        } else {
            "AI Lyrics".into()
        });
    } else {
        meta.lyrics_lrc = None;
        meta.lyrics_source = None;
    }
    meta.updated_at_unix = now_unix();
    Ok(meta)
}
