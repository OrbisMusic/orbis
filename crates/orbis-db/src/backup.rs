//! Online SQLite backup (`VACUUM INTO`) and safe live restore (`rusqlite::backup::Backup`) through the writer actor.

use crate::user_state::SyncedState;
use crate::writer::WriteOp;
use crate::{OrbisDb, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

pub(crate) enum BackupOp {
    Vacuum(PathBuf),
    Restore(PathBuf),
}

impl OrbisDb {
    /// Writes a consistent standalone SQLite snapshot of the database to `dest` without blocking readers.
    pub fn backup_to(&self, dest: PathBuf) -> Result<()> {
        self.send_op(|tx| WriteOp::Backup(BackupOp::Vacuum(dest), tx))
    }

    /// Replaces the live database contents from the SQLite snapshot at `src` on the writer actor.
    pub fn restore_from(&self, src: PathBuf) -> Result<()> {
        self.send_op(|tx| WriteOp::Backup(BackupOp::Restore(src), tx))
    }
}

/// True when a restore replaced the database.
pub(super) fn exec_op(conn: &mut Connection, op: BackupOp, synced: &mut Option<SyncedState>, generation: &AtomicU64, r: Sender<Result<()>>) -> bool {
    let is_restore = matches!(op, BackupOp::Restore(_));
    let res = match op {
        BackupOp::Vacuum(dest) => exec_vacuum_into(conn, &dest),
        BackupOp::Restore(src) => {
            let res = exec_restore_from(conn, &src);
            if res.is_ok() {
                *synced = None;
                generation.fetch_add(1, Ordering::Release);
            }
            res
        }
    };
    let restored = is_restore && res.is_ok();
    let _ = r.send(res);
    restored
}

pub(super) fn exec_vacuum_into(conn: &Connection, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(dest);
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
    Ok(())
}

pub(super) fn exec_restore_from(conn: &mut Connection, src_path: &Path) -> Result<()> {
    let src = crate::readers::open_read_only(src_path)?;
    // A corrupt snapshot would overwrite the live catalog page by page: refuse it first.
    let verdict: String = src.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if verdict != "ok" {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some(format!("backup failed quick_check: {verdict}")),
        )
        .into());
    }
    {
        let backup = rusqlite::backup::Backup::new(&src, conn)?;
        backup.run_to_completion(256, Duration::from_millis(5), None)?;
    }
    crate::catalog::ensure_catalog_schema(conn)?;
    let mut out = crate::catalog::display::Refreshed::default();
    let mut at = 0;
    while let Some(next) = crate::catalog::display::refresh_after(conn, at, &mut out)? {
        at = next;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use orbis_types::{StoreWrite, Track};

    fn track(id: &str, title: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "A".into(),
            artist: "Ar".into(),
            genre: "Rock".into(),
            duration: 120.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/m/{id}.flac").into(),
        }
    }

    #[test]
    fn vacuum_backup_and_live_restore_roundtrip() {
        let dir = std::env::temp_dir().join(format!("orbis-db-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, store, ..) = crate::testing::open(&dir, "orbis.sqlite");
        db.store(StoreWrite::UserTracks(vec![track("t1", "Original")])).unwrap();
        assert_eq!(store.library_facets().unwrap().total, 1);

        let snap = dir.join("snap.sqlite");
        db.backup_to(snap.clone()).unwrap();

        db.store(StoreWrite::UserTracks(vec![track("t2", "Extra")])).unwrap();
        assert_eq!(store.library_facets().unwrap().total, 2);

        let epoch = db.restore_epoch();
        db.restore_from(snap).unwrap();
        assert_eq!(store.library_facets().unwrap().total, 1);
        assert_eq!(db.tracks(&["t1".into()]).unwrap()[0].title, "Original");
        // A saver started before the restore holds the old queue: its save is dropped.
        db.save_queue_slot(7, epoch).unwrap();
        assert_eq!(db.load_queue().unwrap().map(|(_, slot)| slot), None);
        assert_eq!(db.restore_epoch(), epoch + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_refuses_a_corrupt_snapshot_and_keeps_the_live_catalog() {
        let dir = std::env::temp_dir().join(format!("orbis-db-backup-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, store, ..) = crate::testing::open(&dir, "orbis.sqlite");
        db.store(StoreWrite::UserTracks(vec![track("t1", "Original")])).unwrap();
        let snap = dir.join("snap.sqlite");
        db.backup_to(snap.clone()).unwrap();
        let mut bytes = std::fs::read(&snap).unwrap();
        let mid = bytes.len() / 2;
        bytes[4096..mid.max(8192)].fill(0xAB);
        std::fs::write(&snap, bytes).unwrap();
        assert!(db.restore_from(snap).is_err());
        assert_eq!(store.library_facets().unwrap().total, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
