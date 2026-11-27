use crate::genre_catalog::{GENRE_ENCYCLOPEDIA, resolve_track_genre};
use orbis_types::Track;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_NEW_PLAYLIST_NAME: &str = "New Session";

pub fn cmp_ci(a: &str, b: &str) -> Ordering {
    a.chars().flat_map(char::to_lowercase).cmp(b.chars().flat_map(char::to_lowercase))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GenreSort {
    #[default]
    ByAlbums,
    Alphabetical,
}

impl GenreSort {
    pub fn toggle(self) -> Self {
        match self {
            Self::ByAlbums => Self::Alphabetical,
            Self::Alphabetical => Self::ByAlbums,
        }
    }
}

pub struct GenreGroup<'a> {
    pub name: String,
    pub album_count: usize,
    pub lead: Option<&'a Track>,
    pub tracks: Vec<&'a Track>,
}

/// Groups real library tracks by resolved music genre, optionally including all 27 canonical genres.
pub fn group_genres(tracks: &[Track], sort: GenreSort, include_all: bool) -> Vec<GenreGroup<'_>> {
    let has_local = tracks.iter().any(|t| t.id.starts_with("local-"));
    let mut idx_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<(String, HashSet<String>, Vec<&Track>)> = Vec::new();
    for track in tracks {
        if has_local && !track.id.starts_with("local-") {
            continue;
        }
        let display = resolve_track_genre(track);
        let key = display.to_lowercase();
        let alb = track.cluster_key();
        if let Some(&idx) = idx_by_key.get(&key) {
            groups[idx].1.insert(alb);
            groups[idx].2.push(track);
        } else {
            idx_by_key.insert(key, groups.len());
            let mut albs = HashSet::new();
            albs.insert(alb);
            groups.push((display, albs, vec![track]));
        }
    }
    let mut out: Vec<GenreGroup<'_>> = groups
        .into_iter()
        .map(|(name, albs, list)| {
            let lead = list.iter().copied().find(|t| t.cover_path.is_some()).or_else(|| list.first().copied());
            GenreGroup { name, album_count: albs.len(), lead, tracks: list }
        })
        .collect();
    if include_all {
        for meta in GENRE_ENCYCLOPEDIA {
            if !idx_by_key.contains_key(&meta.name.to_lowercase()) {
                out.push(GenreGroup { name: meta.name.into(), album_count: 0, lead: None, tracks: Vec::new() });
            }
        }
    }
    match sort {
        GenreSort::ByAlbums => out.sort_by(|a, b| {
            b.album_count
                .cmp(&a.album_count)
                .then_with(|| b.tracks.len().cmp(&a.tracks.len()))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        }),
        GenreSort::Alphabetical => {
            out.sort_by_key(|a| a.name.to_lowercase());
        }
    }
    out
}

pub struct AlbumGroup<'a> {
    pub key: String,
    pub lead: &'a Track,
    pub tracks: Vec<&'a Track>,
}

/// Groups tracks into unique album editions preserving first-seen order.
pub fn group_albums(tracks: &[Track]) -> Vec<AlbumGroup<'_>> {
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<AlbumGroup<'_>> = Vec::new();
    for track in tracks {
        let key = track.cluster_key();
        if let Some(&idx) = index_by_key.get(&key) {
            groups[idx].tracks.push(track);
        } else {
            index_by_key.insert(key.clone(), groups.len());
            groups.push(AlbumGroup { key, lead: track, tracks: vec![track] });
        }
    }
    groups
}

/// Zero-clone album grouping over borrowed track references.
pub fn group_albums_refs<'a>(tracks: &[&'a Track]) -> Vec<AlbumGroup<'a>> {
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<AlbumGroup<'a>> = Vec::new();
    for &track in tracks {
        let key = track.cluster_key();
        if let Some(&idx) = index_by_key.get(&key) {
            groups[idx].tracks.push(track);
        } else {
            index_by_key.insert(key.clone(), groups.len());
            groups.push(AlbumGroup { key, lead: track, tracks: vec![track] });
        }
    }
    groups
}

/// Returns all tracks sharing the album cluster of `seed_track_id`.
pub fn tracks_in_album<'a>(tracks: &'a [Track], seed_track_id: &str) -> Vec<&'a Track> {
    let Some(seed) = tracks.iter().find(|t| t.id == seed_track_id) else {
        return Vec::new();
    };
    let target_key = seed.cluster_key();
    tracks.iter().filter(|t| t.cluster_key() == target_key).collect()
}

