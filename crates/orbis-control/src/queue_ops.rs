use crate::core_bus::OrbisCore;
use orbis_analysis::OrbitIndex;
use orbis_db::QueueStore;
use orbis_db::queue_store::{QueueEntry, QueueModel};
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{OrbisResponse, PlaybackPolicy, Track};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Queue edits are saved this long after the first unsaved one; later edits ride along.
const SAVE_DELAY: Duration = Duration::from_secs(1);
/// Ids after the slot that every snapshot carries.
pub(crate) const UPCOMING: u64 = 50;

/// The one thread that writes the queue tables (see `QueueStore::save`); the newest pending copy wins.
pub(crate) struct QueueSaver {
    tx: mpsc::Sender<(QueueModel, u64)>,
    thread: JoinHandle<()>,
    /// (rev, slot) last handed to the thread.
    saved: Option<(u64, u64)>,
    dirty_since: Option<Instant>,
}

/// The slot the engine moved to on its own after a gapless transition; None at the end (the UI's `move_track` decides).
pub(crate) fn gapless_slot(len: u64, slot: u64) -> Option<u64> {
    (slot + 1 < len).then_some(slot + 1)
}

/// The saved queue and slot; else the legacy kv queue (once; slot 0 until the UI's `SetQueue`); else the library in
/// library order. No saver when the database cannot be opened or read, so a failed read never overwrites the saved queue.
pub(crate) fn restore_queue(db_path: &Path, tracks: &[Track], index: &HashMap<String, usize>) -> (QueueModel, u64, Option<QueueSaver>) {
    let library_queue = || {
        let mut q = QueueModel::default();
        q.replace(tracks.iter().map(|t| QueueEntry::new(t.id.as_str(), t.duration as f32)).collect(), None);
        q
    };
    let conn = match orbis_db::open_rw_connection(db_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("orbis: queue store unavailable, the queue will not be saved: {e}");
            return (library_queue(), 0, None);
        }
    };
    let (mut queue, slot, saved) = match QueueStore::load(&conn) {
        Ok(Some((q, slot))) => {
            let mark = (q.rev(), slot);
            (q, slot, Some(mark))
        }
        Ok(None) => {
            let dur_of = |id: &str| index.get(id).map(|&i| tracks[i].duration as f32);
            let legacy = QueueStore::migrate_legacy(&conn, dur_of).unwrap_or_else(|e| {
                eprintln!("orbis: legacy queue not migrated: {e}");
                None
            });
            (legacy.unwrap_or_default(), 0, None)
        }
        Err(e) => {
            eprintln!("orbis: saved queue unreadable, the queue will not be saved: {e}");
            return (library_queue(), 0, None);
        }
    };
    if queue.len() == 0 {
        let order = LibraryQuery { sort: QuerySort::Index, ..Default::default() };
        let entries = QueueStore::fill_from_query(&conn, &order).unwrap_or_default();
        // A fresh install's catalog is filled by the UI's first display sync, which may not have run yet.
        if entries.is_empty() { queue = library_queue() } else { queue.replace(entries, None); }
    }
    let slot = slot.min(queue.len().saturating_sub(1));
    let (tx, rx) = mpsc::channel::<(QueueModel, u64)>();
    let spawned = thread::Builder::new().name("orbis-queue-save".into()).spawn(move || {
        while let Ok(mut job) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                job = newer;
            }
            if let Err(e) = QueueStore::save(&conn, &job.0, job.1) {
                eprintln!("orbis: queue save failed: {e}");
            }
        }
    });
    let saver = spawned.ok().map(|thread| QueueSaver { tx, thread, saved, dirty_since: None });
    (queue, slot, saver)
}

impl OrbisCore {
    pub(crate) fn queue_entry(&self, id: String) -> QueueEntry {
        let dur = self.track(&id).map_or(0.0, |t| t.duration as f32);
        QueueEntry::new(id, dur)
    }

    /// Hands a copy of the queue to the saver once it has been unsaved for `SAVE_DELAY`, or now with `flush`.
    pub(crate) fn poll_queue_save(&mut self, flush: bool) {
        let mark = (self.queue.rev(), self.slot);
        let Some(saver) = self.queue_saver.as_mut() else { return };
        if saver.saved == Some(mark) {
            saver.dirty_since = None;
            return;
        }
        let since = *saver.dirty_since.get_or_insert_with(Instant::now);
        if flush || since.elapsed() >= SAVE_DELAY {
            let _ = saver.tx.send((self.queue.persist_copy(), self.slot));
            saver.saved = Some(mark);
            saver.dirty_since = None;
        }
    }

