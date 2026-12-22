mod artist_detail;
mod backup;
pub mod bookmarks_and_profiles;
mod catalog;
pub mod catalog_graph;
mod classical_index;
pub mod dsf_id3;
pub mod editions;
mod enrich_jobs;
mod error;
mod graph_queries;
pub mod lens;
mod library_query;
mod library_reads;
mod listing;
pub mod metadata_store;
mod qos;
pub mod queue_store;
mod radio_reads;
mod readers;
mod reconcile;
pub mod scanner;
mod seed;
pub mod separators;
mod session;
mod store_ops;
pub mod tag_actions_store;
pub mod tag_credits;
pub mod tag_target;
pub mod tag_undo;
#[cfg(test)]
mod testing;
mod user_profile;
mod user_state;
pub mod writer;
mod writer_ops;

pub use error::{Error, Result};
pub use library_reads::ANALYSIS_WINDOW;
pub use qos::set_user_initiated_qos;
pub use queue_store::QueueStore;
pub use radio_reads::ORBIT_CANDIDATES;
pub use readers::start_readers;
pub use reconcile::reconcile_missing;
pub use writer::{EmbeddingRow, IngestTrack, OrbisDb, SearchOutboxDoc};

use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Read-only access to the store (one connection); every write goes through the writer actor, [`OrbisDb`].
pub struct OrbisStore {
    conn: Connection,
    app_dir: PathBuf,
    /// Open listings and their page anchors (see `listing`).
    listings: std::cell::RefCell<listing::Listings>,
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
    /// The app's database (`~/.orbis/db/orbis.sqlite`).
    pub fn default_path() -> PathBuf {
        orbis_types::default_db_path()
    }

    pub fn open_default() -> Result<Self> {
        Self::open(&Self::default_path(), orbis_types::app_support_dir())
    }

    /// Opens a read-only connection; the writer ([`OrbisDb::open`]) must have created the database first. Its listings
    /// never see the catalog change: in a process that writes, open the store with [`OrbisDb::open_store`].
    pub fn open(db_path: &Path, app_dir: PathBuf) -> Result<Self> {
        Self::open_at(db_path, app_dir, Default::default())
    }

    /// A store whose listings close when `generation` (the writer's catalog counter) moves.
    pub(crate) fn open_at(db_path: &Path, app_dir: PathBuf, generation: std::sync::Arc<std::sync::atomic::AtomicU64>) -> Result<Self> {
        let listings = std::cell::RefCell::new(listing::Listings::new(generation));
        Ok(Self { conn: readers::open_read_only(db_path)?, app_dir, listings })
    }

    /// One track's waveform and whether it is the analysed one (else the scanner's placeholder, until the
    /// background analysis saves the real 256-band wave).
    pub fn waveform(&self, id: &str) -> Option<(Vec<u8>, bool)> {
        let (json, analysed): (String, bool) = self
            .conn
            .query_row(
                "SELECT COALESCE((SELECT waveform_json FROM track_analysis WHERE track_id = ?1), '[]'), lufs IS NOT NULL FROM tracks WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        serde_json::from_str::<Vec<u8>>(&json).ok().filter(|w| !w.is_empty()).map(|w| (w, analysed))
    }

    /// The year most of these tracks were released (the later one on a tie); `None` when none has one.
    pub fn most_common_year(&self, ids: &[String]) -> Option<u16> {
        self.conn
            .query_row(
                "SELECT year FROM tracks WHERE year IS NOT NULL AND id IN (SELECT value FROM json_each(?1)) \
                 GROUP BY year ORDER BY COUNT(*) DESC, year DESC LIMIT 1",
                [serde_json::to_string(ids).ok()?],
                |r| r.get(0),
            )
            .ok()
    }

    /// Where `id` sits in the answer to `q`, or `None` when it is not part of it.
    pub fn query_position(&self, q: &orbis_types::library_query::LibraryQuery, id: &str) -> Result<Option<u64>> {
        library_query::position(&self.conn, q, id)
    }
}
