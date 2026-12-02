use crate::ai_cli_runner::call_cli_text;
use crate::ai_engine::{ActiveBackend, DetectedCli, resolve_active_backend, resolve_provider_key, validate_api_endpoint_for_provider};
use crate::ai_runtime::extract_provider_text;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::metadata_online::{
    MatchHints, OnlineRelease, OnlineTrack, download_image, itunes_release_by_id, lookup_artist, lookup_release, lookup_release_with_credits, lookup_track,
    lookup_track_acoustic, match_tracks, mb_release_by_id, plausible,
};
use crate::metadata_parse::{clean_json_slice, fallback_album_metadata, fallback_track_metadata, finalize_track_meta};
pub use crate::metadata_parse::{
    fast_metadata_cli_pref, parse_album_bundle_json, parse_album_tracks_json, parse_artist_metadata_json, parse_track_metadata_json,
};
use futures_util::future::join_all;
use orbis_types::{
    AiApiProvider, AiEngineConfig, AiEngineMode, AlbumMetadata, ArtistMetadata, Credit, CreditRole, MatchConfidence, MetadataCredit, OnlineTrackInfo, Track,
    TrackMetadata, format_clock,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static META_API_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    crate::ai_http::ensure_tls_provider();
    reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap_or_else(|_| reqwest::Client::new())
});

/// One track's JSON in album prompts (no lyrics: those come from LRCLIB or local files).
const TRACK_SCHEMA: &str = "{\"track_id\":\"...\",\"canonical_title\":\"Official song title in its original language with correct diacritics, no track number\",\"track_number\":1,\"disc_number\":1,\"release_year\":2024,\"genre\":\"...\",\"subgenres\":[\"...\"],\"moods\":[\"...\"],\"bpm\":110.0,\"musical_key\":\"A minor\",\"energy\":60,\"language\":\"English\",\"is_instrumental\":false,\"composers\":[],\"lyricists\":[],\"producers\":[],\"performers\":[{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}],\"instrumentation\":[\"...\"],\"time_signature\":\"4/4\",\"lyrical_themes\":[],\"featured_artists\":[],\"arrangers\":[],\"original_artist\":null,\"sonic_profile\":\"Concise 1-2 sentence sonic profile.\",\"liner_notes\":\"Concise 1-2 sentence liner notes.\",\"lyrics_lrc\":null}";
const META_SYSTEM: &str = "You are a concise audiophile musicologist. Return ONLY one valid JSON object in English with no prose outside JSON. Answer directly from your knowledge without calling any external tools, web search, file reads, or MCP servers. Do not invent false facts for obscure releases; describe sonic qualities thoughtfully.";

