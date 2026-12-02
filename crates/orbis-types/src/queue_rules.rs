//! Queue edit rules shared by the UI's Vec queue and `orbis_db::queue_store::QueueModel`.

use std::collections::HashSet;
use std::hash::Hash;

pub fn reorder_slot<T>(queue: &mut Vec<T>, current_slot: &mut usize, from: usize, to: usize) -> bool {
    if from == to || from >= queue.len() || to >= queue.len() {
        return false;
    }
    let item = queue.remove(from);
    queue.insert(to, item);
    if *current_slot == from {
        *current_slot = to;
    } else if from < *current_slot && to >= *current_slot {
        *current_slot -= 1;
    } else if from > *current_slot && to <= *current_slot {
        *current_slot += 1;
    }
    true
}

pub fn remove_slot<T>(queue: &mut Vec<T>, current_slot: &mut usize, idx: usize) -> bool {
    if idx >= queue.len() {
        return false;
    }
    queue.remove(idx);
    if queue.is_empty() {
        *current_slot = 0;
    } else if idx < *current_slot {
        *current_slot -= 1;
    } else if *current_slot >= queue.len() {
        *current_slot = queue.len() - 1;
    }
    true
}

pub fn dedupe_upcoming<T: Clone + Eq + Hash>(queue: &mut Vec<T>, slot: usize) -> usize {
    if slot >= queue.len() {
        return 0;
    }
    let mut seen: HashSet<T> = HashSet::with_capacity(queue.len() - slot);
    seen.insert(queue[slot].clone());
    let mut write = slot + 1;
    let mut removed = 0_usize;
    for read in (slot + 1)..queue.len() {
        if seen.insert(queue[read].clone()) {
            if write != read {
                queue.swap(write, read);
            }
            write += 1;
        } else {
            removed += 1;
        }
    }
    queue.truncate(write);
    removed
}

/// Shuffle-mode removals: drop base entries whose id no longer appears anywhere in the live queue.
pub fn retain_queued<T: AsRef<str>>(base: &mut Vec<T>, queue: &[T]) {
    let live: HashSet<&str> = queue.iter().map(AsRef::as_ref).collect();
    base.retain(|id| live.contains(id.as_ref()));
}

/// Orbit Radio picks: unqueued first, then the seed's genre, then other artists; the seed itself never.
pub fn pick_orbit_radio_tracks(tracks: &[crate::Track], queue: &[impl AsRef<str>], seed_id: Option<&str>, limit: usize) -> Vec<String> {
    if tracks.is_empty() || limit == 0 {
        return Vec::new();
    }
    let seed = seed_id.and_then(|id| tracks.iter().find(|t| t.id == id));
    let seed_genre = seed.map(|t| t.primary_genre()).unwrap_or("");
    let seed_artist = seed.map(|t| t.artist.as_str()).unwrap_or("");
    let in_queue: HashSet<&str> = queue.iter().map(AsRef::as_ref).collect();
    // Only the top `limit` are needed: (score desc, library position) is the old stable sort's order, picked in O(n).
    let mut scored: Vec<(std::cmp::Reverse<u8>, usize)> = tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| Some(t.id.as_str()) != seed_id)
        .map(|(i, t)| {
            let unqueued = if in_queue.contains(t.id.as_str()) { 0 } else { 4 };
            let genre = if !seed_genre.is_empty() && t.primary_genre().eq_ignore_ascii_case(seed_genre) { 2 } else { 0 };
            let diff_artist = if !seed_artist.is_empty() && !t.artist.eq_ignore_ascii_case(seed_artist) { 1 } else { 0 };
            (std::cmp::Reverse(unqueued + genre + diff_artist), i)
        })
        .collect();
    if scored.len() > limit {
        scored.select_nth_unstable(limit - 1);
        scored.truncate(limit);
    }
    scored.sort_unstable();
    scored.into_iter().map(|(_, i)| tracks[i].id.clone()).collect()
}

#[cfg(test)]
mod radio_tests {
    use super::pick_orbit_radio_tracks;
    use crate::Track;

    fn track(i: usize) -> Track {
        Track {
            id: format!("t{i}"),
            title: String::new(),
            album: String::new(),
            artist: format!("a{}", i % 3),
            genre: ["Jazz", "Rock"][i % 2].into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: Default::default(),
        }
    }

    #[test]
    fn top_picks_match_a_stable_full_sort() {
        let tracks: Vec<Track> = (0..200).map(track).collect();
        let queued: Vec<String> = (0..200).step_by(7).map(|i| format!("t{i}")).collect();
        for limit in [0, 1, 5, 37, 199, 500] {
            // The previous implementation: score everything, stable sort by score, take `limit`.
            let seed = &tracks[4];
            let mut all: Vec<(u8, String)> = tracks
                .iter()
                .filter(|t| t.id != seed.id)
                .map(|t| {
                    let unqueued = if queued.contains(&t.id) { 0 } else { 4 };
                    let genre = if t.primary_genre().eq_ignore_ascii_case(seed.primary_genre()) { 2 } else { 0 };
                    let other = if !t.artist.eq_ignore_ascii_case(&seed.artist) { 1 } else { 0 };
                    (unqueued + genre + other, t.id.clone())
                })
                .collect();
            all.sort_by_key(|a| std::cmp::Reverse(a.0));
            let want: Vec<String> = all.into_iter().take(limit).map(|(_, id)| id).collect();
            assert_eq!(pick_orbit_radio_tracks(&tracks, &queued, Some("t4"), limit), want, "limit {limit}");
        }
    }
}
