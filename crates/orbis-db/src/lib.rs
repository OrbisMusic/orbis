pub mod bookmarks_and_profiles;
mod catalog;
pub mod catalog_graph;
pub mod editions;
mod graph_queries;
mod library_query;
pub mod lens;
pub mod metadata_store;
pub mod queue_store;
pub mod scanner;
pub mod separators;
mod session;
mod user_state;
pub mod tag_credits;
pub mod writer;
mod writer_ops;

pub use catalog_graph::ClassicalGraphIndex;
pub use queue_store::QueueStore;
pub use session::{COUNTED_PLAY_PCT, PersistedSession, default_music_dir};
pub use writer::{EmbeddingRow, IngestTrack, OrbisDb, SearchOutboxDoc};
/// A read-write connection with the schema applied (the core's queue saver owns one).
pub use writer_ops::open_rw_connection;

use anyhow::Result;
use orbis_types::{Mix, Track};
use rusqlite::{Connection, params};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Deserialize)]
struct SeedFile {
    tracks: Vec<SeedTrack>,
    mixes: Vec<SeedMix>,
}

#[derive(Debug, Deserialize)]
struct SeedTrack {
    id: String,
    title: String,
    album: String,
    artist: String,
    genre: String,
    duration: f64,
    wave: Vec<u16>,
    cover_path: PathBuf,
    audio_path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct SeedMix {
    first: String,
    last: String,
    genre: String,
    description: String,
    ids: Vec<String>,
    cover_path: PathBuf,
}

pub struct OrbisStore {
    conn: Connection,
    app_dir: PathBuf,
    /// Hash of the queues last written by `save_session`; they are the library's size, so unchanged ones are skipped.
    saved_queue_hash: std::cell::Cell<u64>,
    /// What the user-state tables hold after the last `save_session` (see `user_state`).
    synced_user_state: std::cell::RefCell<Option<user_state::SyncedState>>,
}

/// 64-bit FNV-1a; stable across releases because track/work ids are derived from it.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn restrict_private_dir(path: &Path) { restrict_mode(path, 0o700); }
pub fn restrict_private_file(path: &Path) { restrict_mode(path, 0o600); }

fn restrict_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

impl OrbisStore {
    pub fn app_support_dir() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| std::env::temp_dir().join(format!("orbis-data-{}", std::process::id())))
            .join("app.orbis.music")
    }

    pub fn open_default() -> Result<Self> {
        let dir = Self::app_support_dir();
        std::fs::create_dir_all(&dir)?;
        restrict_private_dir(&dir);
        Self::open(&dir.join("orbis.sqlite"), dir)
    }

    pub fn open(db_path: &Path, app_dir: PathBuf) -> Result<Self> {
        let conn = writer_ops::open_rw_connection(db_path)?;
        restrict_private_file(db_path);
        Ok(Self { conn, app_dir, saved_queue_hash: Default::default(), synced_user_state: Default::default() })
    }

    pub fn load_catalog(&self) -> (Vec<Track>, Vec<Mix>) {
        let mut tracks = Vec::new();
        let mut mixes = Vec::new();
        let mut seen_ids = HashSet::new();
        let seed_path = self.app_dir.join("seed/seed.json");
        if let Ok(raw) = std::fs::read_to_string(&seed_path)
            && let Ok(seed) = serde_json::from_str::<SeedFile>(&raw)
        {
            for st in seed.tracks {
                let peak = st.wave.iter().copied().max().unwrap_or(1).max(1);
                let wave = if peak <= 255 {
                    st.wave.into_iter().map(|v| v as u8).collect()
                } else {
                    st.wave.into_iter().map(|v| ((u32::from(v) * 255) / u32::from(peak)) as u8).collect()
                };
                seen_ids.insert(st.id.clone());
                tracks.push(Track {
                    id: st.id, title: st.title, album: st.album, artist: st.artist, genre: st.genre,
                    duration: st.duration, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(),
                    is_lossy: false, is_dsd: false, wave,
                    cover_path: Some(st.cover_path).filter(|p| p.exists()),
                    audio_path: st.audio_path,
                });
            }
            for (i, sm) in seed.mixes.into_iter().enumerate() {
                mixes.push(Mix {
                    key: format!("seed:{i}"), art: (i % 10) as u8, first: sm.first, last: sm.last, genre: sm.genre, description: sm.description,
                    ids: sm.ids, cover_path: Some(sm.cover_path).filter(|p| p.exists()),
                });
            }
        }
        // One stat per `/Volumes/<name>` root, not per file: a dead NAS would block startup on every track.
        let mut volume_up: HashMap<PathBuf, bool> = HashMap::new();
        let mut available = |p: &Path| {
            let mut comps = p.components();
            match (comps.next(), comps.next(), comps.next()) {
                (Some(Component::RootDir), Some(Component::Normal(v)), Some(Component::Normal(name))) if v == "Volumes" => {
                    *volume_up.entry(Path::new("/Volumes").join(name)).or_insert_with_key(|root| root.exists())
                }
                _ => p.exists(),
            }
        };
        // Relink can point an old id at a file a later import saved under a new id: show that file once, newest first.
        let mut seen_paths = HashSet::new();
        let mut keep = |t: &Track| {
            available(&t.audio_path) && seen_ids.insert(t.id.clone()) && seen_paths.insert(fnv1a(t.audio_path.as_os_str().as_encoded_bytes()))
        };
        // Catalog rows: `waveform_json` already holds the analysed wave when there is one, else the scanner placeholder.
        if catalog::catalog_lag(&self.conn).ok().flatten().is_some() {
            // shortcut: payload fallback for one release while the catalog migration may lag; delete when user_tracks is dropped
            if let Ok(mut stmt) = self.conn.prepare("SELECT payload FROM user_tracks ORDER BY rowid DESC")
                && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0))
            {
                for payload in rows.flatten() {
                    if let Ok(t) = serde_json::from_str::<Track>(&payload) && keep(&t) {
                        tracks.push(t);
                    }
                }
            }
            // Swap the scanner's header-byte placeholder for the analysed R128 waveform where one exists.
            if let Ok(mut stmt) = self.conn.prepare("SELECT id, waveform_json FROM tracks WHERE lufs IS NOT NULL")
                && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            {
                let mut waves: HashMap<String, Vec<u8>> = rows
                    .flatten()
                    .filter_map(|(id, json)| serde_json::from_str::<Vec<u8>>(&json).ok().filter(|w| !w.is_empty()).map(|w| (id, w)))
                    .collect();
                for t in &mut tracks {
                    if let Some(w) = waves.remove(&t.id) { t.wave = w; }
                }
            }
        } else if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, waveform_json, cover_path, audio_path \
             FROM tracks WHERE scan_order IS NOT NULL ORDER BY scan_order DESC",
        ) && let Ok(rows) = stmt.query_map([], |r| {
            Ok(Track {
                id: r.get(0)?, title: r.get(1)?, album: r.get(2)?, artist: r.get(3)?, genre: r.get(4)?,
                duration: r.get(5)?, sample_rate: r.get(6)?, bit_depth: r.get(7)?, format: r.get(8)?,
                is_lossy: r.get(9)?, is_dsd: r.get(10)?,
                wave: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
                cover_path: r.get::<_, Option<String>>(12)?.map(PathBuf::from),
                audio_path: PathBuf::from(r.get::<_, String>(13)?),
            })
        }) {
            for t in rows.flatten() {
                if keep(&t) {
                    tracks.push(t);
                }
            }
        }
        // Titles already stored before capitalization existed get it on load too.
        for t in &mut tracks { scanner::capitalize_words(&mut t.title); }
        (tracks, mixes)
    }

    /// The analysed 256-band waveform of one track, once the background analysis has saved it.
    pub fn analysed_waveform(&self, id: &str) -> Option<Vec<u8>> {
        let json: String = self.conn
            .query_row("SELECT waveform_json FROM tracks WHERE id = ?1 AND lufs IS NOT NULL", [id], |r| r.get(0))
            .ok()?;
        serde_json::from_str::<Vec<u8>>(&json).ok().filter(|w| !w.is_empty())
    }

    /// Per track id: (scan order, release year). `tracks.rowid` is fixed at first ingest (upserts keep it), so it orders "date added".
    /// Per track id: (scan order, release year, unix seconds it joined the library or 0 when unknown).
    pub fn track_added_and_year(&self) -> HashMap<String, (i64, Option<u16>, u64)> {
        let Ok(mut stmt) = self.conn.prepare("SELECT id, rowid, year, COALESCE(added_at, 0) FROM tracks") else { return HashMap::new() };
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, Option<u16>>(2)?, r.get::<_, i64>(3)?.max(0) as u64))))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Brings the catalog up to date with `user_tracks`, in short batches; meant for a background thread at startup.
    /// Until it finishes, `load_catalog` reads the payloads, so the visible library is the same either way.
    pub fn migrate_catalog(&self) -> Result<()> {
        catalog::migrate_catalog(&self.conn)
    }

    /// How many tracks answer `q` (visible rows of the display mirror only).
    pub fn query_count(&self, q: &orbis_types::library_query::LibraryQuery) -> Result<u64> {
        library_query::count(&self.conn, q)
    }

    /// The ids answering `q`, in the tracks table's order, from `offset`; `limit` caps the window.
    pub fn query_ids(&self, q: &orbis_types::library_query::LibraryQuery, offset: u64, limit: u64) -> Result<Vec<String>> {
        library_query::ids(&self.conn, q, offset, limit)
    }

    /// Where `id` sits in the answer to `q`, or `None` when it is not part of it.
    pub fn query_position(&self, q: &orbis_types::library_query::LibraryQuery, id: &str) -> Result<Option<u64>> {
        library_query::position(&self.conn, q, id)
    }

    /// One window of a grid's cards (albums, artists or genres), by name.
    pub fn query_groups(&self, kind: orbis_types::library_query::GroupKind, offset: u64, limit: u64) -> Result<Vec<orbis_types::library_query::GroupRow>> {
        library_query::groups(&self.conn, kind, offset, limit)
    }

    /// How many cards a grid has.
    pub fn query_group_count(&self, kind: orbis_types::library_query::GroupKind) -> Result<u64> {
        library_query::group_count(&self.conn, kind)
    }

    /// Mirrors the library as the UI shows it into the catalog (see `catalog::sync_display`); run it off the UI thread.
    pub fn sync_display(&self, tracks: &[Track]) -> Result<()> {
        catalog::sync_display(&self.conn, tracks)
    }

    pub fn save_user_tracks(&self, tracks: &[Track]) -> Result<usize> {
        // IMMEDIATE: a background migration batch committing between our read and write would otherwise fail the save.
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        // While the catalog lags, leave `scan_order` to the migration: a fresh rowid here would mark older rows as done.
        let synced = catalog::catalog_lag(&tx)?.is_none();
        let mut count = 0;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO user_tracks (id, payload) VALUES (?1, ?2)",
            )?;
            for t in tracks {
                let json = serde_json::to_string(t)?;
                stmt.execute(params![t.id, json])?;
                // The payload's rowid is the "#" order, so the catalog matches `user_tracks ORDER BY rowid DESC`.
                catalog::upsert_catalog_track(&tx, t, synced.then(|| tx.last_insert_rowid()))?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }
}
