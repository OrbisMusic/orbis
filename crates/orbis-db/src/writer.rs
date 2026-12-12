mod actor;
mod display_ops;

use crate::OrbisStore;
use crate::bookmarks_and_profiles::{query_bookmarks, query_device_profile, query_track_tags, query_user_tags};
use crate::editions::list_album_editions;
use crate::graph_queries::{query_album_graph, query_track_loudness_db};
use crate::lens::query_lens;
use crate::queue_store::{QueueEntry, QueueModel, QueueStore};
use crate::writer_ops::open_rw_connection;
use crate::{Error, Result};
pub(crate) use actor::WriteOp;
use orbis_types::library_query::LibraryQuery;
use orbis_types::{
    AlbumEdition, AlbumGraphDetails, Credit, CurationState, DeviceAudioProfile, FacetBucket, LensBookmark, LensCriteria, LensResult, LoudnessNormMode,
    Movement, PairedDevice, StoreWrite, Track, TrackAnalysis, Work,
};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{self, Sender, SyncSender, TrySendError};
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

/// The single writer: an actor thread owns the only read-write connection; clones share it and one read-only handle.
#[derive(Clone)]
pub struct OrbisDb {
    path: Arc<PathBuf>,
    reader: Arc<Mutex<Connection>>,
    writer_tx: SyncSender<WriteOp>,
    /// The catalog generation: moved by the writer after each write that changes what listings show (tracks saved,
    /// ingested, removed or marked missing, the display mirror, likes, ratings and play counts); never by queue or
    /// metadata writes. Readers close listings opened at an older one.
    generation: Arc<AtomicU64>,
    /// Catalog restores done by the writer: a queue saver started before the last one is ignored, so the old queue
    /// never lands in the restored database.
    restores: Arc<AtomicU64>,
}

/// `(track_id, curation, is_online, mel_vector)` rows for Orbit Radio.
pub type EmbeddingRow = (String, CurationState, bool, Vec<f32>);

/// `mel_json` of a file analysis gave up on; ingest resets it to `[]` when the file's content changes.
pub(crate) const ANALYSIS_FAILED: &str = "null";

