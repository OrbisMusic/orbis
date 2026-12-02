use super::identity::{identify_release, local_track_count};
use super::merge::{apply_online_track, apply_release, apply_tag_facts, catalog_credits, link_ai_tracklist, stamp_ai_album, stamp_ai_track};
use super::{AlbumIdentity, AlbumMetadataBundle, META_SYSTEM, TRACK_SCHEMA, now_unix, run_json_llm};
use crate::Error;
use crate::ai_engine::DetectedCli;
use crate::lyrics_fetch::fetch_lrclib_lyrics;
use crate::metadata_online::{download_image, lookup_release_with_credits, match_tracks};
use crate::metadata_parse::{clean_json_slice, fallback_album_metadata, fallback_track_metadata, finalize_track_meta};
use crate::metadata_parse::{parse_album_bundle_json, parse_album_tracks_json};
use futures_util::future::join_all;
use orbis_types::{AiEngineConfig, AlbumMetadata, MatchConfidence, Track, TrackMetadata, format_clock};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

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
) -> crate::Result<AlbumMetadataBundle> {
    let Some(lead) = tracks.first() else {
        return Err(Error::NoAlbumTracks);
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
            Some(url) => download_image(url, &orbis_types::OrbisPaths::from_root(media_dir).covers).await,
            None => None,
        };
        Ok::<_, Error>(Some((rel, cover, conf)))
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
                        Some(url) => download_image(url, &orbis_types::OrbisPaths::from_root(media_dir).covers).await,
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
            let (mut a, tms) =
                parse_album_bundle_json(&raw).map_err(|source| Error::ParseMetadata { what: "album metadata", backend: backend.clone(), source })?;
            a.generated_by = backend.clone();
            stamp_ai_album(&mut a);
            (a, tms, backend)
        }
        Some((backend, Err(err))) => return Err(Error::Backend { backend, source: Box::new(err) }),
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
) -> crate::Result<Vec<TrackMetadata>> {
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
        Some((backend, Ok(raw))) => {
            (parse_album_tracks_json(&raw).map_err(|source| Error::ParseMetadata { what: "track metadata", backend: backend.clone(), source })?, backend)
        }
        Some((backend, Err(err))) => return Err(Error::Backend { backend, source: Box::new(err) }),
        None => (Vec::new(), "Local + LRCLIB".to_string()),
    };
    Ok(assemble_tracks(album, raw_tracks, batch, lyrics_map, &backend, now_unix()))
}

/// Finishes the AI's track entries: verified catalog numbers and names, lyrics, album cover.
/// Tracks the AI skipped get a fallback only when lyrics or catalog data exist for them.
pub(super) fn assemble_tracks(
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

/// The release the AI recognised for an album bundle: (artist, album).
pub(super) fn ai_identified_release(raw: &str) -> Option<(String, String)> {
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
