use crate::editions::{list_album_editions, set_preferred_edition};
use crate::graph_queries::{query_album_graph, query_track_loudness_db};
use crate::lens::query_lens;
use crate::writer_ops::{
    exec_ingest_batch, exec_save_analysis, exec_save_work, open_rw_connection,
};
use anyhow::Result;
use orbis_types::{
    AlbumEdition, AlbumGraphDetails, Credit, CurationState, GearProfile, LensCriteria, LensResult,
    LoudnessNormMode, Movement, PairedDevice, Track, TrackAnalysis, Work,
};
use rusqlite::{Connection, OpenFlags, params};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

mod queries;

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
}

enum WriteOp {
    IngestBatch(Vec<IngestTrack>, Sender<Result<u64>>),
    SaveAnalysis(TrackAnalysis, Sender<Result<()>>),
    SaveWork(Work, Vec<Movement>, Sender<Result<u64>>),
    SetCuration(String, CurationState, Sender<Result<()>>),
    SetOnline(String, bool, Sender<Result<()>>),
    RelinkPath(String, PathBuf, Sender<Result<bool>>),
    SetPreferredEdition(String, String, Sender<Result<()>>),
    SaveGearProfile(GearProfile, Sender<Result<()>>),
    SaveRemoteDevice(PairedDevice, String, Sender<Result<()>>),
    RevokeRemoteDevice(String, Sender<Result<()>>),
}

/// Zero-`SQLITE_BUSY` Single-Writer Actor paired with a persistent `64MB mmap` read-only handle.
#[derive(Clone)]
pub struct OrbisDb {
    reader: Arc<Mutex<Connection>>,
    writer_tx: Sender<WriteOp>,
}

impl OrbisDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        drop(open_rw_connection(db_path)?);
        let ro_conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        ro_conn.execute_batch("PRAGMA busy_timeout = 5000; PRAGMA mmap_size = 67108864;")?;
        let path_owned = db_path.to_path_buf();
        let (tx, rx) = mpsc::channel::<WriteOp>();
        thread::spawn(move || {
            let Ok(mut conn) = open_rw_connection(&path_owned) else {
                return;
            };
            while let Ok(op) = rx.recv() {
                match op {
                    WriteOp::IngestBatch(items, r) => {
                        let _ = r.send(exec_ingest_batch(&mut conn, &items));
                    }
                    WriteOp::SaveAnalysis(an, r) => {
                        let _ = r.send(exec_save_analysis(&conn, &an));
                    }
                    WriteOp::SaveWork(w, mvs, r) => {
                        let _ = r.send(exec_save_work(&mut conn, &w, &mvs));
                    }
                    WriteOp::SetCuration(id, st, r) => {
                        let _ = r.send(
                            conn.execute(
                                "UPDATE tracks SET curation_state = ?1 WHERE id = ?2",
                                params![st.as_str(), id],
                            )
                            .map(|_| ())
                            .map_err(Into::into),
                        );
                    }
                    WriteOp::SetOnline(id, on, r) => {
                        let _ = r.send(
                            conn.execute(
                                "UPDATE tracks SET is_online = ?1 WHERE id = ?2",
                                params![i64::from(on), id],
                            )
                            .map(|_| ())
                            .map_err(Into::into),
                        );
                    }
                    WriteOp::RelinkPath(fp, path, r) => {
                        let _ = r.send(conn.execute("UPDATE tracks SET audio_path = ?1, is_online = 1 WHERE fingerprint_blake3 = ?2", params![path.to_string_lossy(), fp]).map(|n| n > 0).map_err(Into::into));
                    }
                    WriteOp::SetPreferredEdition(ck, ed, r) => {
                        let _ = r.send(set_preferred_edition(&conn, &ck, &ed));
                    }
                    WriteOp::SaveGearProfile(gp, r) => {
                        let res = serde_json::to_string(&gp).map_err(anyhow::Error::from).and_then(|j| {
                            conn.execute("INSERT OR REPLACE INTO gear_profiles (id, name, payload) VALUES (?1, ?2, ?3)", params![gp.id, gp.name, j])?;
                            Ok(())
                        });
                        let _ = r.send(res);
                    }
                    WriteOp::SaveRemoteDevice(dev, hash, r) => {
                        let _ = r.send(conn.execute("INSERT OR REPLACE INTO remote_devices (id, name, token_hash, created_at, revoked) VALUES (?1, ?2, ?3, ?4, ?5)", params![dev.id, dev.name, hash, dev.created_at as i64, i64::from(dev.revoked)]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::RevokeRemoteDevice(id, r) => {
                        let _ = r.send(
                            conn.execute(
                                "UPDATE remote_devices SET revoked = 1 WHERE id = ?1",
                                params![id],
                            )
                            .map(|_| ())
                            .map_err(Into::into),
                        );
                    }
                }
            }
        });
        Ok(Self {
            reader: Arc::new(Mutex::new(ro_conn)),
            writer_tx: tx,
        })
    }

    fn with_reader<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    fn send_op<T>(&self, build: impl FnOnce(Sender<Result<T>>) -> WriteOp) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        self.writer_tx
            .send(build(tx))
            .map_err(|_| anyhow::anyhow!("db writer actor stopped"))?;
        rx.recv()
            .map_err(|_| anyhow::anyhow!("db writer actor dropped reply"))?
    }

    pub fn ingest_batch(&self, items: Vec<IngestTrack>) -> Result<u64> {
        self.send_op(|tx| WriteOp::IngestBatch(items, tx))
    }
    pub fn save_analysis(&self, analysis: TrackAnalysis) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveAnalysis(analysis, tx))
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
    pub fn set_preferred_edition(&self, ck: &str, ed: &str) -> Result<()> {
        self.send_op(|tx| WriteOp::SetPreferredEdition(ck.into(), ed.into(), tx))
    }
    pub fn save_gear_profile(&self, p: GearProfile) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveGearProfile(p, tx))
    }
    pub fn save_remote_device(&self, d: PairedDevice, hash: String) -> Result<()> {
        self.send_op(|tx| WriteOp::SaveRemoteDevice(d, hash, tx))
    }
    pub fn revoke_remote_device(&self, id: &str) -> Result<()> {
        self.send_op(|tx| WriteOp::RevokeRemoteDevice(id.into(), tx))
    }
}