    /// On core shutdown: saves what is pending and waits for the write to finish.
    pub(crate) fn close_queue_saver(&mut self) {
        self.poll_queue_save(true);
        if let Some(QueueSaver { tx, thread, .. }) = self.queue_saver.take() {
            drop(tx);
            let _ = thread.join();
        }
    }

    pub(crate) fn step_queue(&mut self, delta: i64) -> OrbisResponse {
        let len = self.queue.len();
        if len == 0 { return OrbisResponse::Snapshot(self.snapshot()); }
        self.slot = (self.slot as i64 + delta).rem_euclid(len as i64) as u64;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, self.playing);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn handle_play_track(&mut self, track_id: String, policy: PlaybackPolicy) -> OrbisResponse {
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            let entry = self.queue_entry(track_id);
            self.queue.insert_next(entry, self.slot);
            self.preload_next_slot();
            self.emit_state_and_ledger();
            return OrbisResponse::Snapshot(self.snapshot());
        }
        if let Some(pos) = self.queue.position_of(&track_id) { self.slot = pos; }
        else {
            let entry = self.queue_entry(track_id);
            self.queue.append(vec![entry]);
            self.slot = self.queue.len() - 1;
        }
        self.playing = true;
        if let Some(tr) = self.current_track().cloned() {
            self.audio.load(tr.audio_path, 0.0, tr.duration, true);
            self.loaded_track_id = Some(tr.id);
            self.sync_dsp();
            self.preload_next_slot();
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }

