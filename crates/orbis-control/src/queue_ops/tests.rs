use super::gapless_slot;
use crate::{CoreHandle, OrbisCore};
use orbis_db::OrbisDb;
use orbis_types::{CoreSnapshot, OrbisCommand, OrbisResponse, PlaybackPolicy, Track};
use std::path::PathBuf;

mod edits;
mod restore;

fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: format!("Track {id}"),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: PathBuf::from(format!("/tmp/nonexistent-{id}.flac")),
    }
}

fn tracks(ids: &[&str]) -> Vec<Track> {
    ids.iter().map(|id| track(id)).collect()
}

/// `ids` with the first one a silent 60 s WAV, so playing it does not fail and clear `playing`.
fn playable(dir: &std::path::Path, ids: &[&str]) -> Vec<Track> {
    let (rate, frames) = (8_000_u32, 8_000 * 60_u32);
    let data = frames * 4;
    let mut b = Vec::with_capacity(44 + data as usize);
    for chunk in [
        &b"RIFF"[..],
        &(36 + data).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &rate.to_le_bytes(),
        &(rate * 4).to_le_bytes(),
        &4_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &data.to_le_bytes(),
    ] {
        b.extend_from_slice(chunk);
    }
    b.resize(44 + data as usize, 0);
    let wav = dir.join("silent.wav");
    std::fs::write(&wav, b).unwrap();
    let mut all = tracks(ids);
    all[0].audio_path = wav;
    all
}

/// Every track playable (60 s of silence), so play state survives a reload in the engine.
fn all_playable(dir: &std::path::Path, ids: &[&str]) -> Vec<Track> {
    let mut all = playable(dir, ids);
    let wav = all[0].audio_path.clone();
    for t in &mut all {
        t.audio_path = wav.clone();
    }
    all
}

/// The whole (small) test queue, through the window command clients use.
fn ids(core: &CoreHandle) -> Vec<String> {
    match core.send_blocking(OrbisCommand::QueueWindow { start: 0, limit: 500 }) {
        OrbisResponse::QueueWindow { ids, .. } => ids,
        other => panic!("expected a window, got {other:?}"),
    }
}

