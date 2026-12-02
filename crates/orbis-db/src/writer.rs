use crate::bookmarks_and_profiles::{
    exec_delete_bookmark, exec_save_bookmark, exec_save_credits_batch, exec_save_device_profile, exec_set_track_tag, query_bookmarks, query_device_profile,
    query_track_tags, query_user_tags,
};
use crate::editions::{list_album_editions, set_preferred_edition};
use crate::graph_queries::{query_album_graph, query_track_loudness_db};
use crate::lens::query_lens;
use crate::queue_store::{QueueEntry, QueueModel, QueueStore};
use crate::writer_ops::{
    exec_ingest_batch, exec_reenqueue_all_search, exec_relink_path, exec_remove_tracks, exec_save_analysis, exec_save_work, exec_set_volumes_online,
    open_rw_connection,
};
use crate::{Error, Result};
use orbis_types::library_query::LibraryQuery;
use orbis_types::{
    AlbumEdition, AlbumGraphDetails, Credit, CurationState, DeviceAudioProfile, FacetBucket, LensBookmark, LensCriteria, LensResult, LoudnessNormMode,
    Movement, PairedDevice, StoreWrite, Track, TrackAnalysis, Work,
};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone)]
pub struct SearchOutboxDoc {
    pub seq: u64,
    pub entity_kind: String,
    pub entity_id: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct IngestTrack {
    pub track: Track,
    pub label: String,
    pub fingerprint_blake3: String,
    pub curation: CurationState,
    pub credits: Vec<Credit>,
    pub year: Option<u16>,
    /// IDs and release facts from the tags; replaces the stored row on every ingest.
    pub facts: orbis_types::TagFacts,
}

enum WriteOp {
    IngestBatch(Vec<IngestTrack>, Sender<Result<u64>>),
    SaveAnalysis(TrackAnalysis, Sender<Result<()>>),
    MarkAnalysisFailed(String, Sender<Result<()>>),
    SaveWork(Work, Vec<Movement>, Sender<Result<u64>>),
    SetCuration(String, CurationState, Sender<Result<()>>),
    SetOnline(String, bool, Sender<Result<()>>),
    RelinkPath(String, PathBuf, Sender<Result<bool>>),
    RemoveTracks(Vec<String>, bool, Sender<Result<u64>>),
    SetPreferredEdition(String, String, Sender<Result<()>>),
    SetVolumesOnline(Vec<(String, bool)>, Sender<Result<u64>>),
    MarkMissing(Vec<(String, bool)>, Sender<Result<u64>>),
    ReenqueueAllSearch(Sender<Result<u64>>),
    SaveDeviceProfile(DeviceAudioProfile, Sender<Result<()>>),
    SaveBookmark(String, LensCriteria, Sender<Result<LensBookmark>>),
    DeleteBookmark(String, Sender<Result<()>>),
    SetTrackTag(String, String, bool, Sender<Result<()>>),
    SaveCreditsBatch(Vec<Credit>, Sender<Result<u64>>),
    SaveRemoteDevice(PairedDevice, String, Sender<Result<()>>),
    RevokeRemoteDevice(String, Sender<Result<()>>),
    PruneOutbox(u64, Sender<Result<()>>),
    Store(StoreWrite, Sender<Result<bool>>),
    SyncDisplay(Arc<Vec<Track>>, Sender<Result<()>>),
    SaveQueue(Arc<QueueModel>, u64, Sender<Result<()>>),
    SaveQueueSlot(u64, Sender<Result<()>>),
}

/// The single writer: an actor thread owns the only read-write connection; clones share it and one read-only handle.
#[derive(Clone)]
pub struct OrbisDb {
    path: Arc<PathBuf>,
    reader: Arc<Mutex<Connection>>,
    writer_tx: SyncSender<WriteOp>,
}

/// `(track_id, curation, is_online, mel_vector)` rows for Orbit Radio.
pub type EmbeddingRow = (String, CurationState, bool, Vec<f32>);

/// `mel_json` of a file analysis gave up on; ingest resets it to `[]` when the file's content changes.
const ANALYSIS_FAILED: &str = "null";

impl OrbisDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
            crate::restrict_private_dir(parent);
        }
        let mut conn = open_rw_connection(db_path)?;
        crate::restrict_private_file(db_path);
        let ro_conn = crate::readers::open_read_only(db_path)?;
        let (tx, rx) = mpsc::sync_channel::<WriteOp>(256);
        thread::Builder::new().name("orbis-db-writer".into()).spawn(move || {
            // What the session's table mirror holds after the last save (see `user_state`).
            let mut synced = None;
            while let Ok(op) = rx.recv() {
                // A panicking op drops its reply sender (the caller gets an error); the actor keeps serving.
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match op {
                    WriteOp::IngestBatch(items, r) => {
                        let _ = r.send(exec_ingest_batch(&mut conn, &items));
                    }
                    WriteOp::SaveAnalysis(an, r) => {
                        let _ = r.send(exec_save_analysis(&conn, &an));
                    }
                    WriteOp::MarkAnalysisFailed(id, r) => {
                        let _ =
                            r.send(conn.execute("UPDATE tracks SET mel_json = ?1 WHERE id = ?2", params![ANALYSIS_FAILED, id]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::SaveWork(w, mvs, r) => {
                        let _ = r.send(exec_save_work(&mut conn, &w, &mvs));
                    }
                    WriteOp::SetCuration(id, st, r) => {
                        let _ = r.send(
                            conn.execute("UPDATE tracks SET curation_state = ?1 WHERE id = ?2", params![st.as_str(), id]).map(|_| ()).map_err(Into::into),
                        );
                    }
                    WriteOp::SetOnline(id, on, r) => {
                        let _ =
                            r.send(conn.execute("UPDATE tracks SET is_online = ?1 WHERE id = ?2", params![i64::from(on), id]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::RelinkPath(fp, path, r) => {
                        let _ = r.send(exec_relink_path(&conn, &fp, &path));
                    }
                    WriteOp::RemoveTracks(ids, force, r) => {
                        let _ = r.send(exec_remove_tracks(&mut conn, &ids, force));
                    }
                    WriteOp::SetPreferredEdition(ck, ed, r) => {
                        let _ = r.send(set_preferred_edition(&conn, &ck, &ed));
                    }
                    WriteOp::SetVolumesOnline(vols, r) => {
                        let _ = r.send(exec_set_volumes_online(&mut conn, &vols));
                    }
                    WriteOp::MarkMissing(flags, r) => {
                        let _ = r.send(crate::reconcile::exec_mark_missing(&mut conn, &flags));
                    }
                    WriteOp::ReenqueueAllSearch(r) => {
                        let _ = r.send(exec_reenqueue_all_search(&mut conn));
                    }
                    WriteOp::SaveDeviceProfile(p, r) => {
                        let _ = r.send(exec_save_device_profile(&conn, &p));
                    }
                    WriteOp::SaveBookmark(n, c, r) => {
                        let _ = r.send(exec_save_bookmark(&conn, &n, &c));
                    }
                    WriteOp::DeleteBookmark(id, r) => {
                        let _ = r.send(exec_delete_bookmark(&conn, &id));
                    }
                    WriteOp::SetTrackTag(tid, tag, on, r) => {
                        let _ = r.send(exec_set_track_tag(&conn, &tid, &tag, on));
                    }
                    WriteOp::SaveCreditsBatch(cs, r) => {
                        let _ = r.send(exec_save_credits_batch(&mut conn, &cs));
                    }
                    WriteOp::SaveRemoteDevice(dev, hash, r) => {
                        let _ = r.send(
                            conn.execute(
                                "INSERT OR REPLACE INTO remote_devices (id, name, token_hash, created_at, revoked) VALUES (?1, ?2, ?3, ?4, ?5)",
                                params![dev.id, dev.name, hash, dev.created_at as i64, i64::from(dev.revoked)],
                            )
                            .map(|_| ())
                            .map_err(Into::into),
                        );
                    }
                    WriteOp::RevokeRemoteDevice(id, r) => {
                        let _ = r.send(conn.execute("UPDATE remote_devices SET revoked = 1 WHERE id = ?1", params![id]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::PruneOutbox(max_seq, r) => {
                        let capped = max_seq.min(i64::MAX as u64) as i64;
                        let _ = r.send(conn.execute("DELETE FROM search_outbox WHERE seq <= ?1", params![capped]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::Store(w, r) => {
                        let _ = r.send(crate::store_ops::exec_store(&conn, &mut synced, &w));
                    }
                    WriteOp::SyncDisplay(tracks, r) => {
                        let _ = r.send(crate::catalog::sync_display(&conn, &tracks));
                    }
                    WriteOp::SaveQueue(model, slot, r) => {
                        let _ = r.send(QueueStore::save(&conn, &model, slot));
                    }
                    WriteOp::SaveQueueSlot(slot, r) => {
                        let _ = r.send(QueueStore::save_slot(&conn, slot));
                    }
                }));
                if run.is_err() {
                    eprintln!("orbis: db writer op panicked; continuing");
                }
            }
        })?;
        Ok(Self { path: Arc::new(db_path.to_path_buf()), reader: Arc::new(Mutex::new(ro_conn)), writer_tx: tx })
    }

    /// The database file, for opening readers on it (`start_readers`, `OrbisStore::open`).
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// One UI write (`OrbisCommand::Store`); `Ok(false)` when it changed nothing.
    pub fn store(&self, write: StoreWrite) -> Result<bool> {
        self.send_op(|tx| WriteOp::Store(write, tx))
    }
    /// Mirrors the library as the UI shows it into the catalog (see `catalog::sync_display`).
    pub fn sync_display(&self, tracks: Arc<Vec<Track>>) -> Result<()> {
        self.send_op(|tx| WriteOp::SyncDisplay(tracks, tx))
    }
    pub fn save_queue(&self, model: Arc<QueueModel>, slot: u64) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveQueue(model, slot, tx))
    }
    pub fn save_queue_slot(&self, slot: u64) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveQueueSlot(slot, tx))
    }
    /// The saved queue and slot, or `None` when none was saved.
    pub fn load_queue(&self) -> Result<Option<(QueueModel, u64)>> {
        self.with_reader(QueueStore::load)
    }
    /// The tracks answering `q`, in its order, as queue rows; only those whose id `keep` accepts.
    pub fn fill_queue(&self, q: &LibraryQuery, keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
        self.with_reader(|c| QueueStore::fill_from_query(c, q, keep))
    }
    /// `(id, row, duration)` of each of `ids` with a catalog row, in their order (duplicates kept): ids enter the queue here.
    pub fn rows_for_ids(&self, ids: &[String]) -> Result<Vec<(String, i64, f32)>> {
        self.with_reader(|c| QueueStore::rows_for_ids(c, ids))
    }
    /// The id of each of `rows`, aligned with it ("" for a row that left the catalog): ids leave the queue here.
    pub fn ids_for_rows(&self, rows: &[i64]) -> Result<Vec<String>> {
        self.with_reader(|c| QueueStore::ids_for_rows(c, rows))
    }

    pub(crate) fn with_reader<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    fn send_op<T>(&self, build: impl FnOnce(Sender<Result<T>>) -> WriteOp) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        self.writer_tx.send(build(tx)).map_err(|_| Error::WriterGone)?;
        rx.recv().map_err(|_| Error::WriterGone)?
    }

    pub fn ingest_batch(&self, items: Vec<IngestTrack>) -> Result<u64> {
        self.send_op(|tx| WriteOp::IngestBatch(items, tx))
    }
    pub fn save_analysis(&self, analysis: TrackAnalysis) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveAnalysis(analysis, tx))
    }
    /// Stops bootstrap from re-enqueueing a file whose analysis failed (until its content changes).
    pub fn mark_analysis_failed(&self, track_id: &str) -> Result<()> {
        self.send_op(|tx| WriteOp::MarkAnalysisFailed(track_id.into(), tx))
    }
    pub fn save_work(&self, work: Work, movements: Vec<Movement>) -> Result<u64> {
        self.send_op(|tx| WriteOp::SaveWork(work, movements, tx))
    }
    pub fn set_curation(&self, track_id: &str, state: CurationState) -> Result<()> {
        self.send_op(|tx| WriteOp::SetCuration(track_id.into(), state, tx))
    }
    pub fn set_online(&self, track_id: &str, online: bool) -> Result<()> {
        self.send_op(|tx| WriteOp::SetOnline(track_id.into(), online, tx))
    }
    pub fn relink_by_fingerprint(&self, fp: &str, new_path: &Path) -> Result<bool> {
        self.send_op(|tx| WriteOp::RelinkPath(fp.into(), new_path.to_path_buf(), tx))
    }
    /// Deletes tracks whose files are gone from an online volume (rows + search docs); returns how many.
    /// Ids whose file still exists or whose volume is unmounted are kept.
    pub fn remove_tracks(&self, ids: Vec<String>) -> Result<u64> {
        self.send_op(|tx| WriteOp::RemoveTracks(ids, false, tx))
    }
    /// Like [`Self::remove_tracks`] but also drops tracks whose files still exist.
    pub fn forget_tracks(&self, ids: Vec<String>) -> Result<u64> {
        self.send_op(|tx| WriteOp::RemoveTracks(ids, true, tx))
    }
    pub fn set_preferred_edition(&self, ck: &str, ed: &str) -> Result<()> {
        self.send_op(|tx| WriteOp::SetPreferredEdition(ck.into(), ed.into(), tx))
    }
    /// Marks every track under each `/Volumes/<name>/` prefix online/offline in one transaction.
    pub fn set_volumes_online(&self, volumes: Vec<(String, bool)>) -> Result<u64> {
        self.send_op(|tx| WriteOp::SetVolumesOnline(volumes, tx))
    }
    /// Flags tracks whose files are gone (`true`: hidden, kept) or back (`false`); returns how many changed.
    pub fn mark_missing(&self, flags: Vec<(String, bool)>) -> Result<u64> {
        self.send_op(|tx| WriteOp::MarkMissing(flags, tx))
    }
    /// Re-inserts outbox rows for every track, credit and work (used after the search index was wiped).
    pub fn reenqueue_all_search(&self) -> Result<u64> {
        self.send_op(WriteOp::ReenqueueAllSearch)
    }
    pub fn save_device_profile(&self, p: DeviceAudioProfile) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveDeviceProfile(p, tx))
    }
    pub fn get_device_profile(&self, name: &str) -> Result<Option<DeviceAudioProfile>> {
        self.with_reader(|c| query_device_profile(c, name))
    }
    pub fn save_lens_bookmark(&self, name: &str, criteria: LensCriteria) -> Result<LensBookmark> {
        self.send_op(|tx| WriteOp::SaveBookmark(name.into(), criteria, tx))
    }
    pub fn delete_lens_bookmark(&self, id: &str) -> Result<()> {
        self.send_op(|tx| WriteOp::DeleteBookmark(id.into(), tx))
    }
    pub fn list_lens_bookmarks(&self) -> Result<Vec<LensBookmark>> {
        self.with_reader(query_bookmarks)
    }
    pub fn set_track_tag(&self, track_id: &str, tag: &str, attached: bool) -> Result<()> {
        self.send_op(|tx| WriteOp::SetTrackTag(track_id.into(), tag.into(), attached, tx))
    }
    pub fn list_track_tags(&self, track_id: &str) -> Result<Vec<String>> {
        self.with_reader(|c| query_track_tags(c, track_id))
    }
    pub fn list_user_tags(&self) -> Result<Vec<FacetBucket>> {
        self.with_reader(query_user_tags)
    }
    pub fn save_credits_batch(&self, credits: Vec<Credit>) -> Result<u64> {
        self.send_op(|tx| WriteOp::SaveCreditsBatch(credits, tx))
    }
    pub fn save_remote_device(&self, d: PairedDevice, hash: String) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveRemoteDevice(d, hash, tx))
    }
    pub fn revoke_remote_device(&self, id: &str) -> Result<()> {
        self.send_op(|tx| WriteOp::RevokeRemoteDevice(id.into(), tx))
    }
    pub fn prune_outbox_up_to(&self, seq: u64) -> Result<()> {
        self.send_op(|tx| WriteOp::PruneOutbox(seq, tx))
    }

    pub fn query_lens(&self, criteria: &LensCriteria) -> Result<LensResult> {
        self.with_reader(|c| query_lens(c, criteria, None))
    }
    /// Lens restricted to `ids` (text matches already resolved by the search index); `criteria.query` is ignored.
    pub fn query_lens_in(&self, criteria: &LensCriteria, ids: &[String]) -> Result<LensResult> {
        self.with_reader(|c| query_lens(c, criteria, Some(ids)))
    }
    pub fn list_album_editions(&self) -> Result<Vec<AlbumEdition>> {
        self.with_reader(list_album_editions)
    }
    pub fn track_loudness_db(&self, track_id: &str, mode: LoudnessNormMode) -> Option<f64> {
        self.with_reader(|c| Ok(query_track_loudness_db(c, track_id, mode))).ok().flatten()
    }
    pub fn album_graph(&self, track_ids: &[String]) -> Result<AlbumGraphDetails> {
        self.with_reader(|c| query_album_graph(c, track_ids))
    }

    pub fn max_search_seq(&self) -> Result<u64> {
        self.with_reader(|conn| {
            let seq: i64 = conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM search_outbox", [], |r| r.get(0))?;
            Ok(seq.max(0) as u64)
        })
    }

    pub fn fetch_outbox_since(&self, since_seq: u64) -> Result<Vec<SearchOutboxDoc>> {
        self.with_reader(|conn| {
            let mut stmt =
                conn.prepare("SELECT seq, entity_kind, entity_id, title, subtitle, body FROM search_outbox WHERE seq > ?1 ORDER BY seq ASC LIMIT 2000")?;
            let capped = since_seq.min(i64::MAX as u64) as i64;
            let rows = stmt.query_map(params![capped], |r| {
                Ok(SearchOutboxDoc {
                    seq: r.get::<_, i64>(0)?.max(0) as u64,
                    entity_kind: r.get(1)?,
                    entity_id: r.get(2)?,
                    title: r.get(3)?,
                    subtitle: r.get(4)?,
                    body: r.get(5)?,
                })
            })?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn has_tracks(&self) -> Result<bool> {
        self.with_reader(|c| Ok(c.query_row("SELECT EXISTS(SELECT 1 FROM tracks)", [], |r| r.get(0))?))
    }

    /// Catalog rows the core never ingested (ingest sets `search_seq` from the outbox): UI saves and migrated payloads.
    pub fn uningested_track_ids(&self) -> Result<std::collections::HashSet<String>> {
        self.with_reader(|c| {
            let mut stmt = c.prepare("SELECT id FROM tracks WHERE search_seq = 0")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            Ok(rows.flatten().collect())
        })
    }

    /// Rows holding an analysis result (or failure marker); cheap change signal for cached Orbit indexes.
    pub fn analysis_count(&self) -> Result<u64> {
        self.with_reader(|c| Ok(c.query_row("SELECT COUNT(*) FROM tracks WHERE mel_json != '[]'", [], |r| r.get::<_, i64>(0))?.max(0) as u64))
    }

    /// Ids that need no (re-)analysis: a `dim`-long vector, or a recorded failure.
    pub fn settled_analysis_ids(&self, dim: usize) -> Result<std::collections::HashSet<String>> {
        self.with_reader(|c| {
            let mut stmt =
                c.prepare("SELECT id FROM tracks WHERE mel_json = ?1 OR CASE WHEN json_valid(mel_json) THEN json_array_length(mel_json) END = ?2")?;
            let rows = stmt.query_map(params![ANALYSIS_FAILED, dim as i64], |r| r.get(0))?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn list_tracks_with_embeddings(&self) -> Result<Vec<EmbeddingRow>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT id, curation_state, is_online, mel_json FROM tracks")?;
            let rows = stmt.query_map([], |r| {
                let mel_str: String = r.get(3)?;
                Ok((r.get(0)?, CurationState::parse(&r.get::<_, String>(1)?), r.get::<_, i64>(2)? != 0, serde_json::from_str(&mel_str).unwrap_or_default()))
            })?;
            Ok(rows.flatten().collect())
        })
    }

    /// Play history from the persisted UI session (`[]` when missing or unreadable).
    pub fn play_history(&self) -> Result<Vec<orbis_types::PlayHistoryEntry>> {
        #[derive(serde::Deserialize)]
        struct History {
            #[serde(default)]
            play_history: Vec<orbis_types::PlayHistoryEntry>,
        }
        self.with_reader(|conn| {
            let json: Option<String> = conn.query_row("SELECT val FROM kv_state WHERE key = 'session_v1'", [], |r| r.get(0)).ok();
            Ok(json.and_then(|j| serde_json::from_str::<History>(&j).ok()).map(|h| h.play_history).unwrap_or_default())
        })
    }

    pub fn list_remote_devices(&self) -> Result<Vec<(PairedDevice, String)>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT id, name, created_at, revoked, token_hash FROM remote_devices ORDER BY created_at DESC")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    PairedDevice { id: r.get(0)?, name: r.get(1)?, created_at: r.get::<_, i64>(2)?.max(0) as u64, revoked: r.get::<_, i64>(3)? != 0 },
                    r.get(4)?,
                ))
            })?;
            Ok(rows.flatten().collect())
        })
    }
}
