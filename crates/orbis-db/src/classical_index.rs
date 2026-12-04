//! The groups behind the Composers and Compositions pages, kept per track beside `tracks`: `track_composers` (one row per
//! composer a track is credited to) and `track_works` (the work or normalised title a track belongs to, with what the
//! recording and the text search need). Pages group these in SQL (`listing::composers`, `listing::compositions`); the
//! rules are the pages' old in-memory grouping (`orbis_types::classical_view`).
// shortcut: rows of tracks that left the catalog stay (every read joins `tracks`); a library-sized rebuild is never done on
// the write path, only the track whose title, artist, album, credits or work changed is rewritten.

use crate::Result;
use orbis_types::classical_view::{album_without_disc, catalog_norm, clean_composer_name, normalize_composition_title};
use rusqlite::{Connection, OptionalExtension, params};

/// The tables and the indexes their groupings read (idempotent).
pub(crate) const SCHEMA: &str = "\
    CREATE TABLE IF NOT EXISTS track_composers (key TEXT NOT NULL, track_id TEXT NOT NULL, name TEXT NOT NULL, PRIMARY KEY (key, track_id)) WITHOUT ROWID; \
    CREATE INDEX IF NOT EXISTS idx_track_composers_track ON track_composers(track_id); \
    CREATE TABLE IF NOT EXISTS track_works ( \
        track_id TEXT PRIMARY KEY, key TEXT NOT NULL, title TEXT NOT NULL, sort TEXT NOT NULL, composer TEXT NOT NULL, composer_lc TEXT NOT NULL, \
        catalog TEXT NOT NULL, cat_norm TEXT NOT NULL, title_norm TEXT NOT NULL, rec_key TEXT NOT NULL, mv INTEGER NOT NULL) WITHOUT ROWID; \
    CREATE INDEX IF NOT EXISTS idx_track_works_key ON track_works(key, rec_key, mv, track_id);";

/// A track with no movement plays after the ones that have one.
const NO_MOVEMENT: i64 = u32::MAX as i64;

/// Rewrites the group rows of one track from its display title, artist and album, its composer credits and its work.
pub(crate) fn refresh_track(conn: &Connection, id: &str) -> Result<()> {
    let shown = conn
        .prepare_cached(
            "SELECT COALESCE(IIF(disp_sig IS NULL, title, disp_title), ''), COALESCE(IIF(disp_sig IS NULL, artist, disp_artist), ''), \
                    COALESCE(IIF(disp_sig IS NULL, album, disp_album), '') FROM tracks WHERE id = ?1",
        )?
        .query_row([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .optional()?;
    let Some((title, artist, album)) = shown else { return Ok(()) };
    // Credits as `load_classical_graph` reads them: by name, once per spelling ignoring case.
    let mut credits: Vec<String> = Vec::new();
    let mut stmt = conn.prepare_cached("SELECT person FROM credits WHERE track_id = ?1 AND LOWER(role) = 'composer' ORDER BY person ASC")?;
    for person in stmt.query_map([id], |r| r.get::<_, String>(0))? {
        let person = person?;
        let person = person.trim();
        if !person.is_empty() && !credits.iter().any(|c| c.to_lowercase() == person.to_lowercase()) {
            credits.push(person.to_string());
        }
    }
    let work = conn
        .prepare_cached(
            "SELECT w.id, w.title, w.composer, COALESCE(w.catalog_no, ''), m.idx FROM movements m JOIN works w ON w.id = m.work_id \
             WHERE m.track_id = ?1 AND TRIM(w.title) <> '' ORDER BY m.idx ASC LIMIT 1",
        )?
        .query_row([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)))
        .optional()?;

    let names: Vec<String> = if !credits.is_empty() {
        credits.clone()
    } else if let Some(composer) = work.as_ref().and_then(|w| clean_composer_name(&w.2)) {
        vec![composer]
    } else {
        clean_composer_name(&artist).into_iter().collect()
    };
    conn.prepare_cached("DELETE FROM track_composers WHERE track_id = ?1")?.execute([id])?;
    let mut put = conn.prepare_cached("INSERT OR IGNORE INTO track_composers (key, track_id, name) VALUES (?1, ?2, ?3)")?;
    for name in &names {
        put.execute(params![name.to_lowercase(), id, name])?;
    }

    let (key, title, work_composer, catalog, rec_key, mv) = match work {
        Some((wid, wtitle, composer, catalog, idx)) => {
            let rec = format!("{}|{}", album_without_disc(&album).to_lowercase(), artist.to_lowercase());
            let mv = u32::try_from(idx).map_or(NO_MOVEMENT, i64::from);
            (format!("work:{wid}"), wtitle.trim().to_string(), composer.trim().to_string(), catalog.trim().to_string(), rec, mv)
        }
        None => {
            let title = normalize_composition_title(&title);
            (title.to_lowercase(), title, String::new(), String::new(), id.to_string(), NO_MOVEMENT)
        }
    };
    if title.is_empty() {
        conn.prepare_cached("DELETE FROM track_works WHERE track_id = ?1")?.execute([id])?;
        return Ok(());
    }
    let composer = if work_composer.is_empty() { credits.first().cloned().unwrap_or(artist) } else { work_composer };
    conn.prepare_cached("INSERT OR REPLACE INTO track_works VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?.execute(params![
        id,
        key,
        title,
        title.to_lowercase(),
        composer,
        composer.to_lowercase(),
        catalog,
        catalog_norm(&catalog),
        catalog_norm(&title),
        rec_key,
        mv
    ])?;
    Ok(())
}

/// Rewrites the rows of every track of `work_id` (its title, composer or catalogue number changed).
pub(crate) fn refresh_work(conn: &Connection, work_id: &str) -> Result<()> {
    let ids: Vec<String> =
        conn.prepare_cached("SELECT track_id FROM movements WHERE work_id = ?1")?.query_map([work_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    ids.iter().try_for_each(|id| refresh_track(conn, id))
}

/// A catalog written before these tables existed fills them once, a batch of tracks per transaction.
pub(crate) fn fill_if_empty(conn: &Connection, batch: usize) -> Result<()> {
    let empty: bool = conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM track_works) AND EXISTS (SELECT 1 FROM tracks)", [], |r| r.get(0))?;
    if !empty {
        return Ok(());
    }
    let mut last = 0_i64;
    loop {
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        let ids: Vec<(i64, String)> = tx
            .prepare_cached("SELECT rowid, id FROM tracks WHERE rowid > ?1 ORDER BY rowid LIMIT ?2")?
            .query_map(params![last, batch.max(1) as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let Some(&(end, _)) = ids.last() else { break };
        ids.iter().try_for_each(|(_, id)| refresh_track(&tx, id))?;
        tx.commit()?;
        last = end;
    }
    Ok(())
}
