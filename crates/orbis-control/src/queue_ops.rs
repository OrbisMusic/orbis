use crate::core_bus::OrbisCore;
use orbis_analysis::OrbitIndex;
use orbis_db::QueueStore;
use orbis_db::queue_store::{QueueEntry, QueueModel};
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{OrbisResponse, PlaybackPolicy, QueueEdit, QueueFill, Track};
use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Queue edits are saved this long after the first unsaved one; later edits ride along.
const SAVE_DELAY: Duration = Duration::from_secs(1);
/// Ids after the slot that every snapshot carries.
pub(crate) const UPCOMING: u64 = 50;

/// What the saver thread writes: the whole queue after an edit, only the slot when just the position moved, or an
/// acknowledgement once everything before it is on disk (app quit).
enum SaveJob {
    Full(QueueModel, u64),
    Slot(u64),
    Flush(mpsc::Sender<()>),
}

/// The one thread that writes the queue tables (see `QueueStore::save`); the newest pending copy wins.
pub(crate) struct QueueSaver {
    tx: mpsc::Sender<SaveJob>,
    thread: JoinHandle<()>,
    /// (rev, slot) last handed to the thread.
    saved: Option<(u64, u64)>,
    dirty_since: Option<Instant>,
}

/// The slot the engine moved to on its own after a gapless transition; None at the end (the UI's `move_track` decides).
pub(crate) fn gapless_slot(len: u64, slot: u64) -> Option<u64> {
    (slot + 1 < len).then_some(slot + 1)
}

/// One saver round over what is pending: the newest full copy (or one that failed before), with the newest slot after
/// it; else just the slot; then any flush acks. A failed full copy is kept and retried, so a later slot-only job never
/// lands on an older queue.
fn run_save_jobs(
    jobs: impl IntoIterator<Item = SaveJob>,
    retry: &mut Option<(QueueModel, u64)>,
    mut save_full: impl FnMut(&QueueModel, u64) -> orbis_db::Result<()>,
    mut save_slot: impl FnMut(u64) -> orbis_db::Result<()>,
) {
    let (mut full, mut slot, mut acks) = (retry.take(), None, Vec::new());
    for job in jobs {
        match job {
            SaveJob::Full(model, at) => {
                full = Some((model, at));
                slot = None;
            }
            SaveJob::Slot(at) => slot = Some(at),
            SaveJob::Flush(ack) => acks.push(ack),
        }
    }
    let done = match (full, slot) {
        (Some((model, at)), later) => {
            let at = later.unwrap_or(at);
            let done = save_full(&model, at);
            if done.is_err() {
                *retry = Some((model, at));
            }
            done
        }
        (None, Some(at)) => save_slot(at),
        (None, None) => Ok(()),
    };
    if let Err(e) = done {
        eprintln!("orbis: queue save failed, kept for the next save: {e}");
    }
    for ack in acks {
        let _ = ack.send(());
    }
}

/// `remove_slot`'s rule for the slot after rows at `positions` (old positions, any order) are removed from `len` rows.
pub(crate) fn slot_after_removal(len: u64, slot: u64, positions: &[u64]) -> u64 {
    let mut desc: Vec<u64> = positions.iter().copied().filter(|&p| p < len).collect();
    desc.sort_unstable_by(|a, b| b.cmp(a));
    desc.dedup();
    let (mut left, mut s) = (len, slot);
    for p in desc {
        left -= 1;
        if left == 0 {
            s = 0
        } else if p < s {
            s -= 1
        } else if s >= left {
            s = left - 1
        }
    }
    s
}

