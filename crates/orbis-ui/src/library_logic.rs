use orbis_types::Track;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_NEW_PLAYLIST_NAME: &str = "New Session";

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
