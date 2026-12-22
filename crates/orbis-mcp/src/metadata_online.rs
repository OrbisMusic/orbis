//! Verified metadata from public catalogs: iTunes Search first, MusicBrainz (+ Cover Art Archive) as fallback
//! for albums and tracks; MusicBrainz + Wikidata + Wikipedia for artists. Results are only used inside the app
//! (DB + app-support image files); nothing here writes to the user's audio files.

mod artist;
mod discogs;
mod http;
mod release;
mod text;
mod track;

pub use artist::lookup_artist;
pub use discogs::{discogs_candidates, discogs_release_by_id};
pub(crate) use http::get_json;
pub use http::{acoustid_refused, download_image, download_image_bytes, in_background};
pub use release::{itunes_release_by_id, lookup_release, lookup_release_with_credits, mb_release_by_id, release_candidates};
pub use text::norm;
pub(crate) use text::{similarity, strip_track_prefix, words};
pub use track::{lookup_track, lookup_track_acoustic, match_tracks};

#[cfg(test)]
use http::{save_content_addressed, url_allowed};
use orbis_types::MetadataCredit;
#[cfg(test)]
use orbis_types::Track;
#[cfg(test)]
use release::mb_release;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
use text::mb_relation_credits;
#[cfg(test)]
use track::{acoustid_best_recording, track_query_candidates};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct OnlineTrack {
    pub title: String,
    pub track_number: Option<u16>,
    pub disc_number: Option<u16>,
    pub duration_secs: Option<f64>,
    pub isrc: Option<String>,
    /// MusicBrainz recording-level relationships for this track only.
    pub credits: Vec<MetadataCredit>,
}

#[derive(Debug, Clone, Default)]
pub struct OnlineRelease {
    pub source: &'static str,
    pub album_title: String,
    pub artist: String,
    pub release_date: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub copyright: Option<String>,
    pub country: Option<String>,
    pub catalog_number: Option<String>,
    pub barcode: Option<String>,
    pub release_type: Option<String>,
    pub total_tracks: Option<u16>,
    pub total_discs: Option<u16>,
    pub mb_release_id: Option<String>,
    pub itunes_collection_id: Option<u64>,
    pub cover_url: Option<String>,
    pub tracks: Vec<OnlineTrack>,
    /// MusicBrainz release-level relationships (whole album); per-track ones live on `OnlineTrack::credits`.
    pub credits: Vec<MetadataCredit>,
}

/// What the local files say about the release, used to reject text matches that cannot be it.
#[derive(Debug, Clone, Copy, Default)]
pub struct MatchHints {
    /// Files of this album in the library (a lower bound on the release's track count).
    pub local_tracks: usize,
    /// `TOTALTRACKS` from the tags, when tagged.
    pub tag_total: Option<u16>,
    /// Release year from the tags, when tagged.
    pub year: Option<u16>,
}

/// Whether a catalog release with this track count and year could hold the local files. Unknown values never reject.
pub fn plausible(candidate_tracks: Option<u16>, candidate_year: Option<u16>, hints: &MatchHints) -> bool {
    let tracks_ok = match (candidate_tracks, hints.tag_total) {
        (Some(c), Some(t)) => c.abs_diff(t) <= 1,
        // Partial albums are common: without a tagged total the files only set a minimum.
        (Some(c), None) => usize::from(c) >= hints.local_tracks,
        (None, _) => true,
    };
    let year_ok = match (candidate_year, hints.year) {
        (Some(c), Some(y)) => c.abs_diff(y) <= 1,
        _ => true,
    };
    tracks_ok && year_ok
}

/// One release a user can pick in the "Wrong match?" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseCandidate {
    pub source: &'static str,
    /// MusicBrainz release MBID, or the iTunes collection id as text.
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub track_count: Option<u16>,
    pub label: Option<String>,
    pub country: Option<String>,
    pub format: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct OnlineArtist {
    pub name: String,
    pub artist_type: Option<String>,
    pub country: Option<String>,
    pub origin: Option<String>,
    pub active_from: Option<String>,
    pub active_until: Option<String>,
    pub members: Vec<String>,
    pub genres: Vec<String>,
    pub official_url: Option<String>,
    pub mb_id: String,
    pub wikidata_id: Option<String>,
    pub wiki_extract: Option<String>,
    pub wiki_url: Option<String>,
    pub image_url: Option<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

/// Live catalog check: `cargo test -p orbis-mcp live_catalog -- --ignored --nocapture`.
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod live;
