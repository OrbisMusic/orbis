use crate::ai_guard::extract_json_object;
use orbis_types::{
    AiCliKind, AiCliModelPref, AlbumMetadata, Track, TrackMetadata, format_clock, parse_lrc,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct RawTracks {
    #[serde(default)]
    tracks: Vec<TrackMetadata>,
}

#[derive(Deserialize)]
struct RawAlbumBundle {
    album: AlbumMetadata,
    #[serde(default)]
    tracks: Vec<TrackMetadata>,
}

/// Uses low reasoning effort for structured metadata JSON so CLI backends respond 2-4x faster.
pub fn fast_metadata_cli_pref(kind: AiCliKind, pref: Option<&AiCliModelPref>) -> Option<AiCliModelPref> {
    let mut p = pref?.clone();
    p.effort = Some("low".into());
    if kind == AiCliKind::Agy {
        let id = p.model_id.trim();
        if id.starts_with("gemini-") || id.starts_with("claude-") {
            for suffix in ["-xhigh", "-high", "-medium"] {
                if let Some(stem) = id.strip_suffix(suffix) {
                    p.model_id = format!("{stem}-low");
                    break;
                }
            }
        }
    }
    Some(p)
}

pub(crate) fn clean_json_slice(raw: &str) -> &str {
    let s = raw.trim();
    let unfenced = s
        .strip_prefix("```json")
        .or_else(|| s.strip_prefix("```"))
        .map(|rest| rest.trim().strip_suffix("```").unwrap_or(rest).trim())
        .unwrap_or(s);
    extract_json_object(unfenced)
}

pub fn parse_album_metadata_json(raw: &str) -> Result<AlbumMetadata, String> {
    serde_json::from_str::<AlbumMetadata>(clean_json_slice(raw)).map_err(|e| e.to_string())
}

pub fn parse_track_metadata_json(raw: &str) -> Result<TrackMetadata, String> {
    serde_json::from_str::<TrackMetadata>(clean_json_slice(raw)).map_err(|e| e.to_string())
}

pub fn parse_artist_metadata_json(raw: &str) -> Result<orbis_types::ArtistMetadata, String> {
    serde_json::from_str(clean_json_slice(raw)).map_err(|e| e.to_string())
}

pub fn parse_album_bundle_json(raw: &str) -> Result<(AlbumMetadata, Vec<TrackMetadata>), String> {
    let slice = clean_json_slice(raw);
    if let Ok(bundle) = serde_json::from_str::<RawAlbumBundle>(slice) {
        return Ok((bundle.album, bundle.tracks));
    }
    serde_json::from_str::<AlbumMetadata>(slice)
        .map(|a| (a, Vec::new()))
        .map_err(|e| e.to_string())
}

/// `{"tracks":[...]}` from a tracks-only album batch.
pub fn parse_album_tracks_json(raw: &str) -> Result<Vec<TrackMetadata>, String> {
    serde_json::from_str::<RawTracks>(clean_json_slice(raw)).map(|r| r.tracks).map_err(|e| e.to_string())
}

pub(crate) fn finalize_track_meta(
    mut meta: TrackMetadata,
    track: &Track,
    real_lyrics: Option<(String, String)>,
    ts: u64,
) -> TrackMetadata {
    meta.track_id = track.id.clone();
    meta.title = track.title.clone();
    meta.artist = track.artist.clone();
    meta.album = track.album.clone();
    if let Some(bpm) = meta.bpm { meta.bpm = Some(bpm.clamp(20.0, 300.0)); }
    if let Some(e) = meta.energy { meta.energy = Some(e.min(100)); }
    if let Some((text, src)) = real_lyrics {
        (meta.lyrics_lrc, meta.lyrics_source, meta.is_instrumental) = (Some(text), Some(src), false);
    } else if let Some(ref lrc) = meta.lyrics_lrc && !lrc.trim().is_empty() {
        meta.lyrics_source = Some(if parse_lrc(lrc).synced { "AI Synced LRC".into() } else { "AI Lyrics".into() });
    } else {
        (meta.lyrics_lrc, meta.lyrics_source) = (None, None);
    }
    meta.updated_at_unix = ts;
    meta
}

pub(crate) fn fallback_album_metadata(tracks: &[Track]) -> AlbumMetadata {
    let (lead, total_sec) = (&tracks[0], tracks.iter().map(|t| t.duration).sum::<f64>());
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

pub(crate) fn fallback_track_metadata(track: &Track, source: &str) -> TrackMetadata {
    let spec = format!("{} {}-bit / {:.1} kHz", track.format, track.bit_depth, f64::from(track.sample_rate) / 1000.0);
    TrackMetadata {
        track_id: track.id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        genre: (!track.genre.trim().is_empty()).then(|| track.genre.clone()),
        sonic_profile: format!("{spec} · {} ({})", if track.is_lossy { "Lossy" } else { "Bit-exact lossless" }, format_clock(track.duration)),
        liner_notes: "Configure an AI Engine in Settings -> AI Engine to generate detailed musicological notes, BPM, key, and credits.".into(),
        generated_by: source.into(),
        ..Default::default()
    }
}

#[cfg(test)]
mod album_tracks_tests {
    use super::parse_album_tracks_json;

    #[test]
    fn reads_tracks_only_batch() {
        let got = parse_album_tracks_json("```json\n{\"tracks\":[{\"track_id\":\"q\",\"track_number\":8,\"bpm\":72.0}]}\n```").unwrap();
        assert_eq!((got[0].track_id.as_str(), got[0].track_number), ("q", Some(8)));
        assert!(parse_album_tracks_json("{\"tracks\":[]}").unwrap().is_empty());
    }
}
