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
    let mut q: Vec<String> = vec!["a".into(), "b".into(), "c".into(), "b".into(), "d".into()];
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