    pub(crate) fn handle_orbit(&mut self, seed: String, limit: usize, policy: PlaybackPolicy) -> OrbisResponse {
        let seed_id = if seed.is_empty() { self.queue.id_at(self.slot).map(String::from).unwrap_or_default() } else { seed };
        // Parsing every analysed track's vector is too slow per request at 300K tracks: rebuild only on change.
        let count = self.db.analysis_count().unwrap_or(0);
        let pairs = orbis_analysis::orbit_pairs(&self.db.play_history().unwrap_or_default());
        let cache = match self.orbit_cache.take() {
            Some(c) if c.0 == count && c.1 == pairs => c,
            _ => {
                let idx = OrbitIndex::build_personalized(self.db.list_tracks_with_embeddings().unwrap_or_default(), &pairs);
                (count, pairs, idx)
            }
        };
        let cap = if limit == 0 { 15 } else { limit.min(100) };
        let mut picks: Vec<String> = cache.2.nearest(&seed_id, cap).into_iter().map(|(id, _)| id).collect();
        self.orbit_cache = Some(cache);
        // Fallback when tracks are still undergoing background analysis: match same genre/different track.
        if picks.is_empty() {
            let seed_genre = self.track(&seed_id).map(|t| t.primary_genre().to_string()).unwrap_or_default();
            if seed_genre.is_empty() {
                return OrbisResponse::Error { code: "orbit_no_seed".into(), message: "seed track is not analysed yet and has no genre to match".into() };
            }
            picks = self
                .tracks
                .iter()
                .filter(|t| t.id != seed_id && t.primary_genre().eq_ignore_ascii_case(&seed_genre))
                .take(cap)
                .map(|t| t.id.clone())
                .collect();
        }
        if self.playing && policy == PlaybackPolicy::EnqueueNext {
            // Each lands at slot + 1, so the last pick goes in first.
            for id in picks.into_iter().rev() {
                let entry = self.queue_entry(id);
                self.queue.insert_next(entry, self.slot);
            }
            self.preload_next_slot();
        } else if !picks.is_empty() {
            let entries = picks.into_iter().map(|id| self.queue_entry(id)).collect();
            self.queue.replace(entries, None);
            self.slot = 0;
            self.playing = true;
            if let Some(tr) = self.current_track().cloned() {
                self.audio.load(tr.audio_path, 0.0, tr.duration, true);
                self.loaded_track_id = Some(tr.id);
                self.sync_dsp();
                self.preload_next_slot();
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::gapless_slot;
    use crate::{CoreHandle, OrbisCore};
    use orbis_db::{OrbisStore, PersistedSession, QueueStore};
    use orbis_types::{CoreSnapshot, OrbisCommand, OrbisResponse, PlaybackPolicy, Track};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn track(id: &str) -> Track {
        Track {
            id: id.into(), title: format!("Track {id}"), album: "Album".into(), artist: "Artist".into(), genre: "Jazz".into(),
            duration: 180.0, sample_rate: 48_000, bit_depth: 24, format: "FLAC".into(), is_lossy: false, is_dsd: false,
            wave: vec![], cover_path: None, audio_path: PathBuf::from(format!("/tmp/nonexistent-{id}.flac")),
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
        for chunk in [&b"RIFF"[..], &(36 + data).to_le_bytes(), b"WAVEfmt ", &16_u32.to_le_bytes(), &1_u16.to_le_bytes(),
            &2_u16.to_le_bytes(), &rate.to_le_bytes(), &(rate * 4).to_le_bytes(), &4_u16.to_le_bytes(), &16_u16.to_le_bytes(),
            b"data", &data.to_le_bytes()] {
            b.extend_from_slice(chunk);
        }
        b.resize(44 + data as usize, 0);
        let wav = dir.join("silent.wav");
        std::fs::write(&wav, b).unwrap();
        let mut all = tracks(ids);
        all[0].audio_path = wav;
        all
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

    fn set_queue(core: &CoreHandle, ids: &[&str], slot: usize) -> CoreSnapshot {
        let queue_ids = ids.iter().map(|s| s.to_string()).collect();
        snap(core, OrbisCommand::SetQueue { queue_ids, slot, autoplay: true, start_sec: 0.0 })
    }

    #[test]
    fn snapshot_carries_window_not_whole_queue() {
        let dir = fresh_dir("window");
        let ids: Vec<String> = (0..1000).map(|i| format!("t{i}")).collect();
        let core = OrbisCore::start(&dir, ids.iter().map(|id| track(id)).collect()).unwrap();
        let s = snap(&core, OrbisCommand::SetQueue { queue_ids: ids.clone(), slot: 10, autoplay: false, start_sec: 0.0 });
        assert_eq!(s.protocol, 2);
        assert_eq!(s.queue_len, 1000);
        assert_eq!(s.upcoming.len(), 50);
        assert_eq!(s.upcoming, ids[11..61]);
        assert_eq!(s.remaining_secs, 989.0 * 180.0);
        assert_eq!(s.queue_ids.len(), 1000, "kept full until the UI reads windows (Task 4)");
        let rev = s.queue_rev;
        let s = snap(&core, OrbisCommand::EnqueueTrack { track_id: "t5".into() });
        assert!(s.queue_rev != rev, "an edit moves the rev");
        assert_eq!(s.queue_len, 1001);
        let s = snap(&core, OrbisCommand::SetQueue { queue_ids: ids[..3].to_vec(), slot: 2, autoplay: false, start_sec: 0.0 });
        assert!(s.upcoming.is_empty());
        assert_eq!(s.remaining_secs, 0.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn next_prev_wrap_and_gapless_advance_as_before() {
        let dir = fresh_dir("step");
        let core = OrbisCore::start(&dir, tracks(&["a", "b", "c"])).unwrap();
        let s = snap(&core, OrbisCommand::GetSnapshot);
        assert_eq!(s.queue_ids, ["a", "b", "c"], "an empty store fills from the library");
        assert_eq!(snap(&core, OrbisCommand::Prev).slot, 2, "prev wraps to the end");
        let s = snap(&core, OrbisCommand::Next);
        assert_eq!((s.slot, s.current_track.map(|t| t.id)), (0, Some("a".into())), "next wraps to the start");
        assert_eq!(snap(&core, OrbisCommand::Next).slot, 1);
        assert_eq!(gapless_slot(3, 0), Some(1));
        assert_eq!(gapless_slot(3, 1), Some(2));
        assert_eq!(gapless_slot(3, 2), None, "the last track ends; the UI decides what follows");
        assert_eq!(gapless_slot(0, 0), None);
        let s = snap(&core, OrbisCommand::SetQueue { queue_ids: Vec::new(), slot: 0, autoplay: true, start_sec: 0.0 });
        assert_eq!((s.queue_len, s.playing), (0, false), "an empty SetQueue clears");
        assert_eq!(snap(&core, OrbisCommand::Next).queue_len, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn play_track_enqueue_next_inserts_after_slot() {
        let dir = fresh_dir("play-track");
        let core = OrbisCore::start(&dir, playable(&dir, &["t2", "t1", "t3", "t4"])).unwrap();
        set_queue(&core, &["t1", "t2", "t3"], 1);
        let play = |id: &str, policy| snap(&core, OrbisCommand::PlayTrack { track_id: id.into(), policy });
        let s = play("t4", PlaybackPolicy::EnqueueNext);
        assert_eq!((s.queue_ids, s.slot), (vec!["t1".to_string(), "t2".into(), "t4".into(), "t3".into()], 1));
        assert_eq!(s.upcoming, ["t4", "t3"]);
        let s = play("t3", PlaybackPolicy::InterruptCurrent);
        assert_eq!((s.slot, s.queue_len), (3, 4), "a queued track is jumped to");
        let s = play("t9", PlaybackPolicy::InterruptCurrent);
        assert_eq!((s.slot, s.queue_len), (4, 5), "an unqueued track is appended and played");
        assert_eq!(s.queue_ids[4], "t9");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn orbit_enqueue_next_splices_after_slot() {
        let dir = fresh_dir("orbit");
        let core = OrbisCore::start(&dir, playable(&dir, &["t1", "t2", "t3", "t4"])).unwrap();
        set_queue(&core, &["t1", "t2"], 0);
        let orbit = |policy| snap(&core, OrbisCommand::StartOrbitRadio { seed_track_id: String::new(), limit: 0, policy });
        // Nothing is analysed, so the picks are the seed's genre in library order.
        let s = orbit(PlaybackPolicy::EnqueueNext);
        assert_eq!((s.queue_ids, s.slot), (vec!["t1".to_string(), "t2".into(), "t3".into(), "t4".into(), "t2".into()], 0));
        let s = orbit(PlaybackPolicy::InterruptCurrent);
        assert_eq!((s.queue_ids, s.slot, s.playing), (vec!["t2".to_string(), "t3".into(), "t4".into()], 0, true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_appends_fresh_tracks_when_asked() {
        let dir = fresh_dir("ingest");
        let core = OrbisCore::start(&dir, tracks(&["t1"])).unwrap();
        let _ = core.send_blocking(OrbisCommand::IngestTracks { tracks: tracks(&["t2", "t1", "t3"]), append_to_queue: true });
        let _ = core.send_blocking(OrbisCommand::IngestTracks { tracks: tracks(&["t4"]), append_to_queue: false });
        assert_eq!(snap(&core, OrbisCommand::GetSnapshot).queue_ids, ["t1", "t2", "t3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Waits for the core to shut down and flush its pending save of `ids` at `slot`; returns what was saved.
    fn saved_after_shutdown(dir: &std::path::Path, core: CoreHandle, ids: &[&str], slot: u64) -> orbis_db::queue_store::QueueModel {
        drop(core);
        let conn = orbis_db::open_rw_connection(&dir.join("orbis.sqlite")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some((saved, s)) = QueueStore::load(&conn).unwrap()
                && s == slot
                && (0..saved.len()).filter_map(|i| saved.id_at(i)).eq(ids.iter().copied())
            {
                return saved;
            }
            assert!(Instant::now() < deadline, "the core never saved {ids:?} at {slot}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn legacy_queue_row_migrates_once() {
        let dir = fresh_dir("legacy");
        let legacy = |queue: &[&str], base: &[&str]| {
            let store = OrbisStore::open(&dir.join("orbis.sqlite"), dir.clone()).unwrap();
            let own = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect();
            let session = PersistedSession { queue: own(queue), base_queue: own(base), shuffle: true, ..Default::default() };
            store.save_session(&session).unwrap();
        };
        legacy(&["t3", "gone", "t1"], &["t1", "gone", "t3"]);
        let core = OrbisCore::start(&dir, tracks(&["t1", "t2", "t3"])).unwrap();
        let s = snap(&core, OrbisCommand::GetSnapshot);
        assert_eq!((s.queue_ids, s.slot), (vec!["t3".to_string(), "t1".into()], 0), "unknown ids are dropped, as load_session does");
        assert_eq!(s.remaining_secs, 180.0, "durations come from the library");
        let saved = saved_after_shutdown(&dir, core, &["t3", "t1"], 0);
        assert!(saved.shuffled());
        assert_eq!((saved.base_position_of("t1"), saved.base_position_of("t3")), (Some(0), Some(1)));

        // The tables now win; a newer legacy row (an older build still writing it) is not migrated again.
        legacy(&["t2"], &["t2"]);
        let core = OrbisCore::start(&dir, tracks(&["t1", "t2", "t3"])).unwrap();
        assert_eq!(snap(&core, OrbisCommand::GetSnapshot).queue_ids, ["t3", "t1"]);
        let s = set_queue(&core, &["t2", "t1"], 1);
        assert_eq!(s.slot, 1);
        saved_after_shutdown(&dir, core, &["t2", "t1"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
