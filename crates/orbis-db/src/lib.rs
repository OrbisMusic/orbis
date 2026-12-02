pub mod bookmarks_and_profiles;
mod catalog;
pub mod catalog_graph;
pub mod editions;
mod error;
mod graph_queries;
pub mod lens;
mod library_query;
pub mod metadata_store;
pub mod queue_store;
pub mod scanner;
pub mod separators;
mod session;
pub mod tag_credits;
mod user_state;
pub mod writer;
mod writer_ops;

pub use catalog_graph::ClassicalGraphIndex;
pub use error::{Error, Result};
pub use queue_store::QueueStore;
pub use session::{COUNTED_PLAY_PCT, PersistedSession, default_music_dir};
pub use writer::{EmbeddingRow, IngestTrack, OrbisDb, SearchOutboxDoc};
/// A read-write connection with the schema applied (the core's queue saver owns one).
pub use writer_ops::open_rw_connection;

use orbis_types::{Mix, Track};
use rusqlite::Connection;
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

pub fn restrict_private_dir(path: &Path) {
    restrict_mode(path, 0o700);
}
pub fn restrict_private_file(path: &Path) {
    restrict_mode(path, 0o600);
}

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
        dirs::data_dir().unwrap_or_else(|| std::env::temp_dir().join(format!("orbis-data-{}", std::process::id()))).join("app.orbis.music")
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
        Ok(Self { conn, app_dir, synced_user_state: Default::default() })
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
                    id: st.id,
                    title: st.title,
                    album: st.album,
                    artist: st.artist,
                    genre: st.genre,
                    duration: st.duration,
                    sample_rate: 44_100,
                    bit_depth: 16,
                    format: "FLAC".into(),
                    is_lossy: false,
                    is_dsd: false,
                    wave,
                    cover_path: Some(st.cover_path).filter(|p| p.exists()),
                    audio_path: st.audio_path,
                });
            }
            for (i, sm) in seed.mixes.into_iter().enumerate() {
                mixes.push(Mix {
                    key: format!("seed:{i}"),
                    art: (i % 10) as u8,
                    first: sm.first,
                    last: sm.last,
                    genre: sm.genre,
                    description: sm.description,
                    ids: sm.ids,
                    cover_path: Some(sm.cover_path).filter(|p| p.exists()),
                });
            }
        }
        // Relink can point an old id at a file a later import saved under a new id: show that file once, newest first.
        let mut seen_paths = HashSet::new();
        let mut keep = |t: &Track| seen_ids.insert(t.id.clone()) && seen_paths.insert(fnv1a(t.audio_path.as_os_str().as_encoded_bytes()));
        // Catalog rows without their waves: only the playing track shows one, so it is read on demand
        // (`waveform`) instead of parsing a JSON array per track at startup.
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cover_path, audio_path \
             FROM tracks WHERE scan_order IS NOT NULL ORDER BY scan_order DESC",
        ) && let Ok(rows) = stmt.query_map([], |r| {
            Ok(Track {
                id: r.get(0)?,
                title: r.get(1)?,
                album: r.get(2)?,
                artist: r.get(3)?,
                genre: r.get(4)?,
                duration: r.get(5)?,
                sample_rate: r.get(6)?,
                bit_depth: r.get(7)?,
                format: r.get(8)?,
                is_lossy: r.get(9)?,
                is_dsd: r.get(10)?,
                wave: Vec::new(),
                cover_path: r.get::<_, Option<String>>(11)?.map(PathBuf::from),
                audio_path: PathBuf::from(r.get::<_, String>(12)?),
            })
        }) {
            let rows: Vec<Track> = rows.flatten().collect();
            let up = files_available(&rows);
            tracks.extend(rows.into_iter().zip(up).filter(|(t, up)| *up && keep(t)).map(|(t, _)| t));
        }
        // Titles already stored before capitalization existed get it on load too.
        for t in &mut tracks {
            scanner::capitalize_words(&mut t.title);
        }
        (tracks, mixes)
    }

    /// One track's waveform and whether it is the analysed one (else the scanner's placeholder, until the
    /// background analysis saves the real 256-band wave).
    pub fn waveform(&self, id: &str) -> Option<(Vec<u8>, bool)> {
        let (json, analysed): (String, bool) =
            self.conn.query_row("SELECT waveform_json, lufs IS NOT NULL FROM tracks WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).ok()?;
        serde_json::from_str::<Vec<u8>>(&json).ok().filter(|w| !w.is_empty()).map(|w| (w, analysed))
    }

    /// Per track id: (scan order, release year). `tracks.rowid` is fixed at first ingest (upserts keep it), so it orders "date added".
    /// Per track id: (scan order, release year, unix seconds it joined the library or 0 when unknown).
    pub fn track_added_and_year(&self) -> HashMap<String, (i64, Option<u16>, u64)> {
        let Ok(mut stmt) = self.conn.prepare("SELECT id, rowid, year, COALESCE(added_at, 0) FROM tracks") else { return HashMap::new() };
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, Option<u16>>(2)?, r.get::<_, i64>(3)?.max(0) as u64))))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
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

    /// Saves tracks into the catalog; each becomes the newest in "#" order (a re-save moves it to the top).
    pub fn save_user_tracks(&self, tracks: &[Track]) -> Result<usize> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        let mut next: i64 = tx.query_row("SELECT COALESCE(MAX(scan_order), 0) FROM tracks", [], |r| r.get(0))?;
        for t in tracks {
            next += 1;
            catalog::upsert_catalog_track(&tx, t, Some(next))?;
        }
        tx.commit()?;
        Ok(tracks.len())
    }
}

/// Whether each track's file is there. One stat per `/Volumes/<name>` root, not per file (a dead NAS would block
/// startup on every track); other files are checked on all cores, since a million sequential stats take seconds.
fn files_available(tracks: &[Track]) -> Vec<bool> {
    let volume_root = |p: &Path| {
        let mut comps = p.components();
        match (comps.next(), comps.next(), comps.next()) {
            (Some(Component::RootDir), Some(Component::Normal(v)), Some(Component::Normal(name))) if v == "Volumes" => Some(Path::new("/Volumes").join(name)),
            _ => None,
        }
    };
    let mut volume_up: HashMap<PathBuf, bool> = HashMap::new();
    for root in tracks.iter().filter_map(|t| volume_root(&t.audio_path)) {
        volume_up.entry(root).or_insert_with_key(|r| r.exists());
    }
    let check = |t: &Track| volume_root(&t.audio_path).map_or_else(|| t.audio_path.exists(), |r| volume_up[&r]);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    let chunk = tracks.len().div_ceil(workers).max(1);
    std::thread::scope(|s| {
        let parts: Vec<_> = tracks.chunks(chunk).map(|part| (part.len(), s.spawn(move || part.iter().map(check).collect::<Vec<bool>>()))).collect();
        // A failed check keeps its tracks (one bool per track either way, so the zip with `tracks` stays aligned).
        parts.into_iter().flat_map(|(n, h)| h.join().unwrap_or_else(|_| vec![true; n])).collect()
    })
}