/// A fresh database: the core's start ingests its library, so every track has the catalog row the queue holds.
fn open_db(dir: &std::path::Path) -> OrbisDb {
    OrbisDb::open(&dir.join("orbis.sqlite")).unwrap()
}

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("orbis-core-queue-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn snap(core: &CoreHandle, cmd: OrbisCommand) -> CoreSnapshot {
    match core.send_blocking(cmd) {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

fn replace(core: &CoreHandle, ids: Vec<String>, pos: u64, autoplay: bool) -> CoreSnapshot {
    snap(core, OrbisCommand::ReplaceQueue { fill: orbis_types::QueueFill::Ids { ids, pos, shuffle_seed: None }, autoplay, start_sec: 0.0 })
}

fn set_queue(core: &CoreHandle, ids: &[&str], slot: usize) -> CoreSnapshot {
    let queue_ids = ids.iter().map(|s| s.to_string()).collect();
    replace(core, queue_ids, slot as u64, true)
}

fn edit(core: &CoreHandle, edit: orbis_types::QueueEdit) -> CoreSnapshot {
    snap(core, OrbisCommand::QueueEdit { edit })
}

fn current(s: &CoreSnapshot) -> &str {
    s.current_track.as_ref().map_or("", |t| t.id.as_str())
}

#[test]
fn snapshot_carries_window_not_whole_queue() {
    let dir = fresh_dir("window");
    let ids: Vec<String> = (0..1000).map(|i| format!("t{i}")).collect();
    let core = OrbisCore::start(&dir, open_db(&dir), ids.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
    let s = replace(&core, ids.clone(), 10, false);
    assert_eq!(s.protocol, 2);
    assert_eq!(s.queue_len, 1000);
    assert_eq!(s.upcoming.len(), 50);
    assert_eq!(s.upcoming, ids[11..61]);
    assert_eq!(s.remaining_secs, 989.0 * 180.0);
    let rev = s.queue_rev;
    let s = snap(&core, OrbisCommand::EnqueueTrack { track_id: "t5".into() });
    assert!(s.queue_rev != rev, "an edit moves the rev");
    assert_eq!(s.queue_len, 1001);
    let s = replace(&core, ids[..3].to_vec(), 2, false);
    assert!(s.upcoming.is_empty());
    assert_eq!(s.remaining_secs, 0.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn next_prev_wrap_and_gapless_advance_as_before() {
    let dir = fresh_dir("step");
    let core = OrbisCore::start(&dir, open_db(&dir), tracks(&["a", "b", "c"])).unwrap();
    snap(&core, OrbisCommand::GetSnapshot);
    assert_eq!(ids(&core), ["a", "b", "c"], "an empty store fills from the library");
    assert_eq!(snap(&core, OrbisCommand::Prev).slot, 2, "prev wraps to the end");
    let s = snap(&core, OrbisCommand::Next);
    assert_eq!((s.slot, s.current_track.map(|t| t.id)), (0, Some("a".into())), "next wraps to the start");
    assert_eq!(snap(&core, OrbisCommand::Next).slot, 1);
    assert_eq!(gapless_slot(3, 0), Some(1));
    assert_eq!(gapless_slot(3, 1), Some(2));
    assert_eq!(gapless_slot(3, 2), None, "the last track ends; the UI decides what follows");
    assert_eq!(gapless_slot(0, 0), None);
    let s = snap(&core, OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::ClearAll });
    assert_eq!((s.queue_len, s.playing), (0, false), "clearing stops");
    assert_eq!(snap(&core, OrbisCommand::Next).queue_len, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn play_track_enqueue_next_inserts_after_slot() {
    let dir = fresh_dir("play-track");
    // t9 is in the library (so it has a catalog row) but not in the queue.
    let core = OrbisCore::start(&dir, open_db(&dir), playable(&dir, &["t2", "t1", "t3", "t4", "t9"])).unwrap();
    set_queue(&core, &["t1", "t2", "t3"], 1);
    let play = |id: &str, policy| snap(&core, OrbisCommand::PlayTrack { track_id: id.into(), policy });
    let s = play("t4", PlaybackPolicy::EnqueueNext);
    assert_eq!((ids(&core), s.slot), (vec!["t1".to_string(), "t2".into(), "t4".into(), "t3".into()], 1));
    assert_eq!(s.upcoming, ["t4", "t3"]);
    let s = play("t3", PlaybackPolicy::InterruptCurrent);
    assert_eq!((s.slot, s.queue_len), (3, 4), "a queued track is jumped to");
    let s = play("t9", PlaybackPolicy::InterruptCurrent);
    assert_eq!((s.slot, s.queue_len), (4, 5), "an unqueued track is appended and played");
    assert_eq!(ids(&core)[4], "t9");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orbit_enqueue_next_splices_after_slot() {
    let dir = fresh_dir("orbit");
    let core = OrbisCore::start(&dir, open_db(&dir), all_playable(&dir, &["t1", "t2", "t3", "t4"])).unwrap();
    set_queue(&core, &["t1", "t2"], 0);
    let orbit = |policy| snap(&core, OrbisCommand::StartOrbitRadio { seed_track_id: String::new(), limit: 0, policy });
    // Nothing is analysed, so the picks are the seed's genre in library order.
    let s = orbit(PlaybackPolicy::EnqueueNext);
    assert_eq!((ids(&core), s.slot), (vec!["t1".to_string(), "t2".into(), "t3".into(), "t4".into(), "t2".into()], 0));
    let s = orbit(PlaybackPolicy::InterruptCurrent);
    assert_eq!((ids(&core), s.slot, s.playing), (vec!["t2".to_string(), "t3".into(), "t4".into()], 0, true));
    let _ = std::fs::remove_dir_all(&dir);
}
