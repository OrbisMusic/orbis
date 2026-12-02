//! Test fixtures: the writer, a reader and a raw connection for seeding rows, all on one database.
#![allow(clippy::unwrap_used)]

use crate::{OrbisDb, OrbisStore};
use rusqlite::Connection;
use std::path::Path;

/// Opens `dir/file` the way the app does (writer first, then the read-only store) plus a raw read-write handle.
pub(crate) fn open(dir: &Path, file: &str) -> (OrbisDb, OrbisStore, Connection) {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(file);
    let db = OrbisDb::open(&path).unwrap();
    let store = db.open_store(dir.to_path_buf()).unwrap();
    (db, store, crate::writer_ops::open_rw_connection(&path).unwrap())
}

/// The writer actor's statements on a plain read-write connection, so a test can count the changes they make.
pub(crate) struct RawWriter {
    pub(crate) conn: Connection,
    synced: Option<crate::user_state::SyncedState>,
}

impl RawWriter {
    pub(crate) fn open(path: &Path) -> Self {
        Self { conn: crate::writer_ops::open_rw_connection(path).unwrap(), synced: None }
    }
    pub(crate) fn store(&mut self, write: orbis_types::StoreWrite) -> crate::Result<bool> {
        let mut shown = crate::catalog::display::Refreshed::default();
        crate::store_ops::exec_store(&self.conn, &mut self.synced, &std::sync::atomic::AtomicU64::new(0), &write, &mut shown)
    }
    pub(crate) fn sync_display(&self, tracks: &[orbis_types::Track]) -> crate::Result<()> {
        crate::catalog::sync_display(&self.conn, tracks)
    }
}