/// The saved queue and slot, without tracks that left the library; else the library in library order. No saver when
/// the database cannot be opened or read, so a failed read never overwrites the saved queue.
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
    let (mut queue, mut slot, loaded) = match QueueStore::load(&conn) {
        Ok(Some((q, at))) => (q, at, true),
        Ok(None) => (QueueModel::default(), 0, false),
        Err(e) => {
            eprintln!("orbis: saved queue unreadable, the queue will not be saved: {e}");
            return (library_queue(), 0, None);
        }
    };
    let unknown: std::collections::HashSet<String> =
        (0..queue.len()).filter_map(|i| queue.id_at(i)).filter(|id| !index.contains_key(*id)).map(String::from).collect();
    let pruned = !unknown.is_empty();
    if pruned {
        let len = queue.len();
        let gone = queue.remove_ids(&unknown);
        slot = slot_after_removal(len, slot, &gone);
    }
    if queue.len() == 0 {
        let order = LibraryQuery { sort: QuerySort::Index, ..Default::default() };
        let entries = QueueStore::fill_from_query(&conn, &order).unwrap_or_default();
        // A fresh install's catalog is filled by the UI's first display sync, which may not have run yet.
        if entries.is_empty() {
            queue = library_queue()
        } else {
            queue.replace(entries, None);
        }
    }
    let slot = slot.min(queue.len().saturating_sub(1));
    let (tx, rx) = mpsc::channel::<SaveJob>();
    let spawned = thread::Builder::new().name("orbis-queue-save".into()).spawn(move || {
        let mut retry = None;
        while let Ok(first) = rx.recv() {
            let jobs = std::iter::once(first).chain(rx.try_iter()).collect::<Vec<_>>();
            run_save_jobs(jobs, &mut retry, |m, at| QueueStore::save(&conn, m, at), |at| QueueStore::save_slot(&conn, at));
        }
    });
    // What is on disk already counts as saved; a fresh fill or a pruned queue is written by the first poll.
    let saved = (loaded && !pruned && queue.len() > 0).then(|| (queue.rev(), slot));
    let saver = spawned.ok().map(|thread| QueueSaver { tx, thread, saved, dirty_since: None });
    (queue, slot, saver)
}

impl OrbisCore {
    pub(crate) fn queue_entry(&self, id: String) -> QueueEntry {
        let dur = self.track(&id).map_or(0.0, |t| t.duration as f32);
        QueueEntry::new(id, dur)
    }

    /// Hands the saver what changed once it has been unsaved for `SAVE_DELAY` (or now with `flush`): the whole queue
    /// after an edit, only the slot when just the position moved (a track change must not rewrite a 1M-row queue).
    pub(crate) fn poll_queue_save(&mut self, flush: bool) {
        let mark = (self.queue.rev(), self.slot);
        let Some(saver) = self.queue_saver.as_mut() else { return };
        if saver.saved == Some(mark) {
            saver.dirty_since = None;
            return;
        }
        let since = *saver.dirty_since.get_or_insert_with(Instant::now);
        if flush || since.elapsed() >= SAVE_DELAY {
            let job = match saver.saved {
                Some((rev, _)) if rev == mark.0 => SaveJob::Slot(self.slot),
                _ => SaveJob::Full(self.queue.persist_copy(), self.slot),
            };
            let _ = saver.tx.send(job);
            saver.saved = Some(mark);
            saver.dirty_since = None;
        }
    }

