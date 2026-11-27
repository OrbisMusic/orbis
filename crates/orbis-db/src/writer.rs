use crate::editions::{list_album_editions, set_preferred_edition};
use crate::graph_queries::{query_album_graph, query_track_loudness_db};
use crate::lens::query_lens;
use crate::writer_ops::{exec_ingest_batch, exec_save_analysis, exec_save_work, open_rw_connection};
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
            let Ok(mut conn) = open_rw_connection(&path_owned) else { return };
            while let Ok(op) = rx.recv() {
                match op {
                    WriteOp::IngestBatch(items, r) => { let _ = r.send(exec_ingest_batch(&mut conn, &items)); }
                    WriteOp::SaveAnalysis(an, r) => { let _ = r.send(exec_save_analysis(&conn, &an)); }
                    WriteOp::SaveWork(w, mvs, r) => { let _ = r.send(exec_save_work(&mut conn, &w, &mvs)); }
                    WriteOp::SetCuration(id, st, r) => {
                        let _ = r.send(conn.execute("UPDATE tracks SET curation_state = ?1 WHERE id = ?2", params![st.as_str(), id]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::SetOnline(id, on, r) => {
                        let _ = r.send(conn.execute("UPDATE tracks SET is_online = ?1 WHERE id = ?2", params![i64::from(on), id]).map(|_| ()).map_err(Into::into));
                    }
                    WriteOp::RelinkPath(fp, path, r) => {
                        let _ = r.send(conn.execute("UPDATE tracks SET audio_path = ?1, is_online = 1 WHERE fingerprint_blake3 = ?2", params![path.to_string_lossy(), fp]).map(|n| n > 0).map_err(Into::into));
                    }
                    WriteOp::SetPreferredEdition(ck, ed, r) => { let _ = r.send(set_preferred_edition(&conn, &ck, &ed)); }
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
                        let _ = r.send(conn.execute("UPDATE remote_devices SET revoked = 1 WHERE id = ?1", params![id]).map(|_| ()).map_err(Into::into));
                    }
                }
            }
        });
        Ok(Self { reader: Arc::new(Mutex::new(ro_conn)), writer_tx: tx })
    }

    fn with_reader<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self.reader.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    fn send_op<T>(&self, build: impl FnOnce(Sender<Result<T>>) -> WriteOp) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        self.writer_tx.send(build(tx)).map_err(|_| anyhow::anyhow!("db writer actor stopped"))?;
        rx.recv().map_err(|_| anyhow::anyhow!("db writer actor dropped reply"))?
    }

    pub fn ingest_batch(&self, items: Vec<IngestTrack>) -> Result<u64> { self.send_op(|tx| WriteOp::IngestBatch(items, tx)) }
    pub fn save_analysis(&self, analysis: TrackAnalysis) -> Result<()> { self.send_op(|tx| WriteOp::SaveAnalysis(analysis, tx)) }
    pub fn save_work(&self, work: Work, movements: Vec<Movement>) -> Result<u64> { self.send_op(|tx| WriteOp::SaveWork(work, movements, tx)) }
    pub fn set_curation(&self, track_id: &str, state: CurationState) -> Result<()> { self.send_op(|tx| WriteOp::SetCuration(track_id.into(), state, tx)) }
    pub fn set_online(&self, track_id: &str, online: bool) -> Result<()> { self.send_op(|tx| WriteOp::SetOnline(track_id.into(), online, tx)) }
    pub fn relink_by_fingerprint(&self, fp: &str, new_path: &Path) -> Result<bool> { self.send_op(|tx| WriteOp::RelinkPath(fp.into(), new_path.to_path_buf(), tx)) }
    pub fn set_preferred_edition(&self, ck: &str, ed: &str) -> Result<()> { self.send_op(|tx| WriteOp::SetPreferredEdition(ck.into(), ed.into(), tx)) }
    pub fn save_gear_profile(&self, p: GearProfile) -> Result<()> { self.send_op(|tx| WriteOp::SaveGearProfile(p, tx)) }
    pub fn save_remote_device(&self, d: PairedDevice, hash: String) -> Result<()> { self.send_op(|tx| WriteOp::SaveRemoteDevice(d, hash, tx)) }
    pub fn revoke_remote_device(&self, id: &str) -> Result<()> { self.send_op(|tx| WriteOp::RevokeRemoteDevice(id.into(), tx)) }

    pub fn query_lens(&self, criteria: &LensCriteria) -> Result<LensResult> { self.with_reader(|c| query_lens(c, criteria)) }
    pub fn list_album_editions(&self) -> Result<Vec<AlbumEdition>> { self.with_reader(list_album_editions) }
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
            let mut stmt = conn.prepare("SELECT seq, entity_kind, entity_id, title, subtitle, body FROM search_outbox WHERE seq > ?1 ORDER BY seq ASC")?;
            let rows = stmt.query_map(params![since_seq as i64], |r| {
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

    pub fn list_tracks_with_embeddings(&self) -> Result<Vec<(String, CurationState, bool, Vec<f32>)>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT id, curation_state, is_online, mel_json FROM tracks")?;
            let rows = stmt.query_map([], |r| {
                let mel_str: String = r.get(3)?;
                Ok((
                    r.get(0)?,
                    CurationState::parse(&r.get::<_, String>(1)?),
                    r.get::<_, i64>(2)? != 0,
                    serde_json::from_str(&mel_str).unwrap_or_default(),
                ))
            })?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn list_remote_devices(&self) -> Result<Vec<(PairedDevice, String)>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT id, name, created_at, revoked, token_hash FROM remote_devices ORDER BY created_at DESC")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    PairedDevice {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        created_at: r.get::<_, i64>(2)?.max(0) as u64,
                        revoked: r.get::<_, i64>(3)? != 0,
                    },
                    r.get(4)?,
                ))
            })?;
            Ok(rows.flatten().collect())
        })
    }

    pub fn list_gear_profiles(&self) -> Result<Vec<GearProfile>> {
        self.with_reader(|conn| {
            let mut stmt = conn.prepare("SELECT payload FROM gear_profiles ORDER BY name ASC")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.flatten().filter_map(|j| serde_json::from_str(&j).ok()).collect())
        })
    }
}
