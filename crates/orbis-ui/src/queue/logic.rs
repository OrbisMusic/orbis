use crate::i18n::{t, tf};
use orbis_types::{LocaleId, Track, format_clock};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct PlayedMeta {
    pub pct: u8,
    pub at: Instant,
}

#[derive(Debug, Clone)]
pub struct QueueSnapshot {
    pub queue: Vec<String>,
    pub base_queue: Vec<String>,
    pub slot: usize,
}

#[derive(Debug, Clone, Default)]
pub struct QueueUiState {
    pub show_history: bool,
    pub header_menu_open: bool,
    pub radio_menu_open: bool,
    pub row_menu_slot: Option<usize>,
    pub undo: Option<QueueSnapshot>,
    pub played_meta: HashMap<String, PlayedMeta>,
    pub upcoming_limit: usize,
}

impl QueueUiState {
    pub fn has_open_menu(&self) -> bool {
        self.header_menu_open || self.radio_menu_open || self.row_menu_slot.is_some()
    }

    pub fn close_menus(&mut self) {
        self.header_menu_open = false;
        self.radio_menu_open = false;
        self.row_menu_slot = None;
    }

    pub fn upcoming_cap(&self) -> usize {
        if self.upcoming_limit == 0 { 100 } else { self.upcoming_limit }
    }
}

pub fn format_remaining_duration(seconds: f64) -> String {
    let total = if seconds.is_finite() { seconds.max(0.0).round() as u64 } else { 0 };
    if total >= 3600 {
        format!("{}h {:02}m", total / 3600, (total % 3600) / 60)
    } else {
        format_clock(total as f64)
    }
}

pub fn format_relative_ago(elapsed: Duration, locale: LocaleId) -> String {
    let secs = elapsed.as_secs();
    if secs < 45 {
        t(locale, "history.just_now").into()
    } else if secs < 90 {
        t(locale, "history.one_min_ago").into()
    } else if secs < 3600 {
        let mins = (secs / 60).to_string();
        tf(locale, "history.mins_ago", &[("n", &mins)])
    } else {
        let hrs = secs / 3600;
        if hrs == 1 {
            t(locale, "history.one_hour_ago").into()
        } else {
            let h = hrs.to_string();
            tf(locale, "history.hours_ago", &[("n", &h)])
        }
    }
}

pub fn remaining_summary_with<'a>(
    queue: &[String],
    slot: usize,
    elapsed: f64,
    lookup: impl Fn(&str) -> Option<&'a Track>,
) -> (usize, f64) {
    if queue.is_empty() || slot >= queue.len() {
        return (0, 0.0);
    }
    let dur = |id: &str| lookup(id).map(|t| t.duration).unwrap_or(0.0);
    let cur_rem = (dur(&queue[slot]) - elapsed.max(0.0)).max(0.0);
    let up_rem: f64 = queue.iter().skip(slot + 1).map(|id| dur(id)).sum();
    (queue.len() - slot, cur_rem + up_rem)
}

#[cfg(test)]
pub fn remaining_summary(tracks: &[Track], queue: &[String], slot: usize, elapsed: f64) -> (usize, f64) {
    let by_id: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    remaining_summary_with(queue, slot, elapsed, |id| by_id.get(id).copied())
}

pub fn count_orbit_radio_candidates(tracks: &[Track], seed_id: Option<&str>, limit: usize) -> usize {
    tracks.iter().filter(|t| Some(t.id.as_str()) != seed_id).take(limit).count()
}