    /// App quit: what is pending goes to disk before the answer (the process may exit right after).
    pub(crate) fn flush_queue(&mut self) -> OrbisResponse {
        self.poll_queue_save(true);
        if let Some(saver) = self.queue_saver.as_ref() {
            let (ack, done) = mpsc::channel();
            if saver.tx.send(SaveJob::Flush(ack)).is_ok() {
                let _ = done.recv_timeout(Duration::from_secs(5));
            }
        }
        OrbisResponse::Ok { message: "queue saved".into() }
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
        if len == 0 {
            return OrbisResponse::Snapshot(self.snapshot());
        }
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
        if let Some(pos) = self.queue.position_of(&track_id) {
            self.slot = pos;
        } else {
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
            picks =
                self.tracks.iter().filter(|t| t.id != seed_id && t.primary_genre().eq_ignore_ascii_case(&seed_genre)).take(cap).map(|t| t.id.clone()).collect();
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

impl OrbisCore {
    /// A new queue (`start_queue` / `start_shuffled_queue` / a page's Play): ids that are not in the library are
    /// dropped, and nothing valid leaves the queue alone. A seed shuffles with `pos` as the anchor that plays first.
    pub(crate) fn handle_replace_queue(&mut self, fill: QueueFill, autoplay: bool, start_sec: f64) -> OrbisResponse {
        let (entries, pos, seed) = match fill {
            QueueFill::Ids { ids, pos, shuffle_seed } => {
                let entries: Vec<QueueEntry> = ids.into_iter().filter(|id| self.track_index.contains_key(id)).map(|id| self.queue_entry(id)).collect();
                (entries, pos, shuffle_seed)
            }
            QueueFill::Query { query, start_id, shuffle_seed } => {
                let entries = match orbis_db::open_rw_connection(&self.db_path).and_then(|c| QueueStore::fill_from_query(&c, &query)) {
                    Ok(e) => e,
                    Err(e) => return OrbisResponse::Error { code: "queue_query_failed".into(), message: e.to_string() },
                };
                let entries: Vec<QueueEntry> = entries.into_iter().filter(|e| self.track_index.contains_key(&*e.id)).collect();
                let at = start_id.and_then(|id| entries.iter().position(|e| *e.id == *id));
                let pos = match (at, shuffle_seed) {
                    (Some(p), _) => p as u64,
                    (None, Some(seed)) if !entries.is_empty() => seed % entries.len() as u64,
                    _ => 0,
                };
                (entries, pos, shuffle_seed)
            }
        };
        let len = entries.len() as u64;
        if len == 0 {
            return OrbisResponse::Snapshot(self.snapshot());
        }
        self.clear_preview_state();
        self.resume_elapsed = None;
        let pos = pos.min(len - 1);
        self.queue.replace(entries, seed.map(|s| (pos, s)));
        self.slot = if seed.is_some() { 0 } else { pos };
        self.playing = autoplay;
        self.load_current_at(start_sec, true)
    }

    /// Plays the row at `slot` from its start; an out-of-range slot changes nothing.
    pub(crate) fn handle_queue_jump(&mut self, slot: u64, autoplay: bool) -> OrbisResponse {
        if slot >= self.queue.len() {
            return OrbisResponse::Snapshot(self.snapshot());
        }
        self.clear_preview_state();
        self.resume_elapsed = None;
        self.slot = slot;
        self.playing = autoplay;
        self.load_current_at(0.0, true)
    }

    /// One queue-page edit with today's rules (`queue/ops.rs`): which edits save undo, how the slot follows,
    /// and reloading only when the current track changed.
    pub(crate) fn handle_queue_edit(&mut self, edit: QueueEdit) -> OrbisResponse {
        let (len, slot) = (self.queue.len(), self.slot);
        match edit {
            QueueEdit::Append { ids } => {
                let entries: Vec<QueueEntry> = ids.into_iter().filter(|id| self.track_index.contains_key(id)).map(|id| self.queue_entry(id)).collect();
                self.queue.append(entries);
            }
            QueueEdit::InsertNext { id } if self.track_index.contains_key(&id) => {
                let entry = self.queue_entry(id);
                if len == 0 {
                    self.queue.append(vec![entry]);
                    self.slot = 0;
                } else {
                    self.queue.insert_next(entry, slot);
                }
            }
            QueueEdit::InsertNext { .. } => {}
            QueueEdit::Move { from, to } => {
                if from > slot && to > slot && from < len && to < len {
                    self.queue.save_undo(slot);
                    self.queue.move_row(from, to);
                }
            }
            QueueEdit::CopyOrMoveNext { idx } => {
                if idx < len && idx != slot {
                    self.queue.save_undo(slot);
                    self.queue.copy_or_move_next(idx, slot);
                }
            }
            QueueEdit::Remove { mut positions } => {
                positions.retain(|&p| p < len);
                positions.sort_unstable_by(|a, b| b.cmp(a));
                positions.dedup();
                if !positions.is_empty() {
                    self.queue.save_undo(slot);
                    self.queue.remove_rows(&positions);
                    self.slot = slot_after_removal(len, slot, &positions);
                }
            }
            QueueEdit::RemoveIds { ids } => {
                let gone: std::collections::HashSet<String> = ids.into_iter().collect();
                let positions = self.queue.remove_ids(&gone);
                self.slot = slot_after_removal(len, slot, &positions);
            }
            QueueEdit::AppendRadio { count } => {
                let seed = self.queue.id_at(slot).map(str::to_string);
                let queued: Vec<&str> = (0..len).filter_map(|i| self.queue.id_at(i)).collect();
                let picks = orbis_types::queue_rules::pick_orbit_radio_tracks(&self.tracks, &queued, seed.as_deref(), count as usize);
                let entries: Vec<QueueEntry> = picks.into_iter().map(|id| self.queue_entry(id)).collect();
                if !entries.is_empty() {
                    self.queue.save_undo(slot);
                    self.queue.append(entries);
                    if len == 0 {
                        self.slot = 0;
                        self.playing = true;
                    }
                }
            }
            QueueEdit::ClearUpcoming => {
                if slot + 1 < len {
                    self.queue.save_undo(slot);
                    self.queue.truncate_after(slot);
                }
            }
            QueueEdit::ClearHistory => {
                if slot > 0 && slot < len {
                    self.queue.save_undo(slot);
                    self.queue.drop_before(slot);
                    self.slot = 0;
                }
            }
            QueueEdit::ClearAll => {
                if len > 0 {
                    self.queue.save_undo(slot);
                    self.queue.clear();
                }
                self.slot = 0;
            }
            QueueEdit::Dedupe => {
                self.queue.dedupe_from(slot);
            }
            QueueEdit::Undo => {
                if let Some(s) = self.queue.undo() {
                    self.slot = s;
                }
            }
            QueueEdit::Reshuffle { seed } => {
                let current = self.queue.id_at(slot).map(str::to_string);
                self.queue.reshuffle(current.as_deref(), seed);
                self.slot = 0;
            }
            QueueEdit::Unshuffle => {
                let current = self.queue.id_at(slot).map(str::to_string);
                self.queue.unshuffle();
                self.slot = current.and_then(|id| self.queue.position_of(&id)).unwrap_or(0);
            }
        }
        self.slot = self.slot.min(self.queue.len().saturating_sub(1));
        self.load_current_at(0.0, false)
    }

    /// Plays (or stops at) `slot`. Without `force`, an already-loaded current track keeps playing where it is and only
    /// the preload moves, so an edit around it has no audible gap; an empty queue stops.
    pub(crate) fn load_current_at(&mut self, start_sec: f64, force: bool) -> OrbisResponse {
        // A queued track that left the library is skipped when reached (the queue was fixed at Play).
        if self.current_track().is_none()
            && let Some(next) = (self.slot..self.queue.len()).find(|&i| self.queue.id_at(i).is_some_and(|id| self.track_index.contains_key(id)))
        {
            self.slot = next;
        }
        match self.current_track().cloned() {
            Some(tr) => {
                if force || self.loaded_track_id.as_deref() != Some(tr.id.as_str()) {
                    self.audio.load(tr.audio_path, start_sec, tr.duration, self.playing);
                    self.loaded_track_id = Some(tr.id);
                    self.sync_dsp();
                } else {
                    self.audio.set_playing(self.playing);
                }
                self.preload_next_slot();
            }
            None => {
                self.playing = false;
                self.audio.set_playing(false);
                self.loaded_track_id = None;
            }
        }
        self.emit_state_and_ledger();
        OrbisResponse::Snapshot(self.snapshot())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::gapless_slot;
    use crate::{CoreHandle, OrbisCore};
    use orbis_db::QueueStore;
    use orbis_types::{CoreSnapshot, OrbisCommand, OrbisResponse, PlaybackPolicy, Track};
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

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

    /// The whole (small) test queue, through the window command clients use.
    fn ids(core: &CoreHandle) -> Vec<String> {
        match core.send_blocking(OrbisCommand::QueueWindow { start: 0, limit: 500 }) {
            OrbisResponse::QueueWindow { ids, .. } => ids,
            other => panic!("expected a window, got {other:?}"),
        }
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

    #[test]
    fn snapshot_carries_window_not_whole_queue() {
        let dir = fresh_dir("window");
        let ids: Vec<String> = (0..1000).map(|i| format!("t{i}")).collect();
        let core = OrbisCore::start(&dir, ids.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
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
        let core = OrbisCore::start(&dir, tracks(&["a", "b", "c"])).unwrap();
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
        let core = OrbisCore::start(&dir, playable(&dir, &["t2", "t1", "t3", "t4"])).unwrap();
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
        let core = OrbisCore::start(&dir, playable(&dir, &["t1", "t2", "t3", "t4"])).unwrap();
        set_queue(&core, &["t1", "t2"], 0);
        let orbit = |policy| snap(&core, OrbisCommand::StartOrbitRadio { seed_track_id: String::new(), limit: 0, policy });
        // Nothing is analysed, so the picks are the seed's genre in library order.
        let s = orbit(PlaybackPolicy::EnqueueNext);
        assert_eq!((ids(&core), s.slot), (vec!["t1".to_string(), "t2".into(), "t3".into(), "t4".into(), "t2".into()], 0));
        let s = orbit(PlaybackPolicy::InterruptCurrent);
        assert_eq!((ids(&core), s.slot, s.playing), (vec!["t2".to_string(), "t3".into(), "t4".into()], 0, true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_appends_fresh_tracks_when_asked() {
        let dir = fresh_dir("ingest");
        let core = OrbisCore::start(&dir, tracks(&["t1"])).unwrap();
        let _ = core.send_blocking(OrbisCommand::IngestTracks { tracks: tracks(&["t2", "t1", "t3"]), append_to_queue: true });
        let _ = core.send_blocking(OrbisCommand::IngestTracks { tracks: tracks(&["t4"]), append_to_queue: false });
        assert_eq!(ids(&core), ["t1", "t2", "t3"]);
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
    fn restore_drops_tracks_that_left_the_library() {
        let dir = fresh_dir("restore");
        let core = OrbisCore::start(&dir, tracks(&["t1", "t2", "t3"])).unwrap();
        set_queue(&core, &["t1", "t2", "t3"], 2);
        let saved = saved_after_shutdown(&dir, core, &["t1", "t2", "t3"], 2);
        assert_eq!(saved.len(), 3);
        // t2 is gone from the library at the next start: the slot stays on t3.
        let core = OrbisCore::start(&dir, tracks(&["t1", "t3"])).unwrap();
        let s = snap(&core, OrbisCommand::GetSnapshot);
        assert_eq!((s.queue_len, s.slot, current(&s)), (2, 1, "t3"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn append_radio_adds_unqueued_picks_and_starts_an_empty_queue() {
        let dir = fresh_dir("radio");
        let core = OrbisCore::start(&dir, all_playable(&dir, &["a", "b", "c", "d"])).unwrap();
        snap(&core, OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::ClearAll });
        let s = edit(&core, orbis_types::QueueEdit::AppendRadio { count: 2 });
        assert_eq!((s.queue_len, s.slot, s.playing), (2, 0, true), "an empty queue starts playing the picks");
        let s = edit(&core, orbis_types::QueueEdit::AppendRadio { count: 2 });
        let mut all = vec![current(&s).to_string()];
        all.extend(s.upcoming.clone());
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 4, "unqueued tracks come first, so nothing repeats");
        assert!(s.queue_can_undo);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flush_writes_the_moved_slot_before_answering() {
        let dir = fresh_dir("slot-save");
        let core = OrbisCore::start(&dir, tracks(&["t1", "t2", "t3"])).unwrap();
        set_queue(&core, &["t1", "t2", "t3"], 0);
        core.send_blocking(OrbisCommand::FlushQueue);
        snap(&core, OrbisCommand::Next);
        assert!(matches!(core.send_blocking(OrbisCommand::FlushQueue), OrbisResponse::Ok { .. }));
        let conn = orbis_db::open_rw_connection(&dir.join("orbis.sqlite")).unwrap();
        let (q, slot) = QueueStore::load(&conn).unwrap().unwrap();
        assert_eq!((q.len(), slot), (3, 1), "flushed before the answer");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn edit(core: &CoreHandle, edit: orbis_types::QueueEdit) -> CoreSnapshot {
        snap(core, OrbisCommand::QueueEdit { edit })
    }

    fn current(s: &CoreSnapshot) -> &str {
        s.current_track.as_ref().map_or("", |t| t.id.as_str())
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

    #[test]
    fn remove_current_reloads_keeps_play_state() {
        let dir = fresh_dir("rm-cur");
        let core = OrbisCore::start(&dir, all_playable(&dir, &["a", "b", "c"])).unwrap();
        set_queue(&core, &["a", "b", "c"], 1);
        let s = edit(&core, orbis_types::QueueEdit::Remove { positions: vec![1] });
        assert_eq!((s.slot, current(&s), s.playing, s.queue_len), (1, "c", true, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_last_row_stops_and_zeroes() {
        let dir = fresh_dir("rm-last");
        let core = OrbisCore::start(&dir, tracks(&["a"])).unwrap();
        set_queue(&core, &["a"], 0);
        let s = edit(&core, orbis_types::QueueEdit::Remove { positions: vec![0] });
        assert_eq!((s.queue_len, s.playing, current(&s)), (0, false, ""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_after_remove_restores() {
        let dir = fresh_dir("undo");
        let core = OrbisCore::start(&dir, tracks(&["a", "b", "c"])).unwrap();
        set_queue(&core, &["a", "b", "c"], 0);
        assert_eq!(edit(&core, orbis_types::QueueEdit::Remove { positions: vec![1] }).queue_len, 2);
        let s = edit(&core, orbis_types::QueueEdit::Undo);
        assert_eq!((s.queue_len, s.upcoming.clone(), current(&s)), (3, vec!["b".to_string(), "c".into()], "a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reshuffle_anchors_current_first_and_unshuffle_returns() {
        let dir = fresh_dir("shuffle");
        let ids: Vec<String> = (0..10).map(|i| format!("t{i}")).collect();
        let core = OrbisCore::start(&dir, ids.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
        replace(&core, ids.clone(), 3, true);
        let s = edit(&core, orbis_types::QueueEdit::Reshuffle { seed: 7 });
        assert_eq!((s.slot, current(&s), s.queue_len), (0, "t3", 10));
        let mut rest = s.upcoming.clone();
        rest.sort();
        assert_eq!(rest, ids.iter().filter(|id| *id != "t3").cloned().collect::<Vec<_>>());
        let s = edit(&core, orbis_types::QueueEdit::Unshuffle);
        assert_eq!((s.slot, current(&s)), (3, "t3"));
        assert_eq!(s.upcoming, ids[4..]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn edits_around_the_current_track_do_not_reload_it() {
        let dir = fresh_dir("edits");
        let core = OrbisCore::start(&dir, all_playable(&dir, &["a", "b", "c", "d"])).unwrap();
        set_queue(&core, &["a", "b", "c", "d", "b"], 1);
        let s = edit(&core, orbis_types::QueueEdit::Move { from: 4, to: 2 });
        assert_eq!((s.slot, current(&s), s.upcoming.clone()), (1, "b", vec!["b".into(), "c".into(), "d".into()]));
        let s = edit(&core, orbis_types::QueueEdit::Dedupe);
        assert_eq!(s.upcoming, ["c", "d"]);
        let s = edit(&core, orbis_types::QueueEdit::CopyOrMoveNext { idx: 0 });
        assert_eq!(s.upcoming[0], "a", "a history row is copied after the current one");
        let s = edit(&core, orbis_types::QueueEdit::InsertNext { id: "d".into() });
        assert_eq!(s.upcoming[0], "d");
        let s = edit(&core, orbis_types::QueueEdit::Append { ids: vec!["a".into()] });
        assert_eq!(s.upcoming.last().map(String::as_str), Some("a"));
        let s = edit(&core, orbis_types::QueueEdit::ClearHistory);
        assert_eq!((s.slot, current(&s)), (0, "b"));
        let s = edit(&core, orbis_types::QueueEdit::ClearUpcoming);
        assert_eq!((s.queue_len, current(&s), s.playing), (1, "b", true));
        let s = edit(&core, orbis_types::QueueEdit::ClearAll);
        assert_eq!((s.queue_len, s.playing), (0, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_jump_and_window() {
        let dir = fresh_dir("replace");
        let ids: Vec<String> = (0..20).map(|i| format!("t{i}")).collect();
        let core = OrbisCore::start(&dir, ids.iter().map(|id| track(id)).collect::<Vec<_>>()).unwrap();
        let fill = |pos: u64, shuffle_seed| orbis_types::QueueFill::Ids { ids: [ids.clone(), vec!["unknown".into()]].concat(), pos, shuffle_seed };
        let s = snap(&core, OrbisCommand::ReplaceQueue { fill: fill(5, None), autoplay: true, start_sec: 0.0 });
        assert_eq!((s.queue_len, s.slot, current(&s), s.playing), (20, 5, "t5", true), "unknown ids are dropped");
        let s = snap(&core, OrbisCommand::ReplaceQueue { fill: fill(5, Some(9)), autoplay: true, start_sec: 0.0 });
        assert_eq!((s.slot, current(&s)), (0, "t5"), "shuffled: the anchor plays first");
        let s = snap(
            &core,
            OrbisCommand::ReplaceQueue {
                fill: orbis_types::QueueFill::Ids { ids: vec!["nope".into()], pos: 0, shuffle_seed: None },
                autoplay: true,
                start_sec: 0.0,
            },
        );
        assert_eq!(s.queue_len, 20, "nothing valid: the queue is left alone");
        let s = snap(&core, OrbisCommand::QueueJump { slot: 7, autoplay: true });
        assert_eq!(s.slot, 7);
        match core.send_blocking(OrbisCommand::QueueWindow { start: 2, limit: 3 }) {
            OrbisResponse::QueueWindow { start, ids: w } => assert_eq!((start, w.len()), (2, 3)),
            other => panic!("expected a window, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn query_fill_plays_start_id() {
        let dir = fresh_dir("query");
        let all = tracks(&["a", "b", "c", "d"]);
        {
            let store = orbis_db::OrbisStore::open(&dir.join("orbis.sqlite"), dir.clone()).unwrap();
            store.save_user_tracks(&all).unwrap();
            store.sync_display(&all).unwrap();
        }
        let core = OrbisCore::start(&dir, all).unwrap();
        let query = orbis_types::library_query::LibraryQuery { sort: orbis_types::library_query::QuerySort::Index, ..Default::default() };
        let fill = orbis_types::QueueFill::Query { query, start_id: Some("c".into()), shuffle_seed: None };
        let s = snap(&core, OrbisCommand::ReplaceQueue { fill, autoplay: true, start_sec: 0.0 });
        assert_eq!((s.queue_len, s.slot, current(&s)), (4, 2, "c"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_ids_drops_every_copy_and_follows_the_slot() {
        let dir = fresh_dir("rm-ids");
        let core = OrbisCore::start(&dir, all_playable(&dir, &["a", "b", "c", "d"])).unwrap();
        set_queue(&core, &["b", "a", "b", "c", "d"], 3);
        let s = edit(&core, orbis_types::QueueEdit::RemoveIds { ids: vec!["b".into()] });
        assert_eq!((s.queue_len, s.slot, current(&s)), (3, 1, "c"));
        let s = edit(&core, orbis_types::QueueEdit::RemoveIds { ids: vec!["c".into()] });
        assert_eq!((s.queue_len, s.slot, current(&s), s.playing), (2, 1, "d", true), "the current one gone: the next one plays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_full_save_is_retried_instead_of_a_slot_only_write() {
        use super::{SaveJob, run_save_jobs};
        use orbis_db::queue_store::{QueueEntry, QueueModel};
        let mut model = QueueModel::default();
        model.replace(vec![QueueEntry::new("a", 1.0), QueueEntry::new("b", 1.0)], None);
        let (mut retry, mut log) = (None, Vec::new());
        let mut fail_next = true;
        let mut full = |m: &QueueModel, at: u64| {
            log.push(format!("full {} @{at}", m.len()));
            if std::mem::take(&mut fail_next) {
                return Err(orbis_db::Error::WriterGone);
            }
            Ok(())
        };
        run_save_jobs(vec![SaveJob::Full(model, 0)], &mut retry, &mut full, &mut |_| Ok(()));
        // The next track change only moved the slot: the failed copy is written with it, not just the slot.
        run_save_jobs(vec![SaveJob::Slot(1)], &mut retry, &mut full, &mut |_| panic!("slot-only write over an old queue"));
        assert!(retry.is_none());
        drop(full);
        assert_eq!(log, ["full 2 @0", "full 2 @1"]);
    }
}
