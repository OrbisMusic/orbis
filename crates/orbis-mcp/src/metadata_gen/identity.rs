use super::year_of;
use crate::metadata_online::{
    MatchHints, OnlineRelease, OnlineTrack, itunes_release_by_id, lookup_release_with_credits, lookup_track_acoustic, mb_release_by_id, plausible,
};
use orbis_types::{AlbumMetadata, MatchConfidence, Track};
use std::collections::HashMap;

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
pub(super) fn album_total_from_tags(facts: &HashMap<String, orbis_types::TagFacts>) -> Option<u16> {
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
pub(super) fn fingerprint_release_fits(rel: &OnlineRelease, local_album: &str, hints: &MatchHints) -> bool {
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
pub(super) async fn identify_release(tracks: &[Track], ident: &AlbumIdentity) -> crate::Result<Option<(OnlineRelease, MatchConfidence)>> {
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
                return rel
                    .map(|r| Some((r, MatchConfidence::Exact)))
                    .ok_or_else(|| crate::Error::PinnedReleaseGone { catalog: p.source.clone(), id: p.id.clone() });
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
