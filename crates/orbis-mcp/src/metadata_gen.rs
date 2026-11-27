use crate::ai_cli_runner::call_cli_text;
use crate::ai_engine::{
    ActiveBackend, DetectedCli, resolve_active_backend, resolve_provider_key, validate_api_endpoint,
};
use crate::ai_runtime::extract_provider_text;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::sonic_assistant::extract_json_object;
use orbis_types::{
    AiApiProvider, AiEngineConfig, AiEngineMode, AlbumMetadata, Track, TrackMetadata, format_clock,
    parse_lrc,
};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn call_metadata_api(
    provider: AiApiProvider, endpoint: &str, model: &str, api_key: Option<&str>,
    system: &str, user_prompt: &str, timeout: Duration,
) -> Result<String, String> {
    let url = validate_api_endpoint(endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic || url.path().trim_end_matches('/').ends_with("/messages");
    let client = reqwest::Client::builder().timeout(timeout).build().map_err(|e| e.to_string())?;
    let mut req = client.post(url);
    if is_anthropic {
        let key = api_key.ok_or_else(|| "Missing Anthropic API key".to_string())?;
        req = req.header("x-api-key", key).header("anthropic-version", "2023-06-01").json(&json!({
            "model": model, "max_tokens": 3072, "system": system,
            "messages": [{ "role": "user", "content": user_prompt }]
        }));
    } else {
        if let Some(key) = api_key { req = req.bearer_auth(key); }
        req = req.json(&json!({
            "model": model, "temperature": 0.25, "max_tokens": 3072,
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user_prompt }]
        }));
    }
    let resp = req.send().await.map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let raw = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&raw).ok()
            .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| "request rejected".into());
        return Err(format!("{} HTTP {}: {detail}", provider.label(), status.as_u16()));
    }
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid API JSON: {e}"))?;
    extract_provider_text(&val, is_anthropic).ok_or_else(|| format!("{} returned empty text", provider.label()))
}