#[derive(Debug, Clone)]
pub struct AlbumMetadataBundle {
    pub album: AlbumMetadata,
    pub tracks: Vec<TrackMetadata>,
    /// MusicBrainz credits mapped to local track ids, for the `credits` table (graph panel + Facet Lens).
    pub credits: Vec<Credit>,
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

async fn call_metadata_api(
    provider: AiApiProvider,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user_prompt: &str,
    timeout: Duration,
) -> Result<String, String> {
    let url = validate_api_endpoint_for_provider(provider, endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic || url.path().trim_end_matches('/').ends_with("/messages");
    let mut req = META_API_CLIENT.post(url).timeout(timeout);
    if is_anthropic {
        let key = api_key.ok_or_else(|| "Missing Anthropic API key".to_string())?;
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
    let resp = req.send().await.map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let raw = crate::ai_http::read_response_bounded(resp, 512 * 1024).await?;
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&raw)
            .ok()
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
        let res = tokio::task::spawn_blocking(move || call_cli_text(kind, &bin, &full, pref.as_ref())).await.unwrap_or_else(|e| Err(e.to_string()));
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

/// Generates album dossier AND track metadata in ONE LLM call overlapped with parallel LRCLIB lookups.
/// What Orbis knows about an album before asking any catalog.
#[derive(Debug, Clone, Default)]
pub struct AlbumIdentity {
    /// Tag facts per track id (`OrbisStore::load_tag_facts`).
    pub facts: HashMap<String, orbis_types::TagFacts>,
    /// The release the user pinned, from the stored album record.
    pub pinned: Option<orbis_types::PinnedRelease>,
    /// AcoustID application key; `None` means fingerprinting is off.
    pub acoustid_key: Option<String>,
    /// Release year from the tags.
    pub year: Option<u16>,
}

impl AlbumIdentity {
    /// Text-match hints: the most common tagged `TOTALTRACKS` and the tagged year.
    pub fn hints(&self, local_tracks: usize) -> MatchHints {
        MatchHints { local_tracks, tag_total: album_total_from_tags(&self.facts), year: self.year }
    }
}

/// The album's track total from the tags. Taggers write `TOTALTRACKS` per disc, so a multi-disc set has none.
fn album_total_from_tags(facts: &HashMap<String, orbis_types::TagFacts>) -> Option<u16> {
    if facts.values().any(|f| f.total_discs.is_some_and(|d| d > 1)) {
        return None;
    }
    let mut counts: HashMap<u16, usize> = HashMap::new();
    for n in facts.values().filter_map(|f| f.total_tracks) {
        *counts.entry(n).or_default() += 1;
    }
    counts.into_iter().max_by_key(|&(n, c)| (c, n)).map(|(n, _)| n)
}

/// Distinct track positions among the files (numbers from the file names), so two editions of one album
/// filed under it count once; files without a number count one each.
pub fn local_track_count(tracks: &[Track]) -> usize {
    let mut positions = std::collections::HashSet::new();
    let mut unnumbered = 0;
    for t in tracks {
        match t.file_position() {
            Some(p) => {
                positions.insert(p);
            }
            None => unnumbered += 1,
        }
    }
    positions.len() + unnumbered
}

/// A fingerprinted recording's release only stands for this album when its title matches the album's
/// (the recording's first release is often a compilation) and it could hold the files.
fn fingerprint_release_fits(rel: &OnlineRelease, local_album: &str, hints: &MatchHints) -> bool {
    crate::metadata_online::similarity(&rel.album_title, local_album) > 0 && plausible(rel.total_tracks, rel.release_date.as_deref().and_then(year_of), hints)
}

/// One way of finding the release, tried in order by [`identify_release`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rung {
    Pinned(orbis_types::PinnedRelease),
    TagMbid(String),
    Fingerprint,
    Text,
}

/// The rungs to try for this album. A pin is the only rung: if it no longer resolves, the run fails rather
/// than quietly matching something else.
pub fn rungs(ident: &AlbumIdentity) -> Vec<Rung> {
    if let Some(p) = &ident.pinned {
        return vec![Rung::Pinned(p.clone())];
    }
    let mut out = Vec::new();
    if let Some(id) = majority_release(&ident.facts) {
        out.push(Rung::TagMbid(id));
    }
    if ident.acoustid_key.as_deref().is_some_and(|k| !k.trim().is_empty()) {
        out.push(Rung::Fingerprint);
    }
    out.push(Rung::Text);
    out
}

/// The MusicBrainz release id carried by more than half of the tracks that have one.
pub fn majority_release(facts: &HashMap<String, orbis_types::TagFacts>) -> Option<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut voters = 0;
    for id in facts.values().filter_map(|f| f.mb_release.as_deref()) {
        voters += 1;
        *counts.entry(id).or_default() += 1;
    }
    counts.into_iter().find(|&(_, n)| n * 2 > voters).map(|(id, _)| id.to_string())
}

/// Finds the release for these tracks, strongest evidence first. `Err` only when a pinned release no longer resolves.
async fn identify_release(tracks: &[Track], ident: &AlbumIdentity) -> Result<Option<(OnlineRelease, MatchConfidence)>, String> {
    let Some(lead) = tracks.first() else { return Ok(None) };
    let hints = ident.hints(local_track_count(tracks));
    for rung in rungs(ident) {
        match rung {
            Rung::Pinned(p) => {
                let rel = match p.source.as_str() {
                    "itunes" => match p.id.parse::<u64>() {
                        Ok(id) => itunes_release_by_id(id).await,
                        Err(_) => None,
                    },
                    _ => mb_release_by_id(&p.id).await,
                };
                return rel.map(|r| Some((r, MatchConfidence::Exact))).ok_or_else(|| format!("Pinned release {} {} not found", p.source, p.id));
            }
            Rung::TagMbid(id) => {
                if let Some(r) = mb_release_by_id(&id).await {
                    return Ok(Some((r, MatchConfidence::Exact)));
                }
            }
            Rung::Fingerprint => {
                let key = ident.acoustid_key.as_deref().unwrap_or("");
                if let Some((_, hit)) = lookup_track_acoustic(&lead.audio_path, lead.duration, key).await
                    && let Some(id) = hit.mb_release_id.as_deref()
                    && let Some(r) = mb_release_by_id(id).await
                    && fingerprint_release_fits(&r, &lead.album, &hints)
                {
                    return Ok(Some((r, MatchConfidence::Fingerprint)));
                }
            }
            Rung::Text => {
                if let Some(r) = lookup_release_with_credits(&lead.artist, &lead.album, &hints).await {
                    return Ok(Some((r, MatchConfidence::Text)));
                }
            }
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
pub async fn generate_album_bundle(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    cluster_key: &str,
    tracks: &[Track],
    tracks_needing_meta: &[Track],
    local_lyrics: &HashMap<String, (String, String)>,
    media_dir: &Path,
    ident: &AlbumIdentity,
) -> Result<AlbumMetadataBundle, String> {
    let Some(lead) = tracks.first() else {
        return Err("Album has no tracks".into());
    };
    let tracklist = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "{}. [id={}] {} ({}, {} {}-bit/{:.1}kHz)",
                i + 1,
                t.id,
                t.title,
                format_clock(t.duration),
                t.format,
                t.bit_depth,
                f64::from(t.sample_rate) / 1000.0
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let system = META_SYSTEM;
    let album_schema = "{\"identified\":{\"artist\":\"...\",\"album\":\"...\"},\"release_date\":\"YYYY\",\"record_label\":\"...\",\"catalog_number\":null,\"country\":\"...\",\"recording_studio\":null,\"edition_notes\":\"...\",\"genres\":[\"...\"],\"styles\":[\"...\"],\"moods\":[\"...\"],\"producers\":[\"...\"],\"engineers\":[\"...\"],\"personnel\":[{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}],\"review_summary\":\"Concise 1-paragraph review.\",\"production_notes\":\"Concise 2-sentence mastering & sonic notes.\",\"highlights\":[\"Concise highlight 1\",\"Concise highlight 2\",\"Concise highlight 3\"],\"similar_artists\":[\"Artist 1\",\"Artist 2\",\"Artist 3\"],\"release_type\":\"Album|EP|Single|Live|Compilation|Soundtrack\",\"recording_period\":null,\"awards\":[],\"chart_peaks\":[],\"cultural_context\":\"Concise 1-2 sentences on the album's place in the artist's career and its era, or null.\",\"tracklist\":[{\"track_number\":1,\"disc_number\":1,\"title\":\"...\"}]}";
    let header = format!(
        "Album: {}\nArtist: {}\nGenre: {}\nFormat: {} {}-bit/{:.1}kHz\nTracks:\n{tracklist}\n\nTags on rips often hold a placeholder album (\"Local Library\", \"Unknown Album\", a folder name) or an uploader name: in \"identified\", give the real artist and the official release these tracks come from, or null if unsure or if they come from different releases. Write the dossier about that release. In \"tracklist\" list EVERY track of that release in official order (not only the ones above), or [] if unsure.",
        lead.album,
        lead.artist,
        lead.genre,
        lead.format,
        lead.bit_depth,
        f64::from(lead.sample_rate) / 1000.0
    );
    let prompt = if tracks_needing_meta.is_empty() {
        format!("{header}\n\nReturn STRICT JSON:\n{album_schema}")
    } else {
        let ids: Vec<&str> = tracks_needing_meta.iter().map(|t| t.id.as_str()).collect();
        format!(
            "{header}\n\nReturn STRICT JSON with \"album\" and \"tracks\" (one entry per track id in {ids:?}, set lyrics_lrc to null; track_number/disc_number are its position on that release, null if unsure). If the artist is a group, list every member in the album \"personnel\" and in each track's \"performers\" with role and instrument:\n{{\"album\":{album_schema},\"tracks\":[{TRACK_SCHEMA}]}}"
        )
    };
    let lyrics_fut = join_all(tracks_needing_meta.iter().map(|tr| async move {
        match local_lyrics.get(&tr.id) {
            Some(found) => (tr.id.clone(), Some(found.clone())),
            None => (tr.id.clone(), fetch_lrclib_lyrics(&tr.artist, &tr.title, &tr.album, tr.duration).await),
        }
    }));
    let online_fut = async {
        let Some((rel, conf)) = identify_release(tracks, ident).await? else { return Ok(None) };
        let cover = match rel.cover_url.as_deref() {
            Some(url) => download_image(url, &media_dir.join("covers")).await,
            None => None,
        };
        Ok::<_, String>(Some((rel, cover, conf)))
    };
    let (llm_res, lyrics_vec, online) = tokio::join!(run_json_llm(cfg, clis, system, &prompt), lyrics_fut, online_fut);
    // A pinned release that no longer resolves fails the run, so the caller keeps the old record.
    let online = online?;
    // Tags missed the catalog: retry with the release the AI recognised, accepted only if its
    // tracklist matches at least one of our tracks (a catalog hit is what renames the album).
    let online = match (online, llm_res.as_ref().and_then(|(_, r)| r.as_ref().ok()).and_then(|raw| ai_identified_release(raw))) {
        (None, Some((artist, album))) if !(artist.eq_ignore_ascii_case(&lead.artist) && album.eq_ignore_ascii_case(&lead.album)) => {
            match lookup_release_with_credits(&artist, &album, &ident.hints(local_track_count(tracks))).await {
                Some(rel) if match_tracks(tracks, &rel.tracks).iter().any(Option::is_some) => {
                    let cover = match rel.cover_url.as_deref() {
                        Some(url) => download_image(url, &media_dir.join("covers")).await,
                        None => None,
                    };
                    Some((rel, cover, MatchConfidence::AiAssisted))
                }
                _ => None,
            }
        }
        (found, _) => found,
    };
    let lyrics_map: HashMap<String, (String, String)> = lyrics_vec.into_iter().filter_map(|(id, v)| v.map(|x| (id, x))).collect();
    let ts = now_unix();
    let (mut album, raw_tracks, backend) = match llm_res {
        Some((backend, Ok(raw))) => {
            let (mut a, tms) = parse_album_bundle_json(&raw).map_err(|e| format!("Failed to parse album metadata JSON from {backend}: {e}"))?;
            a.generated_by = backend.clone();
            stamp_ai_album(&mut a);
            (a, tms, backend)
        }
        Some((backend, Err(err))) => return Err(format!("{backend}: {err}")),
        None if online.is_some() => (fallback_album_metadata(tracks), Vec::new(), "Online catalog".into()),
        None => (fallback_album_metadata(tracks), Vec::new(), "Local Audio Inspector".into()),
    };
    (album.cluster_key, album.album_title, album.artist, album.updated_at_unix) = (cluster_key.to_string(), lead.album.clone(), lead.artist.clone(), ts);
    album.pinned_release.clone_from(&ident.pinned);
    if let Some((rel, cover, conf)) = &online {
        album.match_confidence = Some(*conf);
        apply_release(&mut album, rel, cover.as_deref(), tracks);
    } else {
        link_ai_tracklist(&mut album, tracks);
    }
    apply_tag_facts(&mut album, &ident.facts);
    if album.genres.is_empty() && !lead.genre.trim().is_empty() {
        album.genres.push(lead.genre.clone());
        album.field_sources.insert("genres".into(), "tags".into());
    }
    let out_tracks = assemble_tracks(&album, raw_tracks, tracks_needing_meta, lyrics_map, &backend, ts);
    let credits = online.as_ref().map(|(rel, ..)| catalog_credits(rel, tracks)).unwrap_or_default();
    Ok(AlbumMetadataBundle { album, tracks: out_tracks, credits })
}

/// Metadata for more of an album's tracks after [`generate_album_bundle`] made `album`: the prompt carries
/// only these tracks and no dossier, and the catalog is not queried again (numbers come from `album`).
pub async fn generate_album_tracks(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    album: &AlbumMetadata,
    batch: &[Track],
    local_lyrics: &HashMap<String, (String, String)>,
) -> Result<Vec<TrackMetadata>, String> {
    let lines = batch.iter().map(|t| format!("[id={}] {} ({})", t.id, t.title, format_clock(t.duration))).collect::<Vec<_>>().join("\n");
    let title = album.canonical_title.as_deref().unwrap_or(&album.album_title);
    let artist = album.canonical_artist.as_deref().unwrap_or(&album.artist);
    let year = album.release_date.as_deref().unwrap_or("unknown");
    let prompt = format!(
        "Album: {title}\nArtist: {artist}\nReleased: {year}\nTracks:\n{lines}\n\nReturn STRICT JSON {{\"tracks\":[...]}} with one entry per track id above (track_number/disc_number are its position on this album, null if unsure; set lyrics_lrc to null). If the artist is a group, list every member in \"performers\" with role and instrument. Entry shape:\n{TRACK_SCHEMA}"
    );
    let lyrics_fut = join_all(batch.iter().map(|tr| async move {
        match local_lyrics.get(&tr.id) {
            Some(found) => (tr.id.clone(), Some(found.clone())),
            None => (tr.id.clone(), fetch_lrclib_lyrics(&tr.artist, &tr.title, &tr.album, tr.duration).await),
        }
    }));
    let (llm_res, lyrics_vec) = tokio::join!(run_json_llm(cfg, clis, META_SYSTEM, &prompt), lyrics_fut);
    let lyrics_map: HashMap<String, (String, String)> = lyrics_vec.into_iter().filter_map(|(id, v)| v.map(|x| (id, x))).collect();
    let (raw_tracks, backend) = match llm_res {
        Some((backend, Ok(raw))) => (parse_album_tracks_json(&raw).map_err(|e| format!("Failed to parse track metadata JSON from {backend}: {e}"))?, backend),
        Some((backend, Err(err))) => return Err(format!("{backend}: {err}")),
        None => (Vec::new(), "Local + LRCLIB".to_string()),
    };
    Ok(assemble_tracks(album, raw_tracks, batch, lyrics_map, &backend, now_unix()))
}

/// Finishes the AI's track entries: verified catalog numbers and names, lyrics, album cover.
/// Tracks the AI skipped get a fallback only when lyrics or catalog data exist for them.
fn assemble_tracks(
    album: &AlbumMetadata,
    raw_tracks: Vec<TrackMetadata>,
    tracks_needing_meta: &[Track],
    mut lyrics_map: HashMap<String, (String, String)>,
    backend: &str,
    ts: u64,
) -> Vec<TrackMetadata> {
    let mut by_id: HashMap<String, TrackMetadata> = raw_tracks.into_iter().map(|m| (m.track_id.clone(), m)).collect();
    let mut out_tracks = Vec::with_capacity(tracks_needing_meta.len());
    for tr in tracks_needing_meta {
        let lyr = lyrics_map.remove(&tr.id);
        let online_tr = album.online_tracks.iter().find(|o| o.track_id == tr.id);
        let mut tm = if let Some(mut tm) = by_id.remove(&tr.id) {
            tm.generated_by = backend.to_string();
            stamp_ai_track(&mut tm);
            finalize_track_meta(tm, tr, lyr, ts)
        } else if lyr.is_some() || online_tr.is_some() {
            finalize_track_meta(fallback_track_metadata(tr, if lyr.is_some() { "Local + LRCLIB" } else { "Online catalog" }), tr, lyr, ts)
        } else {
            continue;
        };
        if let Some(o) = online_tr {
            tm.match_confidence = album.match_confidence;
            apply_online_track(&mut tm, o, album.online_source.as_deref());
            tm.canonical_album.clone_from(&album.canonical_title);
        } else if let Some(e) = album.tracklist.iter().find(|e| e.track_id == tr.id) {
            tm.track_number = tm.track_number.or(e.track_number);
            tm.disc_number = tm.disc_number.or(e.disc_number);
        }
        // The file's own number is the user's edition; catalog and AI numbers may be another pressing.
        if let Some((disc, n)) = tr.file_position() {
            (tm.track_number, tm.disc_number) = (Some(n), disc.or(tm.disc_number));
            tm.field_sources.insert("track_number".into(), "tags".into());
        }
        tm.cover_path = tm.cover_path.or_else(|| album.cover_path.clone());
        out_tracks.push(tm);
    }
    out_tracks
}

/// Generates track metadata AND resolves synced karaoke lyrics (Local -> LRCLIB -> AI).
/// The catalog entry for a track whose album was matched by MBID, pin or fingerprint: tracks then share the
/// album's release instead of searching on their own (which could land on another edition).
pub fn album_track_match(album: &AlbumMetadata, track_id: &str) -> Option<(OnlineTrack, OnlineRelease, MatchConfidence)> {
    let conf = album.match_confidence.filter(|c| matches!(c, MatchConfidence::Exact | MatchConfidence::Fingerprint))?;
    let entry = album.online_tracks.iter().find(|e| e.track_id == track_id)?;
    let source = match album.online_source.as_deref() {
        Some("iTunes") => "iTunes",
        _ => "MusicBrainz",
    };
    let track = OnlineTrack {
        title: entry.title.clone(),
        track_number: entry.track_number,
        disc_number: entry.disc_number,
        isrc: entry.isrc.clone(),
        ..Default::default()
    };
    let rel = OnlineRelease {
        source,
        album_title: album.canonical_title.clone().unwrap_or_else(|| album.album_title.clone()),
        artist: album.canonical_artist.clone().unwrap_or_else(|| album.artist.clone()),
        release_date: album.release_date.clone(),
        genre: album.genres.first().cloned(),
        mb_release_id: album.musicbrainz_release_id.clone(),
        itunes_collection_id: album.itunes_collection_id,
        ..Default::default()
    };
    Some((track, rel, conf))
}

#[allow(clippy::too_many_arguments)]
pub async fn generate_track_metadata(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    track: &Track,
    local_lyrics: Option<(String, String)>,
    media_dir: &Path,
    album: Option<&AlbumMetadata>,
    acoustid_key: Option<&str>,
) -> Result<TrackMetadata, String> {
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
        let (ot, rel, conf) = match lookup_track_acoustic(&track.audio_path, track.duration, acoustid_key.unwrap_or("")).await {
            Some((ot, rel)) => (ot, rel, MatchConfidence::Fingerprint),
            None => {
                let (ot, rel) = lookup_track(&track.artist, &track.title).await?;
                (ot, rel, MatchConfidence::Text)
            }
        };
        let cover = fetch_cover(&rel, track, &media_dir.join("covers")).await;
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
            let mut parsed = parse_track_metadata_json(&raw).map_err(|e| format!("Failed to parse track metadata JSON from {backend}: {e}"))?;
            parsed.generated_by = backend;
            stamp_ai_track(&mut parsed);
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
    let covers = media_dir.join("covers");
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
fn ai_identity(raw: &str) -> Option<(String, String, Option<String>)> {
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

/// What the library knows about an artist, used to ground the AI profile.
pub struct ArtistContext<'a> {
    pub artist_key: &'a str,
    pub name: &'a str,
    pub genres: &'a [String],
    pub albums: &'a [String],
    pub track_titles: &'a [String],
}

/// Artist dossier: AI profile and verified facts + portrait fetched in parallel. The AI is told the
/// verified facts are coming separately, so it must not guess dates, places or members.
pub async fn generate_artist_metadata(cfg: &AiEngineConfig, clis: &[DetectedCli], ctx: &ArtistContext<'_>, media_dir: &Path) -> Result<ArtistMetadata, String> {
    let system = "You are an expert music journalist and audiophile musicologist. Return ONLY one valid JSON object in English with no prose outside JSON. Answer directly from your knowledge without calling any external tools, web search, file reads, or MCP servers. Library tags often hold an uploader or channel name (\"XyzOfficial\", \"Xyz VEVO\", \"XyzTV\") instead of the real artist: use the name, albums and track titles to recognise who it really is, and write the whole profile about that artist. Never invent biography facts: if you cannot recognise the artist, say so plainly in \"biography\", describe only what the library data shows, and leave the factual lists empty.";
    let albums = ctx.albums.iter().take(30).cloned().collect::<Vec<_>>().join("; ");
    let titles = ctx.track_titles.iter().take(40).cloned().collect::<Vec<_>>().join("; ");
    let prompt = format!(
        "Artist: {}\nGenres in library: {}\nAlbums in library: {albums}\nTracks in library: {titles}\n\nIn \"identified_name\" give the artist's official name as you recognise it (e.g. \"Bond\" for \"BONDshineOficial\"), or null if unsure. If it is a group, list each member in \"lineup\" (role such as \"Lead vocals\", instrument or null).\n\nReturn STRICT JSON:\n{{\"identified_name\":\"...\",\"artist_type\":\"Person|Group|Orchestra|Choir|Other\",\"lineup\":[{{\"name\":\"...\",\"role\":\"...\",\"instrument\":null}}],\"tagline\":\"One evocative sentence.\",\"biography\":\"2-3 paragraphs separated by \\n\\n.\",\"musical_signature\":\"2-3 sentences on sound, production and performance style.\",\"genres\":[\"...\"],\"eras\":[{{\"period\":\"1959-1964\",\"title\":\"...\",\"summary\":\"1-2 sentences.\"}}],\"key_influences\":[\"...\"],\"influenced\":[\"...\"],\"essential_albums\":[\"...\"],\"signature_tracks\":[\"...\"],\"similar_artists\":[\"...\"],\"fun_facts\":[\"...\"],\"listening_notes\":\"2-3 sentences: which recordings/masterings to seek out and what to listen for on a revealing system.\"}}",
        ctx.name,
        ctx.genres.join(", "),
    );
    let (llm, online) = tokio::join!(run_json_llm(cfg, clis, system, &prompt), online_artist(ctx.name, media_dir));
    let identified = match &llm {
        Some((_, Ok(raw))) => ai_identified_name(raw),
        _ => None,
    };
    // Raw tag missed the catalog: retry with the name the AI recognised. Only a catalog hit renames the artist.
    let online = match (online, identified) {
        (None, Some(name)) if !name.eq_ignore_ascii_case(ctx.name) => online_artist(&name, media_dir).await,
        (found, _) => found,
    };
    let mut meta = match llm {
        Some((backend, Ok(raw))) => {
            let mut m = crate::metadata_parse::parse_artist_metadata_json(&raw).map_err(|e| format!("Failed to parse artist JSON from {backend}: {e}"))?;
            // Drop schema placeholders the model may echo back.
            m.lineup.retain(|c| !c.name.trim().is_empty() && c.name != "...");
            if m.artist_type.as_deref().is_some_and(|t| t.contains('|') || t.trim().is_empty()) {
                m.artist_type = None;
            }
            m.generated_by = backend;
            m
        }
        Some((backend, Err(err))) if online.is_none() => return Err(format!("{backend}: {err}")),
        _ if online.is_some() => ArtistMetadata { generated_by: "Online catalog".into(), ..Default::default() },
        _ => return Err("No AI engine or online data available for this artist".into()),
    };
    (meta.artist_key, meta.name, meta.updated_at_unix) = (ctx.artist_key.to_string(), ctx.name.to_string(), now_unix());
    if meta.genres.is_empty() {
        meta.genres = ctx.genres.to_vec();
    }
    if let Some((a, img)) = online {
        meta.canonical_name = Some(a.name);
        meta.artist_type = a.artist_type;
        meta.country = a.country;
        meta.origin = a.origin;
        meta.active_from = a.active_from;
        meta.active_until = a.active_until;
        if !a.members.is_empty() {
            meta.members = a.members;
        }
        meta.online_genres = a.genres;
        meta.official_url = a.official_url;
        meta.musicbrainz_id = Some(a.mb_id);
        meta.wikidata_id = a.wikidata_id;
        meta.wiki_extract = a.wiki_extract;
        meta.wiki_url = a.wiki_url;
        meta.image_credit = img.as_ref().map(|_| "Wikimedia Commons".to_string());
        meta.image_path = img.map(|p| p.to_string_lossy().into_owned());
        meta.online_source = Some("MusicBrainz · Wikidata · Wikipedia".into());
    }
    Ok(meta)
}

/// The release the AI recognised for an album bundle: (artist, album).
fn ai_identified_release(raw: &str) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(clean_json_slice(raw)).ok()?;
    let field = |k: &str| {
        v.pointer(&format!("/album/identified/{k}"))
            .or_else(|| v.pointer(&format!("/identified/{k}")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "...")
            .map(str::to_string)
    };
    Some((field("artist")?, field("album")?))
}

/// Verified catalog artist plus a downloaded portrait.
async fn online_artist(name: &str, media_dir: &Path) -> Option<(crate::metadata_online::OnlineArtist, Option<std::path::PathBuf>)> {
    let a = lookup_artist(name).await?;
    let img = match a.image_url.as_deref() {
        Some(url) => download_image(url, &media_dir.join("artists")).await,
        None => None,
    };
    Some((a, img))
}

/// The artist's official name as the AI recognised it ("Bond" for "BONDshineOficial").
fn ai_identified_name(raw: &str) -> Option<String> {
    let v: Value = serde_json::from_str(clean_json_slice(raw)).ok()?;
    v.get("identified_name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty() && *s != "...").map(str::to_string)
}

fn year_of(date: &str) -> Option<u16> {
    date.get(..4)?.parse().ok()
}

/// Whether the album holds a value for one of [`orbis_types::ALBUM_FACT_FIELDS`].
fn album_fact_present(a: &AlbumMetadata, field: &str) -> bool {
    match field {
        "release_date" => a.release_date.is_some(),
        "record_label" => a.record_label.is_some(),
        "catalog_number" => a.catalog_number.is_some(),
        "country" => a.country.is_some(),
        "recording_studio" => a.recording_studio.is_some(),
        "release_type" => a.release_type.is_some(),
        "recording_period" => a.recording_period.is_some(),
        "genres" => !a.genres.is_empty(),
        "producers" => !a.producers.is_empty(),
        "engineers" => !a.engineers.is_empty(),
        "personnel" => !a.personnel.is_empty(),
        "awards" => !a.awards.is_empty(),
        "chart_peaks" => !a.chart_peaks.is_empty(),
        "barcode" => a.barcode.is_some(),
        "copyright" => a.copyright.is_some(),
        "total_tracks" => a.total_tracks.is_some(),
        "total_discs" => a.total_discs.is_some(),
        _ => false,
    }
}

/// Marks every fact the model filled as `ai`; catalog and tag values then overwrite field and source.
fn stamp_ai_album(album: &mut AlbumMetadata) {
    for &f in orbis_types::ALBUM_FACT_FIELDS {
        if album_fact_present(album, f) {
            album.field_sources.insert(f.into(), "ai".into());
        }
    }
}

/// Tags beat every catalog: the most common non-empty tag value across the album's tracks wins.
fn apply_tag_facts(album: &mut AlbumMetadata, facts: &HashMap<String, orbis_types::TagFacts>) {
    fn most_common<T: Clone + Eq + std::hash::Hash + Ord>(vals: impl Iterator<Item = T>) -> Option<T> {
        let mut counts: HashMap<T, usize> = HashMap::new();
        for v in vals {
            *counts.entry(v).or_default() += 1;
        }
        counts.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0))).map(|(v, _)| v)
    }
    let mut tagged = Vec::new();
    if let Some(v) = most_common(facts.values().filter_map(|f| f.label.clone())) {
        album.record_label = Some(v);
        tagged.push("record_label");
    }
    if let Some(v) = most_common(facts.values().filter_map(|f| f.catalog_number.clone())) {
        album.catalog_number = Some(v);
        tagged.push("catalog_number");
    }
    if let Some(v) = most_common(facts.values().filter_map(|f| f.barcode.clone())) {
        album.barcode = Some(v);
        tagged.push("barcode");
    }
    if let Some(v) = album_total_from_tags(facts) {
        album.total_tracks = Some(v);
        tagged.push("total_tracks");
    }
    if let Some(v) = most_common(facts.values().filter_map(|f| f.total_discs)) {
        album.total_discs = Some(v);
        tagged.push("total_discs");
    }
    for f in tagged {
        album.field_sources.insert(f.into(), "tags".into());
    }
}

/// Verified catalog facts win over the model's guesses; the model's prose fields are kept.
fn apply_release(album: &mut AlbumMetadata, rel: &OnlineRelease, cover: Option<&Path>, tracks: &[Track]) {
    album.canonical_title = Some(rel.album_title.clone());
    album.canonical_artist = Some(rel.artist.clone());
    album.online_source = Some(rel.source.into());
    let src = rel.source.to_lowercase();
    let sources = &mut album.field_sources;
    let mut keep = |field: &str, dst: &mut Option<String>, val: &Option<String>| {
        if val.is_some() {
            dst.clone_from(val);
            sources.insert(field.into(), src.clone());
        }
    };
    keep("release_date", &mut album.release_date, &rel.release_date);
    keep("record_label", &mut album.record_label, &rel.label);
    keep("country", &mut album.country, &rel.country);
    keep("catalog_number", &mut album.catalog_number, &rel.catalog_number);
    keep("release_type", &mut album.release_type, &rel.release_type);
    keep("copyright", &mut album.copyright, &rel.copyright);
    keep("barcode", &mut album.barcode, &rel.barcode);
    for (field, dst, val) in [("total_tracks", &mut album.total_tracks, rel.total_tracks), ("total_discs", &mut album.total_discs, rel.total_discs)] {
        if val.is_some() {
            *dst = val;
            album.field_sources.insert(field.into(), src.clone());
        }
    }
    album.musicbrainz_release_id.clone_from(&rel.mb_release_id);
    album.itunes_collection_id = rel.itunes_collection_id;
    if let Some(g) = &rel.genre
        && !album.genres.iter().any(|x| x.eq_ignore_ascii_case(g))
    {
        album.genres.insert(0, g.clone());
        album.field_sources.insert("genres".into(), src.clone());
    }
    if let Some(c) = cover {
        album.cover_path = Some(c.to_string_lossy().into_owned());
    }
    // Catalog credits are facts: merge them into the AI dossier without duplicating names.
    let mut prod_pos = 0;
    for c in rel.credits.iter().chain(rel.tracks.iter().flat_map(|t| &t.credits)) {
        if c.role == "producer" {
            if !album.producers.iter().any(|x| x.eq_ignore_ascii_case(&c.name)) {
                album.producers.insert(prod_pos, c.name.clone());
                prod_pos += 1;
                album.field_sources.insert("producers".into(), src.clone());
            }
        } else if !album.personnel.iter().any(|x| x.name.eq_ignore_ascii_case(&c.name) && x.role.eq_ignore_ascii_case(&c.role)) {
            album.personnel.push(c.clone());
            album.field_sources.insert("personnel".into(), src.clone());
        }
    }
    if rel.tracks.is_empty() {
        // The catalog found the release but not its songs (second lookup failed): keep the AI's tracklist.
        link_ai_tracklist(album, tracks);
        album.online_tracks.clear();
        return;
    }
    album.tracklist = rel
        .tracks
        .iter()
        .map(|o| OnlineTrackInfo {
            track_id: String::new(),
            title: o.title.clone(),
            track_number: o.track_number,
            disc_number: o.disc_number,
            isrc: o.isrc.clone(),
        })
        .collect();
    for (t, m) in tracks.iter().zip(match_tracks(tracks, &rel.tracks)) {
        if let Some(i) = m {
            album.tracklist[i].track_id = t.id.clone();
        }
    }
    album.online_tracks = album.tracklist.iter().filter(|e| !e.track_id.is_empty()).cloned().collect();
}

/// Cleans the AI's tracklist (drops echoed placeholders) and pins library track ids onto the entries they match.
fn link_ai_tracklist(album: &mut AlbumMetadata, tracks: &[Track]) {
    album.tracklist.retain(|e| !e.title.trim().is_empty() && e.title != "...");
    let as_online: Vec<OnlineTrack> = album
        .tracklist
        .iter()
        .map(|e| OnlineTrack { title: e.title.clone(), track_number: e.track_number, disc_number: e.disc_number, ..Default::default() })
        .collect();
    for e in &mut album.tracklist {
        e.track_id.clear();
    }
    for (t, m) in tracks.iter().zip(match_tracks(tracks, &as_online)) {
        if let Some(i) = m {
            album.tracklist[i].track_id = t.id.clone();
        }
    }
}

/// MusicBrainz relationship type -> graph role; `None` for types the graph doesn't track (photography, liner notes…).
fn graph_role(c: &MetadataCredit) -> Option<CreditRole> {
    Some(match c.role.as_str() {
        "producer" | "co-producer" | "executive producer" => CreditRole::Producer,
        "mastering" => CreditRole::Mastering,
        "engineer" | "mix" | "recording" | "sound" | "balance" | "audio" => CreditRole::Engineer,
        "arranger" | "composer" | "writer" => CreditRole::Composer,
        "conductor" => CreditRole::Conductor,
        "performer" => CreditRole::Soloist,
        _ => return None,
    })
}

/// Album-level credits go on every matched local track; recording-level ones only on their own track.
fn catalog_credits(rel: &OnlineRelease, tracks: &[Track]) -> Vec<Credit> {
    let mut out = Vec::new();
    for (t, m) in tracks.iter().zip(match_tracks(tracks, &rel.tracks)) {
        let Some(m) = m else { continue };
        for c in rel.credits.iter().chain(&rel.tracks[m].credits) {
            if let Some(role) = graph_role(c)
                && !out.iter().any(|x: &Credit| x.track_id == t.id && x.role == role && x.person.eq_ignore_ascii_case(&c.name))
            {
                out.push(Credit { track_id: t.id.clone(), person: c.name.clone(), role });
            }
        }
    }
    out
}

pub fn apply_online_track(meta: &mut TrackMetadata, info: &OnlineTrackInfo, source: Option<&str>) {
    meta.canonical_title = Some(info.title.clone());
    meta.track_number = info.track_number.or(meta.track_number);
    meta.disc_number = info.disc_number.or(meta.disc_number);
    if info.isrc.is_some() {
        meta.isrc.clone_from(&info.isrc);
    }
    meta.online_source = source.map(str::to_string);
    if let Some(src) = source.map(str::to_lowercase) {
        for (field, set) in [("track_number", info.track_number.is_some()), ("disc_number", info.disc_number.is_some()), ("isrc", info.isrc.is_some())] {
            if set {
                meta.field_sources.insert(field.into(), src.clone());
            }
        }
    }
}

/// Marks the facts the model filled for a track as `ai`; catalog and measured values overwrite them.
fn stamp_ai_track(meta: &mut TrackMetadata) {
    let present = [
        ("release_year", meta.release_year.is_some()),
        ("genre", meta.genre.is_some()),
        ("bpm", meta.bpm.is_some()),
        ("musical_key", meta.musical_key.is_some()),
        ("composers", !meta.composers.is_empty()),
        ("lyricists", !meta.lyricists.is_empty()),
        ("producers", !meta.producers.is_empty()),
        ("performers", !meta.performers.is_empty()),
    ];
    for (field, set) in present {
        if set {
            meta.field_sources.insert(field.into(), "ai".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_identity_reads_recognised_recording_and_skips_placeholders() {
        let raw = r#"```json
{"identified":{"artist":"Bond","title":"Viva!","album":"Born"},"release_year":2000}
```"#;
        assert_eq!(ai_identity(raw), Some(("Bond".into(), "Viva!".into(), Some("Born".into()))));
        assert_eq!(ai_identity(r#"{"identified":{"artist":"Bond","title":"Viva!","album":null}}"#), Some(("Bond".into(), "Viva!".into(), None)));
        assert_eq!(ai_identity(r#"{"identified":{"artist":"...","title":"Viva!"}}"#), None);
        assert_eq!(ai_identified_name(r#"{"identified_name":"Bond","tagline":"x"}"#), Some("Bond".into()));
        assert_eq!(ai_identified_name(r#"{"identified_name":null}"#), None);
        assert_eq!(ai_identified_name(r#"{"identified_name":"..."}"#), None);
        assert_eq!(
            ai_identified_release(r#"{"album":{"identified":{"artist":"Bond","album":"Explosive: The Best of Bond"}},"tracks":[]}"#),
            Some(("Bond".into(), "Explosive: The Best of Bond".into()))
        );
        assert_eq!(ai_identified_release(r#"{"identified":{"artist":"Bond","album":null}}"#), None);
        assert_eq!(ai_identity(r#"{"release_year":2000}"#), None);
    }

    #[test]
    fn catalog_credits_put_album_credits_everywhere_and_recording_credits_on_their_track() {
        let tr = |id: &str| Track {
            id: id.into(),
            title: id.into(),
            album: String::new(),
            artist: String::new(),
            genre: String::new(),
            duration: 300.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: std::path::PathBuf::new(),
        };
        let mc = |name: &str, role: &str| MetadataCredit { name: name.into(), role: role.into(), instrument: None };
        let ot = |title: &str, credits| OnlineTrack { title: title.into(), duration_secs: Some(300.0), credits, ..Default::default() };
        let rel = OnlineRelease {
            credits: vec![mc("Teo Macero", "producer"), mc("Someone", "photography")],
            tracks: vec![ot("So What", vec![mc("Fred Plaut", "recording")]), ot("Blue in Green", vec![mc("Bill Evans", "performer")])],
            ..Default::default()
        };
        let got = catalog_credits(&rel, &[tr("So What"), tr("Blue in Green")]);
        let has = |tid: &str, who: &str, role| got.iter().any(|c| c.track_id == tid && c.person == who && c.role == role);
        assert!(has("So What", "Teo Macero", CreditRole::Producer) && has("Blue in Green", "Teo Macero", CreditRole::Producer));
        assert!(has("So What", "Fred Plaut", CreditRole::Engineer) && !has("Blue in Green", "Fred Plaut", CreditRole::Engineer));
        assert!(has("Blue in Green", "Bill Evans", CreditRole::Soloist) && !has("So What", "Bill Evans", CreditRole::Soloist));
        assert!(!got.iter().any(|c| c.person == "Someone"));
    }

    #[test]
    fn ai_tracklist_drops_placeholders_and_pins_library_tracks() {
        let tr = |id: &str, title: &str| Track {
            id: id.into(),
            title: title.into(),
            album: String::new(),
            artist: String::new(),
            genre: String::new(),
            duration: 300.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: std::path::PathBuf::new(),
        };
        let e =
            |n: u16, title: &str| OnlineTrackInfo { track_id: "bogus".into(), title: title.into(), track_number: Some(n), disc_number: Some(1), isrc: None };
        let mut album = AlbumMetadata { tracklist: vec![e(1, "..."), e(1, "Giấc Mơ Có Thật"), e(8, "Quên Một Cuộc Tình")], ..Default::default() };
        link_ai_tracklist(&mut album, &[tr("q", "Quên Một Cuộc Tình")]);
        let got: Vec<(&str, &str)> = album.tracklist.iter().map(|e| (e.title.as_str(), e.track_id.as_str())).collect();
        assert_eq!(got, [("Giấc Mơ Có Thật", ""), ("Quên Một Cuộc Tình", "q")]);

        // A catalog hit whose song lookup failed keeps the AI tracklist instead of wiping it.
        apply_release(&mut album, &OnlineRelease::default(), None, &[tr("q", "Quên Một Cuộc Tình")]);
        assert_eq!(album.tracklist.len(), 2);
    }

    #[tokio::test]
    async fn builtin_provider_rejects_foreign_host() {
        let res =
            call_metadata_api(AiApiProvider::OpenAi, "https://evil.example.com/v1/chat/completions", "m", Some("sk-secret"), "s", "u", Duration::from_secs(1))
                .await;
        assert!(res.is_err_and(|e| e.contains("api.openai.com")));
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    use orbis_types::{PinnedRelease, TagFacts};

    const A: &str = "f5093c06-23e3-404f-aeaa-40f72885ee3a";
    const B: &str = "0b6b4ba0-d36f-47bd-b4ea-6a5b91842d29";

    fn facts(v: Vec<Option<&str>>) -> HashMap<String, TagFacts> {
        v.into_iter().enumerate().map(|(i, r)| (i.to_string(), TagFacts { mb_release: r.map(str::to_string), ..Default::default() })).collect()
    }

    #[test]
    fn majority_release_needs_strict_majority() {
        assert_eq!(majority_release(&facts(vec![Some(A), Some(A), Some(B)])).as_deref(), Some(A));
        assert_eq!(majority_release(&facts(vec![Some(A), Some(B)])), None, "a tie is not exact");
        assert_eq!(majority_release(&facts(vec![Some(A), None, None])).as_deref(), Some(A), "untagged tracks do not vote");
        assert_eq!(majority_release(&facts(vec![None])), None);
    }

    #[test]
    fn a_pin_is_the_only_rung_so_a_dead_pin_never_falls_back_to_text() {
        let pinned = AlbumIdentity {
            pinned: Some(PinnedRelease { source: "musicbrainz".into(), id: A.into() }),
            acoustid_key: Some("k".into()),
            facts: facts(vec![Some(B)]),
            year: None,
        };
        assert_eq!(rungs(&pinned), vec![Rung::Pinned(PinnedRelease { source: "musicbrainz".into(), id: A.into() })]);
        let tagged = AlbumIdentity { pinned: None, acoustid_key: Some("k".into()), facts: facts(vec![Some(B), Some(B)]), year: None };
        assert_eq!(rungs(&tagged), vec![Rung::TagMbid(B.into()), Rung::Fingerprint, Rung::Text]);
        let bare = AlbumIdentity::default();
        assert_eq!(rungs(&bare), vec![Rung::Text], "no key: no fingerprint request");
    }

    #[test]
    fn tracks_follow_a_confident_album_match_only() {
        let mut album = AlbumMetadata {
            canonical_title: Some("Kind of Blue".into()),
            online_source: Some("MusicBrainz".into()),
            match_confidence: Some(MatchConfidence::Exact),
            musicbrainz_release_id: Some(A.into()),
            online_tracks: vec![OnlineTrackInfo {
                track_id: "t2".into(),
                title: "Freddie Freeloader".into(),
                track_number: Some(2),
                disc_number: Some(1),
                isrc: Some("USSM15900114".into()),
            }],
            ..Default::default()
        };
        let (ot, rel, conf) = album_track_match(&album, "t2").expect("matched track");
        assert_eq!((ot.title.as_str(), ot.track_number, ot.isrc.as_deref()), ("Freddie Freeloader", Some(2), Some("USSM15900114")));
        assert_eq!((rel.album_title.as_str(), rel.source, rel.mb_release_id.as_deref()), ("Kind of Blue", "MusicBrainz", Some(A)));
        assert_eq!(conf, MatchConfidence::Exact);
        assert!(album_track_match(&album, "t9").is_none(), "track not on the matched tracklist");
        album.match_confidence = Some(MatchConfidence::Text);
        assert!(album_track_match(&album, "t2").is_none(), "a text match is not strong enough to bind its tracks");
    }

    #[test]
    fn sources_follow_trust_order() {
        let mut a =
            AlbumMetadata { record_label: Some("AI Label".into()), awards: vec!["Grammy".into()], review_summary: "Great.".into(), ..Default::default() };
        stamp_ai_album(&mut a);
        assert_eq!(a.source_of("review_summary"), None, "prose is not a fact field");
        let rel = OnlineRelease { source: "MusicBrainz", label: Some("Columbia".into()), ..Default::default() };
        apply_release(&mut a, &rel, None, &[]);
        assert_eq!((a.record_label.as_deref(), a.source_of("record_label")), (Some("Columbia"), Some("musicbrainz")));
        assert_eq!(a.source_of("awards"), Some("ai"), "uncorroborated AI fact stays labelled AI");
        let facts =
            HashMap::from([("t".to_string(), TagFacts { catalog_number: Some("CK 40579".into()), label: Some("Legacy".into()), ..Default::default() })]);
        apply_tag_facts(&mut a, &facts);
        assert_eq!((a.catalog_number.as_deref(), a.source_of("catalog_number")), (Some("CK 40579"), Some("tags")));
        assert_eq!((a.record_label.as_deref(), a.source_of("record_label")), (Some("Legacy"), Some("tags")), "tags beat the catalog");
        assert!(orbis_types::is_verified_source("musicbrainz") && !orbis_types::is_verified_source("ai"));
    }

    #[test]
    fn track_sources_mark_ai_guesses_and_catalog_numbers() {
        let mut m = TrackMetadata { composers: vec!["Miles Davis".into()], bpm: Some(136.0), release_year: Some(1958), ..Default::default() };
        stamp_ai_track(&mut m);
        assert_eq!((m.source_of("composers"), m.source_of("bpm"), m.source_of("release_year")), (Some("ai"), Some("ai"), Some("ai")));
        let info =
            OnlineTrackInfo { track_id: "t".into(), title: "So What".into(), track_number: Some(1), disc_number: Some(1), isrc: Some("USSM15900113".into()) };
        apply_online_track(&mut m, &info, Some("MusicBrainz"));
        assert_eq!((m.source_of("track_number"), m.source_of("isrc")), (Some("musicbrainz"), Some("musicbrainz")));
        assert_eq!(m.source_of("composers"), Some("ai"));
    }

    fn file(id: &str, path: &str) -> Track {
        Track {
            id: id.into(),
            title: "T".into(),
            album: "Kind of Blue".into(),
            artist: "Miles Davis".into(),
            genre: String::new(),
            duration: 300.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![],
            cover_path: None,
            audio_path: path.into(),
        }
    }

    #[test]
    fn two_editions_count_as_one_set_of_positions() {
        let cd: Vec<Track> = (1..=5).map(|n| file(&format!("cd{n}"), &format!("/cd/0{n} Song.flac"))).collect();
        let both: Vec<Track> = cd.iter().cloned().chain((1..=5).map(|n| file(&format!("dsd{n}"), &format!("/dsd/0{n} Song.dsf")))).collect();
        assert_eq!(local_track_count(&both), 5, "CD + DSD edition of a 5-track album is 5 positions, not 10 files");
        assert_eq!(local_track_count(&[file("a", "/x/Song.flac"), file("b", "/x/Other.flac")]), 2, "no positions: file count");
    }

    #[test]
    fn fingerprint_release_must_be_this_album() {
        let rel = |title: &str| OnlineRelease { album_title: title.into(), total_tracks: Some(5), ..Default::default() };
        let hints = MatchHints { local_tracks: 5, ..Default::default() };
        assert!(fingerprint_release_fits(&rel("Kind of Blue (Legacy Edition)"), "Kind of Blue", &hints));
        assert!(!fingerprint_release_fits(&rel("The Best of Miles Davis"), "Kind of Blue", &hints), "a compilation holding the recording is not the album");
    }

    #[test]
    fn per_disc_track_totals_are_not_album_totals() {
        let mut f = facts(vec![Some(A), Some(A)]);
        for v in f.values_mut() {
            v.total_tracks = Some(10);
            v.total_discs = Some(2);
        }
        let ident = AlbumIdentity { facts: f.clone(), ..Default::default() };
        assert_eq!(ident.hints(20).tag_total, None, "TOTALTRACKS is per disc on a 2-disc set");
        let mut a = AlbumMetadata::default();
        apply_tag_facts(&mut a, &f);
        assert_eq!((a.total_tracks, a.source_of("total_tracks")), (None, None));
        assert_eq!(a.total_discs, Some(2));
    }

    #[test]
    fn hints_come_from_tags() {
        let mut f = facts(vec![Some(A), Some(A), None]);
        for (i, v) in f.values_mut().enumerate() {
            v.total_tracks = Some(if i == 0 { 9 } else { 12 });
        }
        let ident = AlbumIdentity { facts: f, year: Some(1959), ..Default::default() };
        let h = ident.hints(3);
        assert_eq!((h.local_tracks, h.tag_total, h.year), (3, Some(12), Some(1959)), "most common TOTALTRACKS");
    }
}
