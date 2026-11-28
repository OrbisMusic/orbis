use crate::ai_cli_runner::call_cli_text;
use crate::ai_engine::{
    ActiveBackend, DetectedCli, resolve_active_backend, resolve_provider_key,
    validate_api_endpoint_for_provider,
};
use crate::ai_runtime::extract_provider_text;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::metadata_parse::{fallback_album_metadata, fallback_track_metadata, finalize_track_meta};
pub use crate::metadata_parse::{
    fast_metadata_cli_pref, parse_album_bundle_json, parse_album_metadata_json,
    parse_track_metadata_json,
};
use futures_util::future::join_all;
use orbis_types::{
    AiApiProvider, AiEngineConfig, AiEngineMode, AlbumMetadata, Track, TrackMetadata, format_clock,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static META_API_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

#[derive(Debug, Clone)]
pub struct AlbumMetadataBundle {
    pub album: AlbumMetadata,
    pub tracks: Vec<TrackMetadata>,
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn call_metadata_api(
    provider: AiApiProvider, endpoint: &str, model: &str, api_key: Option<&str>,
    system: &str, user_prompt: &str, timeout: Duration,
) -> Result<String, String> {
    let url = validate_api_endpoint_for_provider(provider, endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic || url.path().trim_end_matches('/').ends_with("/messages");
    let mut req = META_API_CLIENT.post(url).timeout(timeout);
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
    let raw = crate::ai_http::read_response_bounded(resp, 512 * 1024).await?;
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
        let (full, pref) = (format!("{system}\n\n{prompt}"), fast_metadata_cli_pref(kind, cfg.cli_model(kind)));
        let res = tokio::task::spawn_blocking(move || call_cli_text(kind, &bin, &full, pref.as_ref()))
            .await.unwrap_or_else(|e| Err(e.to_string()));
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

/// Generates album dossier AND track metadata in ONE LLM call overlapped with parallel LRCLIB lookups.
pub async fn generate_album_bundle(
    cfg: &AiEngineConfig, clis: &[DetectedCli], cluster_key: &str,
    tracks: &[Track], tracks_needing_meta: &[Track], local_lyrics: &HashMap<String, (String, String)>,
) -> Result<AlbumMetadataBundle, String> {
    let Some(lead) = tracks.first() else { return Err("Album has no tracks".into()); };
    let tracklist = tracks.iter().enumerate()
        .map(|(i, t)| format!("{}. [id={}] {} ({}, {} {}-bit/{:.1}kHz)", i + 1, t.id, t.title, format_clock(t.duration), t.format, t.bit_depth, f64::from(t.sample_rate) / 1000.0))
        .collect::<Vec<_>>().join("\n");
    let system = "You are a concise audiophile musicologist. Return ONLY one valid JSON object in English with no prose outside JSON. Answer directly from your knowledge without calling any external tools, web search, file reads, or MCP servers. Do not invent false facts for obscure releases; describe sonic qualities thoughtfully.";
    let album_schema = "{\"release_date\":\"YYYY\",\"record_label\":\"...\",\"catalog_number\":null,\"country\":\"...\",\"recording_studio\":null,\"edition_notes\":\"...\",\"genres\":[\"...\"],\"styles\":[\"...\"],\"moods\":[\"...\"],\"producers\":[\"...\"],\"engineers\":[\"...\"],\"personnel\":[{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}],\"review_summary\":\"Concise 1-paragraph review.\",\"production_notes\":\"Concise 2-sentence mastering & sonic notes.\",\"highlights\":[\"Concise highlight 1\",\"Concise highlight 2\",\"Concise highlight 3\"],\"similar_artists\":[\"Artist 1\",\"Artist 2\",\"Artist 3\"]}";
    let header = format!("Album: {}\nArtist: {}\nGenre: {}\nFormat: {} {}-bit/{:.1}kHz\nTracks:\n{tracklist}", lead.album, lead.artist, lead.genre, lead.format, lead.bit_depth, f64::from(lead.sample_rate) / 1000.0);
    let prompt = if tracks_needing_meta.is_empty() {
        format!("{header}\n\nReturn STRICT JSON:\n{album_schema}")
    } else {
        let ids: Vec<&str> = tracks_needing_meta.iter().map(|t| t.id.as_str()).collect();
        format!("{header}\n\nReturn STRICT JSON with \"album\" and \"tracks\" (one entry per track id in {ids:?}, set lyrics_lrc to null):\n{{\"album\":{album_schema},\"tracks\":[{{\"track_id\":\"...\",\"release_year\":2024,\"genre\":\"...\",\"subgenres\":[\"...\"],\"moods\":[\"...\"],\"bpm\":110.0,\"musical_key\":\"A minor\",\"energy\":60,\"language\":\"English\",\"is_instrumental\":false,\"composers\":[],\"producers\":[],\"instrumentation\":[\"...\"],\"sonic_profile\":\"Concise 1-2 sentence sonic profile.\",\"liner_notes\":\"Concise 1-2 sentence liner notes.\",\"lyrics_lrc\":null}}]}}")
    };
    let lyrics_fut = join_all(tracks_needing_meta.iter().map(|tr| async move {
        match local_lyrics.get(&tr.id) {
            Some(found) => (tr.id.clone(), Some(found.clone())),
            None => (tr.id.clone(), fetch_lrclib_lyrics(&tr.artist, &tr.title, &tr.album, tr.duration).await),
        }
    }));
    let (llm_res, lyrics_vec) = tokio::join!(run_json_llm(cfg, clis, system, &prompt), lyrics_fut);
    let mut lyrics_map: HashMap<String, (String, String)> = lyrics_vec.into_iter().filter_map(|(id, v)| v.map(|x| (id, x))).collect();
    let ts = now_unix();
    let (mut album, raw_tracks, backend) = match llm_res {
        Some((backend, Ok(raw))) => {
            let (mut a, tms) = parse_album_bundle_json(&raw).map_err(|e| format!("Failed to parse album metadata JSON from {backend}: {e}"))?;
            a.generated_by = backend.clone();
            (a, tms, backend)
        }
        Some((backend, Err(err))) => return Err(format!("{backend}: {err}")),
        None => (fallback_album_metadata(tracks), Vec::new(), "Local Audio Inspector".into()),
    };
    (album.cluster_key, album.album_title, album.artist, album.updated_at_unix) = (cluster_key.to_string(), lead.album.clone(), lead.artist.clone(), ts);
    if album.genres.is_empty() && !lead.genre.trim().is_empty() { album.genres.push(lead.genre.clone()); }
    let mut by_id: HashMap<String, TrackMetadata> = raw_tracks.into_iter().map(|m| (m.track_id.clone(), m)).collect();
    let mut out_tracks = Vec::with_capacity(tracks_needing_meta.len());
    for tr in tracks_needing_meta {
        let lyr = lyrics_map.remove(&tr.id);
        if let Some(mut tm) = by_id.remove(&tr.id) {
            tm.generated_by = backend.clone();
            out_tracks.push(finalize_track_meta(tm, tr, lyr, ts));
        } else if lyr.is_some() {
            out_tracks.push(finalize_track_meta(fallback_track_metadata(tr, "Local + LRCLIB"), tr, lyr, ts));
        }
    }
    Ok(AlbumMetadataBundle { album, tracks: out_tracks })
}

pub async fn generate_album_metadata(
    cfg: &AiEngineConfig, clis: &[DetectedCli], cluster_key: &str, tracks: &[Track],
) -> Result<AlbumMetadata, String> {
    generate_album_bundle(cfg, clis, cluster_key, tracks, &[], &HashMap::new()).await.map(|b| b.album)
}

/// Generates track metadata AND resolves synced karaoke lyrics (Local -> LRCLIB -> AI).
pub async fn generate_track_metadata(
    cfg: &AiEngineConfig, clis: &[DetectedCli], track: &Track, local_lyrics: Option<(String, String)>,
) -> Result<TrackMetadata, String> {
    let real_lyrics = match local_lyrics {
        Some(found) => Some(found),
        None => fetch_lrclib_lyrics(&track.artist, &track.title, &track.album, track.duration).await,
    };
    let lyrics_hint = if real_lyrics.is_none() {
        "If vocal and you know accurate lyrics, set \"lyrics_lrc\" in synced LRC ([mm:ss.xx] line); else null."
    } else { "Set \"lyrics_lrc\": null (verified lyrics already attached)." };
    let system = "You are a concise audiophile musicologist and lyric archivist. Return ONLY one valid JSON object in English (keep original language for lyrics_lrc) with no prose outside JSON. Answer directly without calling any external tools, web search, file reads, or MCP servers.";
    let prompt = format!(
        "Title: {}\nArtist: {}\nAlbum: {}\nGenre: {}\nDuration: {} ({:.0}s)\nFormat: {} {}-bit/{:.1}kHz\n{lyrics_hint}\n\nReturn STRICT JSON:\n{{\"release_year\":2024,\"genre\":\"...\",\"subgenres\":[\"...\"],\"moods\":[\"...\"],\"bpm\":118.0,\"musical_key\":\"A minor\",\"energy\":65,\"language\":\"English\",\"is_instrumental\":false,\"composers\":[\"...\"],\"lyricists\":[\"...\"],\"producers\":[\"...\"],\"performers\":[{{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}}],\"instrumentation\":[\"...\"],\"sonic_profile\":\"Concise 1-2 sentence sonic profile.\",\"liner_notes\":\"Concise 1-2 sentence liner notes.\",\"lyrics_lrc\":null}}",
        track.title, track.artist, track.album, track.genre, format_clock(track.duration), track.duration, track.format, track.bit_depth, f64::from(track.sample_rate) / 1000.0
    );
    let meta = match run_json_llm(cfg, clis, system, &prompt).await {
        Some((backend, Ok(raw))) => {
            let mut parsed = parse_track_metadata_json(&raw).map_err(|e| format!("Failed to parse track metadata JSON from {backend}: {e}"))?;
            parsed.generated_by = backend;
            parsed
        }
        Some((backend, Err(err))) => if real_lyrics.is_some() { fallback_track_metadata(track, &format!("LRCLIB ({backend} unavailable)")) } else { return Err(format!("{backend}: {err}")); },
        None => fallback_track_metadata(track, if real_lyrics.is_some() { "Local + LRCLIB" } else { "Local Audio Inspector" }),
    };
    Ok(finalize_track_meta(meta, track, real_lyrics, now_unix()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn builtin_provider_rejects_foreign_host() {
        let res = call_metadata_api(AiApiProvider::OpenAi, "https://evil.example.com/v1/chat/completions", "m", Some("sk-secret"), "s", "u", Duration::from_secs(1)).await;
        assert!(res.is_err_and(|e| e.contains("api.openai.com")));
    }
}