/// Shared search predicate for both preview rows and Enter submission.
pub fn track_matches_query(t: &Track, query_lower: &str) -> bool {
    t.title.to_lowercase().contains(query_lower)
        || t.artist.to_lowercase().contains(query_lower)
        || t.album.to_lowercase().contains(query_lower)
        || t.genre.to_lowercase().contains(query_lower)
}

pub fn fresh_shuffle_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    nanos ^ 0xA076_1D64_78BD_642F
}

/// In-place Fisher–Yates shuffle using SplitMix64 (no external RNG crate needed).
pub fn fisher_yates_shuffle(items: &mut [String], mut state: u64) {
    if items.len() < 2 {
        return;
    }
    let mut next_u64 = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for i in (1..items.len()).rev() {
        let j = (next_u64() as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Places `base[anchor]` first and shuffles the remaining items.
pub fn build_shuffled_queue(base: &[String], anchor: usize, seed: u64) -> Vec<String> {
    if base.is_empty() {
        return Vec::new();
    }
    let idx = anchor.min(base.len() - 1);
    let chosen = base[idx].clone();
    let mut rest: Vec<String> = base
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != idx)
        .map(|(_, id)| id.clone())
        .collect();
    fisher_yates_shuffle(&mut rest, seed);
    let mut out = Vec::with_capacity(base.len());
    out.push(chosen);
    out.extend(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk_track(id: &str, title: &str, album: &str, artist: &str, genre: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: album.into(),
            artist: artist.into(),
            genre: genre.into(),
            duration: 180.0,
            sample_rate: 48_000,
            bit_depth: 24,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![100; 8],
            cover_path: None,
            audio_path: PathBuf::from("demo.flac"),
        }
    }

    #[test]
    fn groups_multi_track_albums_and_matches_genre_queries() {
        let tracks = vec![
            mk_track("1", "So What", "Kind of Blue (Remaster)", "Miles Davis", "Jazz"),
            mk_track("2", "Freddie Freeloader", "Kind of Blue", "Miles Davis", "Jazz"),
            mk_track("3", "Midnight", "Nocturne", "Nils Frahm", "Ambient"),
        ];
        let albums = group_albums(&tracks);
        assert_eq!(albums.len(), 2);
        assert_eq!(albums[0].tracks.len(), 2);
        assert_eq!(tracks_in_album(&tracks, "2").len(), 2);
        assert!(track_matches_query(&tracks[0], "jazz"));
        assert!(!track_matches_query(&tracks[2], "jazz"));

        let by_alb = group_genres(&tracks, GenreSort::ByAlbums, false);
        assert_eq!(by_alb.len(), 2);
        assert_eq!(by_alb[0].name, "Jazz");
        assert_eq!(by_alb[0].album_count, 1);
        assert_eq!(by_alb[0].tracks.len(), 2);
        let alpha = group_genres(&tracks, GenreSort::Alphabetical, false);
        assert_eq!(alpha[0].name, "Ambient");

        let all_by_alb = group_genres(&tracks, GenreSort::ByAlbums, true);
        assert_eq!(all_by_alb.len(), 27);
        assert_eq!(all_by_alb[0].name, "Jazz");
        assert_eq!(all_by_alb[1].name, "Ambient");
        assert_eq!(all_by_alb[2].tracks.len(), 0);
        let all_alpha = group_genres(&tracks, GenreSort::Alphabetical, true);
        assert_eq!(all_alpha[0].name, "Ambient");
        assert_eq!(all_alpha[1].name, "Avant-Garde");
    }

    #[test]
    fn shuffle_keeps_anchor_first_and_permutes_remaining_tracks() {
        let base: Vec<String> = (0..10).map(|i| format!("t-{i}")).collect();
        let shuffled = build_shuffled_queue(&base, 3, 0xDEAD_BEEF_1234_5678);
        assert_eq!(shuffled.len(), base.len());
        assert_eq!(shuffled[0], "t-3");
        let mut sorted = shuffled.clone();
        sorted.sort();
        let mut expected = base.clone();
        expected.sort();
        assert_eq!(sorted, expected);
        let mut reversed_rest: Vec<String> = base.iter().filter(|id| *id != "t-3").cloned().collect();
        reversed_rest.reverse();
        assert_ne!(&shuffled[1..], reversed_rest.as_slice());
    }
}