async fn run_json_llm(cfg: &AiEngineConfig, clis: &[DetectedCli], system: &str, prompt: &str) -> Option<(String, Result<String, String>)> {
    let key_pair = resolve_provider_key(cfg.api_provider);
    let active = resolve_active_backend(cfg, clis, key_pair.is_some());
    let mut primary_err = None;

    if let ActiveBackend::Cli(kind) = active
        && let Some(bin) = clis.iter().find(|c| c.kind == kind).and_then(|c| c.binary_path.clone())
    {
        let full = format!("{system}\n\n{prompt}");
        let pref = cfg.cli_model(kind).cloned();
        let res = tokio::task::spawn_blocking(move || call_cli_text(kind, &bin, &full, pref.as_ref()))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
        match res {
            Ok(out) => return Some((kind.label().into(), Ok(out))),
            Err(err) if cfg.mode == AiEngineMode::Cli => return Some((kind.label().into(), Err(err))),
            Err(err) => primary_err = Some((kind.label().into(), err)),
        }
    }
    if matches!(active, ActiveBackend::Api(_)) || (cfg.mode == AiEngineMode::Auto && key_pair.is_some()) {
        let key = key_pair.as_ref().map(|(k, _)| k.as_str());
        let res = call_metadata_api(cfg.api_provider, cfg.effective_endpoint(), cfg.effective_model(), key, system, prompt, Duration::from_secs(45)).await;
        return Some((cfg.api_provider.label().into(), res));
    }
    if cfg.mode == AiEngineMode::Auto {
        let res = call_metadata_api(AiApiProvider::Custom, AiApiProvider::Custom.default_endpoint(), AiApiProvider::Custom.default_model(), None, system, prompt, Duration::from_secs(6)).await;
        if res.is_ok() { return Some(("Local LLM".into(), res)); }
    }
    primary_err.map(|(l, e)| (l, Err(e)))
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
    cfg: &AiEngineConfig, clis: &[DetectedCli], cluster_key: &str, tracks: &[Track],
) -> Result<AlbumMetadata, String> {
    let Some(lead) = tracks.first() else { return Err("Album has no tracks".into()); };
    let tracklist = tracks.iter().enumerate()
        .map(|(i, t)| format!("{}. {} ({}, {} {}-bit/{:.1}kHz)", i + 1, t.title, format_clock(t.duration), t.format, t.bit_depth, f64::from(t.sample_rate) / 1000.0))
        .collect::<Vec<_>>().join("\n");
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
        lead.album, lead.artist, lead.genre, lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0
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
    cfg: &AiEngineConfig, clis: &[DetectedCli], track: &Track, local_lyrics: Option<(String, String)>,
) -> Result<TrackMetadata, String> {
    let real_lyrics = match local_lyrics {
        Some(found) => Some(found),
        None => fetch_lrclib_lyrics(&track.artist, &track.title, &track.album, track.duration).await,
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
        track.title, track.artist, track.album, track.genre, format_clock(track.duration),
        track.duration, track.format, track.bit_depth, f64::from(track.sample_rate) / 1000.0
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
        None => fallback_track_metadata(track, if real_lyrics.is_some() { "Local + LRCLIB" } else { "Local Audio Inspector" }),
    };

    meta.track_id = track.id.clone();
    meta.title = track.title.clone();
    meta.artist = track.artist.clone();
    meta.album = track.album.clone();
    if let Some(bpm) = meta.bpm { meta.bpm = Some(bpm.clamp(20.0, 300.0)); }
    if let Some(e) = meta.energy { meta.energy = Some(e.min(100)); }

    if let Some((text, src)) = real_lyrics {
        meta.lyrics_lrc = Some(text);
        meta.lyrics_source = Some(src);
        meta.is_instrumental = false;
    } else if let Some(ref lrc) = meta.lyrics_lrc && !lrc.trim().is_empty() {
        let parsed = parse_lrc(lrc);
        meta.lyrics_source = Some(if parsed.synced { "AI Synced LRC".into() } else { "AI Lyrics".into() });
    } else {
        meta.lyrics_lrc = None;
        meta.lyrics_source = None;
    }
    meta.updated_at_unix = now_unix();
    Ok(meta)
}

fn fallback_album_metadata(tracks: &[Track]) -> AlbumMetadata {
    let lead = &tracks[0];
    let total_sec: f64 = tracks.iter().map(|t| t.duration).sum();
    let spec = format!("{} {}-bit / {:.1} kHz", lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0);
    AlbumMetadata {
        album_title: lead.album.clone(),
        artist: lead.artist.clone(),
        edition_notes: Some(format!("{spec} · {} tracks ({})", tracks.len(), format_clock(total_sec))),
        genres: if lead.genre.trim().is_empty() { Vec::new() } else { vec![lead.genre.clone()] },
        review_summary: format!("{} by {} — {spec} across {} tracks. Configure an AI Engine in Settings to enrich full liner notes and credits.", lead.album, lead.artist, tracks.len()),
        generated_by: "Local Audio Inspector".into(),
        ..Default::default()
    }
}

fn fallback_track_metadata(track: &Track, source: &str) -> TrackMetadata {
    let spec = format!("{} {}-bit / {:.1} kHz", track.format, track.bit_depth, f64::from(track.sample_rate) / 1000.0);
    TrackMetadata {
        track_id: track.id.clone(), title: track.title.clone(), artist: track.artist.clone(), album: track.album.clone(),
        genre: (!track.genre.trim().is_empty()).then(|| track.genre.clone()),
        sonic_profile: format!("{spec} · {} ({})", if track.is_lossy { "Lossy" } else { "Bit-exact lossless" }, format_clock(track.duration)),
        liner_notes: "Configure an AI Engine in Settings -> AI Engine to generate detailed musicological notes, BPM, key, and credits.".into(),
        generated_by: source.into(),
        ..Default::default()
    }
}