pub fn reorder_slot(queue: &mut Vec<String>, current_slot: &mut usize, from: usize, to: usize) -> bool {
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

pub fn remove_slot(queue: &mut Vec<String>, current_slot: &mut usize, idx: usize) -> bool {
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

pub fn dedupe_upcoming(queue: &mut Vec<String>, slot: usize) -> usize {
    if slot >= queue.len() {
        return 0;
    }
    let mut seen: HashSet<String> = HashSet::with_capacity(queue.len() - slot);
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
pub fn retain_queued(base: &mut Vec<String>, queue: &[String]) {
    let live: HashSet<&str> = queue.iter().map(String::as_str).collect();
    base.retain(|id| live.contains(id.as_str()));
}

pub fn pick_orbit_radio_tracks(tracks: &[Track], queue: &[String], seed_id: Option<&str>, limit: usize) -> Vec<String> {
    if tracks.is_empty() || limit == 0 {
        return Vec::new();
    }
    let seed = seed_id.and_then(|id| tracks.iter().find(|t| t.id == id));
    let seed_genre = seed.map(|t| t.genre.as_str()).unwrap_or("");
    let seed_artist = seed.map(|t| t.artist.as_str()).unwrap_or("");
    let in_queue: HashSet<&str> = queue.iter().map(String::as_str).collect();
    let mut scored: Vec<(u8, String)> = tracks
        .iter()
        .filter(|t| Some(t.id.as_str()) != seed_id)
        .map(|t| {
            let unqueued = if in_queue.contains(t.id.as_str()) { 0 } else { 4 };
            let genre = if !seed_genre.is_empty() && t.genre.eq_ignore_ascii_case(seed_genre) { 2 } else { 0 };
            let diff_artist = if !seed_artist.is_empty() && !t.artist.eq_ignore_ascii_case(seed_artist) { 1 } else { 0 };
            (unqueued + genre + diff_artist, t.id.clone())
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().take(limit).map(|(_, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk_track(id: &str, artist: &str, genre: &str, duration: f64) -> Track {
        Track {
            id: id.into(), title: id.into(), album: "A".into(), artist: artist.into(),
            genre: genre.into(), duration, sample_rate: 96_000, bit_depth: 24,
            format: "FLAC".into(), is_lossy: false, is_dsd: false, wave: vec![],
            cover_path: None, audio_path: PathBuf::new(),
        }
    }

    #[test]
    fn remaining_summary_counts_current_remainder_and_upcoming() {
        let tracks = vec![mk_track("a", "X", "Jazz", 210.0), mk_track("b", "Y", "Jazz", 180.0)];
        let q = vec!["a".into(), "b".into()];
        let (cnt, secs) = remaining_summary(&tracks, &q, 0, 120.0);
        assert_eq!(cnt, 2);
        assert!((secs - 270.0).abs() < 1e-6);
        assert_eq!(format_remaining_duration(90.0), "1:30");
        assert_eq!(format_remaining_duration(3720.0), "1h 02m");
    }

    #[test]
    fn reorder_remove_and_dedupe_keep_slot_consistent() {
        let mut q = vec!["a".into(), "b".into(), "c".into(), "b".into(), "d".into()];
        let mut slot = 1;
        assert!(reorder_slot(&mut q, &mut slot, 4, 2));
        assert_eq!(q, vec!["a", "b", "d", "c", "b"]);
        assert_eq!(slot, 1);
        assert_eq!(dedupe_upcoming(&mut q, slot), 1);
        assert_eq!(q, vec!["a", "b", "d", "c"]);
        assert!(remove_slot(&mut q, &mut slot, 0));
        assert_eq!(slot, 0);
        assert_eq!(q[slot], "b");
    }

    #[test]
    fn orbit_radio_prefers_unqueued_same_genre_different_artist() {
        let tracks = vec![
            mk_track("seed", "Artist1", "Jazz", 200.0),
            mk_track("same_g", "Artist2", "Jazz", 200.0),
            mk_track("other_g", "Artist3", "Rock", 200.0),
        ];
        let picks = pick_orbit_radio_tracks(&tracks, &["seed".into()], Some("seed"), 2);
        assert_eq!(picks, vec!["same_g", "other_g"]);
        assert_eq!(count_orbit_radio_candidates(&tracks, Some("seed"), 8), 2);
        assert_eq!(count_orbit_radio_candidates(&tracks, Some("seed"), 1), 1);
    }

    #[test]
    fn retain_queued_drops_removed_ids_and_keeps_order() {
        let mut base: Vec<String> = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let shuffled: Vec<String> = vec!["c".into(), "a".into(), "d".into()];
        retain_queued(&mut base, &shuffled);
        assert_eq!(base, vec!["a", "c", "d"]);
        retain_queued(&mut base, &[]);
        assert!(base.is_empty());
    }

    #[test]
    fn dedupe_noop_and_remove_restore_preserve_queue_invariants() {
        let mut q = vec!["a".into(), "b".into(), "c".into()];
        let mut slot = 0;
        assert_eq!(dedupe_upcoming(&mut q, slot), 0);
        let snap = QueueSnapshot { queue: q.clone(), base_queue: q.clone(), slot };
        assert!(remove_slot(&mut q, &mut slot, 0));
        assert_eq!(q[slot], "b");
        assert_ne!(snap.queue.get(snap.slot), q.get(slot));
    }
}
