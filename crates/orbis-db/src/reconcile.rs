//! The background check that hides catalog rows whose files are gone (`missing = 1`) instead of deleting them, and
//! shows them again when the file is back. Startup no longer stats every file; this pass does, off the UI and core
//! threads, a batch of rows at a time.

use crate::writer_ops::definitely_missing;
use crate::{OrbisDb, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

/// Rows read (and stat'ed) per batch.
const RECONCILE_BATCH: i64 = 2_000;

/// `/Volumes/<name>` for a path on another volume.
pub(crate) fn volume_root(path: &Path) -> Option<PathBuf> {
    let mut comps = path.components();
    match (comps.next(), comps.next(), comps.next()) {
        (Some(Component::RootDir), Some(Component::Normal(v)), Some(Component::Normal(name))) if v == "Volumes" => Some(Path::new("/Volumes").join(name)),
        _ => None,
    }
}

/// Whether a `/Volumes/<name>` root is mounted: an empty or unreadable mount point reads as offline.
pub(crate) fn volume_online(root: &Path) -> bool {
    std::fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_some())
}

/// `Some(true)` only when the file is reported not found on a volume that is up, `Some(false)` when it is there, and
/// `None` (leave the flag alone) for any other error, a volume that is offline or a relative path.
fn file_missing(path: &Path, volumes: &mut HashMap<PathBuf, bool>) -> Option<bool> {
    if !path.is_absolute() {
        return None;
    }
    if let Some(root) = volume_root(path)
        && !*volumes.entry(root).or_insert_with_key(|r| volume_online(r))
    {
        return None;
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => Some(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(true),
        Err(_) => None,
    }
}

/// Sets `missing` on the rows whose flag changed and recomputes their display columns (visibility, twin rows, album
/// order) in the same transaction. Never deletes a row. Returns how many rows changed.
pub(crate) fn exec_mark_missing(conn: &mut Connection, flags: &[(String, bool)], shown: &mut crate::catalog::display::Refreshed) -> Result<u64> {
    // The file checks run before the transaction: a slow network volume never holds the writer lock.
    let mut confirmed: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    {
        let mut sel = conn.prepare_cached("SELECT audio_path FROM tracks WHERE id = ?1")?;
        for (id, _) in flags.iter().filter(|(_, gone)| *gone) {
            if let Some(p) = sel.query_row([id], |r| r.get::<_, String>(0)).optional()?.filter(|p| definitely_missing(Path::new(p))) {
                confirmed.insert(id.as_str(), p);
            }
        }
    }
    let tx = conn.transaction()?;
    let mut n = 0_u64;
    let mut changed_ids = Vec::new();
    {
        let mut path = tx.prepare_cached("SELECT audio_path FROM tracks WHERE id = ?1")?;
        let mut stmt = tx.prepare_cached("UPDATE tracks SET missing = ?2 WHERE id = ?1 AND missing != ?2")?;
        for (id, gone) in flags {
            // Compared again here, after any relink queued before it, so a file moved meanwhile is not hidden.
            if *gone && path.query_row([id], |r| r.get::<_, String>(0)).optional()?.as_ref() != confirmed.get(id.as_str()) {
                continue;
            }
            let hits = stmt.execute(params![id, i64::from(*gone)])?;
            if hits > 0 {
                n += hits as u64;
                changed_ids.push(id.clone());
            }
        }
    }
    if !changed_ids.is_empty() {
        crate::catalog::display::refresh(&tx, &changed_ids, shown)?;
    }
    tx.commit()?;
    Ok(n)
}

/// One pass over the catalog in `rowid` order, `RECONCILE_BATCH` rows at a time, at the scan's CPU share: stats each
/// file and sends the changed flags to the writer. The ids of files that came back go to `returned`, a batch at a time,
/// after their rows were flagged. Run it on a background thread; returns how many rows changed.
pub fn reconcile_missing(db: &OrbisDb, returned: &mut dyn FnMut(Vec<String>)) -> Result<u64> {
    let mut volumes = HashMap::new();
    let (mut last, mut changed) = (0_i64, 0_u64);
    loop {
        let started = Instant::now();
        let rows: Vec<(i64, String, String, bool)> = db.with_reader(|c| {
            let mut stmt = c.prepare_cached("SELECT rowid, id, audio_path, missing FROM tracks WHERE rowid > ?1 ORDER BY rowid LIMIT ?2")?;
            let rows = stmt.query_map(params![last, RECONCILE_BATCH], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        let Some(&(end, ..)) = rows.last() else { break };
        last = end;
        let flags: Vec<(String, bool)> = rows
            .into_iter()
            .filter_map(|(_, id, path, was)| file_missing(Path::new(&path), &mut volumes).filter(|now| *now != was).map(|now| (id, now)))
            .collect();
        let back: Vec<String> = flags.iter().filter(|(_, gone)| !gone).map(|(id, _)| id.clone()).collect();
        if !flags.is_empty() {
            changed += db.mark_missing(flags)?;
        }
        if !back.is_empty() {
            returned(back);
        }
        std::thread::sleep(crate::scanner::throttle(started.elapsed()));
    }
    Ok(changed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
