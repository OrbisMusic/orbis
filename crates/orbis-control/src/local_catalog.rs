//! This Mac's catalog as the app opens it: the process's one writer, opened before anything reads it, and what the
//! window reads of it at launch. Every later read goes through the core handle's `QueryHandle`, every write through
//! its `Store` commands.

use crate::{CoreHandle, OrbisCore, Result};
use async_channel::Receiver;
use orbis_db::{OrbisDb, OrbisStore};
use orbis_types::catalog_keys::Renames;
use orbis_types::{AlbumMetadata, ArtistMetadata, ClassicalGraphIndex, Mix, PersistedSession, QueryHandle, Track, TrackMetadata, UserProfile, UserTag};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Reader threads behind a handle whose core serves no catalog reads.
const READERS: usize = 2;

pub struct LocalCatalog {
    db: OrbisDb,
    store: OrbisStore,
}

/// What the window reads of the catalog when it opens.
pub struct CatalogReads {
    pub album_meta: HashMap<String, AlbumMetadata>,
    pub artist_meta: HashMap<String, ArtistMetadata>,
    /// With the analyzer's measurements laid over them.
    pub track_meta: HashMap<String, TrackMetadata>,
    pub classical_graph: ClassicalGraphIndex,
    pub user_tags: Vec<UserTag>,
}

impl LocalCatalog {
    /// The app's `orbis.sqlite`, else a temporary one; `true` with it when it fell back.
    pub fn open_default() -> Result<(Self, bool)> {
        match Self::open(&OrbisStore::default_path(), orbis_types::app_support_dir()) {
            Ok(catalog) => Ok((catalog, false)),
            Err(_) => {
                let fallback = std::env::temp_dir().join(format!("orbis-fallback-{}.sqlite", std::process::id()));
                Self::open(&fallback, orbis_types::app_support_dir()).map(|catalog| (catalog, true))
            }
        }
    }

    /// Opens (and creates) the database at `db_path`: the writer first, then a read connection.
    pub fn open(db_path: &Path, app_dir: PathBuf) -> Result<Self> {
        Self::from_writer(OrbisDb::open(db_path)?, app_dir)
    }

    /// The catalog of a writer that is already open (tests seed it first).
    pub fn from_writer(db: OrbisDb, app_dir: PathBuf) -> Result<Self> {
        let store = db.open_store(app_dir)?;
        Ok(Self { db, store })
    }

    /// The demo seed and the saved mixes: the library itself stays in the catalog, read a page at a time.
    pub fn seed(&self) -> (Vec<Track>, Vec<Mix>) {
        self.store.load_seed()
    }

    /// The saved session for these seed ids; this process's scanner and writer split tags on its extra separators.
    pub fn session(&self, seed_ids: &[String]) -> PersistedSession {
        let session = self.store.load_session(seed_ids);
        orbis_db::separators::set_extra_separators(&session.extra_separators);
        session
    }

    pub fn user_profile(&self) -> UserProfile {
        self.store.load_user_profile()
    }

    /// The keys each write that changed what the library shows moved (the writer computes the display columns with
    /// each write). The launch pass over every row (volumes mounted or gone since the last run) starts on a background
    /// thread when `launch_pass`.
    pub fn watch_display(&self, launch_pass: bool) -> Receiver<Renames> {
        let (tx, rx) = async_channel::unbounded();
        self.db.watch_display(move |moved| {
            let _ = tx.try_send(moved);
        });
        let db = self.db.clone();
        let pass = move || {
            if let Err(e) = db.refresh_display_all() {
                eprintln!("orbis: the display pass over the catalog failed: {e}");
            }
        };
        if launch_pass && let Err(e) = std::thread::Builder::new().name("orbis-display-pass".into()).spawn(pass) {
            eprintln!("orbis: the display pass could not start: {e}");
        }
        rx
    }

    pub fn window_reads(&self) -> CatalogReads {
        CatalogReads {
            album_meta: self.store.load_all_album_metadata(),
            artist_meta: self.store.load_all_artist_metadata(),
            track_meta: self.store.load_all_track_metadata(),
            classical_graph: self.store.load_classical_graph(),
            user_tags: self.store.load_user_tags(),
        }
    }

    /// The playback core on this catalog; `seed` only fills an empty one.
    pub fn start_core(&self, seed: Vec<Track>) -> Result<CoreHandle> {
        OrbisCore::start(&orbis_types::app_support_dir(), self.db.clone(), seed)
    }

    /// `core` as the app drives it. A core that serves no catalog reads (a remote one, a test fake) reads this
    /// catalog instead, through readers that cannot start answering `None`; a `remote` core owns its own Mac's
    /// database, so this Mac's writes go to this catalog too.
    pub fn attach(&self, core: CoreHandle, remote: bool) -> CoreHandle {
        if core.queries().is_some() {
            return core;
        }
        let readers = orbis_db::start_readers(&self.db, READERS).unwrap_or_else(|_| QueryHandle(async_channel::bounded(1).0));
        core.serving(crate::local_work::serve_local_work_with_db(readers, Some(self.db.clone())), remote.then(|| self.db.clone()))
    }

    /// The writer, for the crates that keep tables of their own in the catalog (`orbis-remote`'s paired devices).
    pub fn writer(&self) -> OrbisDb {
        self.db.clone()
    }
}