impl OrbisDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
            crate::restrict_private_dir(parent);
        }
        let conn = open_rw_connection(db_path)?;
        crate::restrict_private_file(db_path);
        let ro_conn = crate::readers::open_read_only(db_path)?;
        let (tx, rx) = mpsc::sync_channel::<WriteOp>(256);
        let generation = Arc::new(AtomicU64::new(0));
        let restores = Arc::new(AtomicU64::new(0));
        let (catalog, epoch) = (Arc::clone(&generation), Arc::clone(&restores));
        thread::Builder::new().name("orbis-db-writer".into()).spawn(move || actor::run(conn, &rx, &catalog, &epoch))?;
        Ok(Self { path: Arc::new(db_path.to_path_buf()), reader: Arc::new(Mutex::new(ro_conn)), writer_tx: tx, generation, restores })
    }

    /// The database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The catalog generation now (see the field): caches of catalog rows are stale once it moves.
    pub fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Acquire)
    }

    /// A read-only store on this database whose listings close when this writer changes the catalog.
    pub fn open_store(&self, app_dir: PathBuf) -> Result<OrbisStore> {
        OrbisStore::open_at(&self.path, app_dir, Arc::clone(&self.generation))
    }

    /// One UI write, waiting for it; `Ok(false)` when it changed nothing.
    pub fn store(&self, write: StoreWrite) -> Result<bool> {
        let (tx, rx) = mpsc::channel();
        self.store_then(write, move |r| {
            let _ = tx.send(r);
        });
        rx.recv().map_err(|_| Error::WriterGone)?
    }

    /// Queues one UI write and returns at once; `done` runs on the writer thread with the outcome (`WriterBusy` when
    /// its queue is full, so no caller ever waits on it).
    pub fn store_then(&self, write: StoreWrite, done: impl FnOnce(Result<bool>) + Send + 'static) {
        match self.writer_tx.try_send(WriteOp::Store(write, Box::new(done))) {
            Ok(()) => {}
            Err(TrySendError::Full(WriteOp::Store(_, done))) => done(Err(Error::WriterBusy)),
            Err(TrySendError::Disconnected(WriteOp::Store(_, done))) => done(Err(Error::WriterGone)),
            Err(_) => {}
        }
    }
    /// Test fixture: writes exactly this display list (see `catalog::sync_display`); the app's writes compute it themselves.
    pub fn sync_display(&self, tracks: Arc<Vec<Track>>) -> Result<()> {
        self.send_op(|tx| WriteOp::SyncDisplay(tracks, tx))
    }
    /// The restore count now: a queue saver keeps the one it started with and passes it to every save.
    pub fn restore_epoch(&self) -> u64 {
        self.restores.load(std::sync::atomic::Ordering::Acquire)
    }
    /// Saves are dropped (and answered `Ok`) when a restore happened after `epoch` was read.
    pub fn save_queue(&self, model: Arc<QueueModel>, slot: u64, epoch: u64) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveQueue(model, slot, epoch, tx))
    }
    pub fn save_queue_slot(&self, slot: u64, epoch: u64) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveQueueSlot(slot, epoch, tx))
    }
    /// The saved queue and slot, or `None` when none was saved.
    pub fn load_queue(&self) -> Result<Option<(QueueModel, u64)>> {
        self.with_reader(QueueStore::load)
    }
    /// The tracks answering `q`, in its order, as queue rows; only those whose id `keep` accepts.
    pub fn fill_queue(&self, q: &LibraryQuery, keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
        self.with_reader(|c| QueueStore::fill_from_query(c, q, keep))
    }
    /// The tracks of the albums `q` keeps, album by album in the grid's order, as queue rows; only those whose id `keep` accepts.
    pub fn fill_queue_albums(&self, q: &orbis_types::library_query::AlbumQuery, keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
        self.with_reader(|c| crate::listing::albums::fill_entries(c, q, keep))
    }
    /// The tracks of the artists `q` keeps, artist by artist in the grid's order, as queue rows; only those whose id `keep` accepts.
    pub fn fill_queue_artists(&self, q: &orbis_types::artist_view::ArtistQuery, keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
        self.with_reader(|c| crate::listing::artists::fill_entries(c, q, keep))
    }
    /// The tracks of the composers `q` lists (or of `only`), composer by composer in the grid's order, as queue rows; only those whose id `keep` accepts.
    pub fn fill_queue_composers(
        &self,
        q: &orbis_types::classical_view::ClassicalQuery,
        only: Option<&str>,
        keep: impl FnMut(&str) -> bool,
    ) -> Result<Vec<QueueEntry>> {
        self.with_reader(|c| crate::listing::composers::fill_entries(c, q, only, keep))
    }
    /// One recording of each work `q` lists as queue rows (see `listing::compositions::fill_entries`).
    pub fn fill_queue_compositions(
        &self,
        q: &orbis_types::classical_view::ClassicalQuery,
        pinned: &std::collections::BTreeMap<String, String>,
        work_shuffle: Option<u64>,
        only: Option<&str>,
        keep: impl FnMut(&str) -> bool,
    ) -> Result<Vec<QueueEntry>> {
        self.with_reader(|c| crate::listing::compositions::fill_entries(c, q, pinned, work_shuffle, only, keep))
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

    pub(crate) fn send_op<T>(&self, build: impl FnOnce(Sender<Result<T>>) -> WriteOp) -> Result<T> {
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
    pub fn list_album_editions(&self, cluster_key: Option<&str>) -> Result<Vec<AlbumEdition>> {
        self.with_reader(|c| list_album_editions(c, cluster_key))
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
    /// At most `limit` of them: ingest the page, then ask again, so a 1M catalog never sits in memory.
    pub fn uningested_track_ids(&self, limit: usize) -> Result<Vec<String>> {
        self.with_reader(|c| {
            let mut stmt = c.prepare_cached("SELECT id FROM tracks WHERE search_seq = 0 LIMIT ?1")?;
            let rows = stmt.query_map([limit as i64], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Ids that need no (re-)analysis: a `dim`-long vector, or a recorded failure.
    pub fn settled_analysis_ids(&self, dim: usize) -> Result<std::collections::HashSet<String>> {
        self.with_reader(|c| {
            let mut stmt = c.prepare(&format!("SELECT a.track_id FROM track_analysis a WHERE {}", crate::library_reads::SETTLED))?;
            let rows = stmt.query_map(params![ANALYSIS_FAILED, dim as i64], |r| r.get(0))?;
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
