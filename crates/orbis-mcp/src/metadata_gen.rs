mod album;
mod artist;
mod identity;
mod merge;
mod online_enrich;
mod track;

use crate::Error;
use crate::ai_cli_runner::call_cli_text;
use crate::ai_engine::{ActiveBackend, DetectedCli, resolve_active_backend, resolve_provider_key, validate_api_endpoint_for_provider};
use crate::ai_runtime::extract_provider_text;
#[cfg(test)]
use crate::metadata_online::{MatchHints, OnlineRelease, OnlineTrack};
pub use crate::metadata_parse::{
    fast_metadata_cli_pref, parse_album_bundle_json, parse_album_tracks_json, parse_artist_metadata_json, parse_track_metadata_json,
};
pub use album::{generate_album_bundle, generate_album_tracks};
pub use artist::{ArtistContext, generate_artist_metadata};
pub use identity::{AlbumIdentity, Rung, album_track_match, local_track_count, majority_release, rungs};
pub use merge::apply_online_track;
pub use online_enrich::{enrich_album_online, enrich_artist_online, enrich_missing_tracks_lyrics};
use orbis_types::{AiApiProvider, AiEngineConfig, AiEngineMode, AlbumMetadata as AlbumMeta, Credit, TrackMetadata as TrackMeta};
#[cfg(test)]
use orbis_types::{AlbumMetadata, CreditRole, MatchConfidence, MetadataCredit, OnlineTrackInfo, Track, TrackMetadata};
use serde_json::{Value, json};
#[cfg(test)]
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
pub use track::generate_track_metadata;

#[cfg(test)]
use album::ai_identified_release;
#[cfg(test)]
use artist::ai_identified_name;
#[cfg(test)]
use identity::fingerprint_release_fits;
#[cfg(test)]
use merge::{apply_release, apply_tag_facts, catalog_credits, link_ai_tracklist, stamp_ai_album, stamp_ai_track};
#[cfg(test)]
use track::ai_identity;

static META_API_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap_or_else(|_| reqwest::Client::new())
});

/// One track's JSON in album prompts (no lyrics: those come from LRCLIB or local files).
pub(super) const TRACK_SCHEMA: &str = "{\"track_id\":\"...\",\"canonical_title\":\"Official song title in its original language with correct diacritics, no track number\",\"track_number\":1,\"disc_number\":1,\"release_year\":2024,\"genre\":\"...\",\"subgenres\":[\"...\"],\"moods\":[\"...\"],\"bpm\":110.0,\"musical_key\":\"A minor\",\"energy\":60,\"language\":\"English\",\"is_instrumental\":false,\"composers\":[],\"lyricists\":[],\"producers\":[],\"performers\":[{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}],\"instrumentation\":[\"...\"],\"time_signature\":\"4/4\",\"lyrical_themes\":[],\"featured_artists\":[],\"arrangers\":[],\"original_artist\":null,\"sonic_profile\":\"Concise 1-2 sentence sonic profile.\",\"liner_notes\":\"Concise 1-2 sentence liner notes.\",\"lyrics_lrc\":null}";
pub(super) const META_SYSTEM: &str = "You are a concise audiophile musicologist. Return ONLY one valid JSON object in English with no prose outside JSON. Answer directly from your knowledge without calling any external tools, web search, file reads, or MCP servers. Do not invent false facts for obscure releases; describe sonic qualities thoughtfully.";

#[derive(Debug, Clone)]
pub struct AlbumMetadataBundle {
    pub album: AlbumMeta,
    pub tracks: Vec<TrackMeta>,
    /// MusicBrainz credits mapped to local track ids, for the `credits` table (graph panel + Facet Lens).
    pub credits: Vec<Credit>,
}

pub(super) fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub(super) fn year_of(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok()
}

pub(super) async fn call_metadata_api(
    provider: AiApiProvider,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user_prompt: &str,
    timeout: Duration,
) -> crate::Result<String> {
    let url = validate_api_endpoint_for_provider(provider, endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic || url.path().trim_end_matches('/').ends_with("/messages");
    let mut req = META_API_CLIENT.post(url).timeout(timeout);
    if is_anthropic {
        let key = api_key.ok_or(Error::MissingAnthropicKey)?;
        req = req.header("x-api-key", key).header("anthropic-version", "2023-06-01").json(&json!({
            "model": model, "max_tokens": 4096, "system": system,
            "messages": [{ "role": "user", "content": user_prompt }]
        }));
    } else {
        if let Some(key) = api_key {
            req = req.bearer_auth(key);
        }
        req = req.json(&json!({
            "model": model, "temperature": 0.25, "max_tokens": 4096,
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user_prompt }]
        }));
    }
    let resp = req.send().await.map_err(Error::Network)?;
    let status = resp.status();
    let raw = crate::ai_http::read_response_bounded(resp, 512 * 1024).await?;
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| "request rejected".into());
        return Err(Error::ApiStatus { provider: provider.label(), status: status.as_u16(), detail });
    }
    let val: Value = serde_json::from_str(&raw).map_err(Error::InvalidApiJson)?;
    extract_provider_text(&val, is_anthropic).ok_or(Error::EmptyText(provider.label()))
}

pub(super) async fn run_json_llm(cfg: &AiEngineConfig, clis: &[DetectedCli], system: &str, prompt: &str) -> Option<(String, crate::Result<String>)> {
    let key_pair = resolve_provider_key(cfg.api_provider);
    let active = resolve_active_backend(cfg, clis, key_pair.is_some());
    let mut primary_err = None;
    if let ActiveBackend::Cli(kind) = active
        && let Some(bin) = clis.iter().find(|c| c.kind == kind).and_then(|c| c.binary_path.clone())
    {
        let (full, pref) = (format!("{system}\n\n{prompt}"), fast_metadata_cli_pref(kind, cfg.cli_model(kind)));
        let res = tokio::task::spawn_blocking(move || call_cli_text(kind, &bin, &full, pref.as_ref())).await.unwrap_or_else(|e| Err(e.into()));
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
        let res = call_metadata_api(
            AiApiProvider::Custom,
            AiApiProvider::Custom.default_endpoint(),
            AiApiProvider::Custom.default_model(),
            None,
            system,
            prompt,
            Duration::from_secs(6),
        )
        .await;
        if res.is_ok() {
            return Some(("Local LLM".into(), res));
        }
    }
    primary_err.map(|(l, e)| (l, Err(e)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod identity_tests;
