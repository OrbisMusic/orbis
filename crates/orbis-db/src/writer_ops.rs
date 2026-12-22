use crate::Result;
use crate::catalog::display::Refreshed;
use crate::editions::edition_label_for;
use crate::writer::IngestTrack;
use orbis_types::{Movement, TrackAnalysis, Work};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

fn now_unix_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The writer's connection: WAL, a 16 MiB page cache, no mmap (per-connection RSS), the WAL capped at 64 MiB.
pub(crate) const WRITER_PRAGMAS: &str = "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000; \
     PRAGMA cache_size = -16000; PRAGMA temp_store = MEMORY; PRAGMA journal_size_limit = 67108864;";

/// A read-write connection with the schema applied; only the writer actor (`OrbisDb::open`) holds one. `optimize` last: it analyzes new indexes.
pub(crate) fn open_rw_connection(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(WRITER_PRAGMAS)?;
    conn.execute_batch(include_str!("../sql/0001_init.sql"))?;
    crate::catalog::ensure_monotonic_rows(&conn)?;
    conn.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql"))?;
    crate::bookmarks_and_profiles::ensure_v3_schema(&conn)?;
    crate::library_query::register_functions(&conn)?;
    crate::catalog::ensure_catalog_schema(&conn)?;
    conn.execute_batch("PRAGMA optimize = 0x10002;")?;
    Ok(conn)
}

/// `execute` with the statement kept in the connection's cache: ingest runs each of these once per track.
fn run(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> rusqlite::Result<usize> {
    conn.prepare_cached(sql)?.execute(params)
}

pub(crate) fn exec_ingest_batch(conn: &mut Connection, items: &[IngestTrack], shown: &mut Refreshed) -> Result<u64> {
    let tx = conn.transaction()?;
    let mut last_seq = 0_u64;
    let mut retagged = Vec::new();
    for item in items {
        let t = &item.track;
        let new_cover = t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned());
        let prev_tags: Option<(String, String, String, String, Option<String>)> = tx
            .prepare_cached("SELECT title, album, artist, genre, cover_path FROM tracks WHERE id = ?1 AND scan_order IS NOT NULL")?
            .query_row(params![t.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .optional()?;
        // A changed track or disc number reorders the album's "#" slots, so it counts as a retag too.
        let prev_pos: Option<(Option<u16>, Option<u16>)> = tx
            .prepare_cached("SELECT track_number, disc_number FROM track_tag_facts WHERE track_id = ?1")?
            .query_row(params![t.id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        if let Some((pt, pal, par, pg, pc)) = prev_tags
            && ((pt.as_str(), pal.as_str(), par.as_str(), pg.as_str(), pc.as_deref())
                != (t.title.as_str(), t.album.as_str(), t.artist.as_str(), t.genre.as_str(), new_cover.as_deref().or(pc.as_deref()))
                || prev_pos.is_some_and(|p| p != (item.facts.track_number, item.facts.disc_number)))
        {
            retagged.push(t.id.clone());
        }
        let ck = t.cluster_key();
        let ed = edition_label_for(t);
        let wave_json = serde_json::to_string(&t.wave)?;
        run(
            &tx,
            "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('track', ?1, ?2, ?3, ?4)",
            params![t.id, t.title, format!("{} · {}", t.artist, t.album), format!("{} {} {} {} {}", t.title, t.artist, t.album, t.genre, item.label)],
        )?;
        let seq = tx.last_insert_rowid().max(0) as u64;
        // Before the track row changes: the old row says whether the file is already analysed, and a new fingerprint (changed
        // content, judged by a changed length or format: a tag edit moves the hash too) drops the old features. A placeholder wave never replaces an analysed one.
        run(
            &tx,
            "INSERT INTO track_analysis (track_id, waveform_json) VALUES (?1, ?2) ON CONFLICT(track_id) DO UPDATE SET \
               waveform_json = CASE WHEN (SELECT lufs IS NOT NULL FROM tracks WHERE id = ?1) AND NOT (?3 != '' AND ?3 != (SELECT fingerprint_blake3 FROM tracks WHERE id = ?1) AND (ABS(?4 - (SELECT duration FROM tracks WHERE id = ?1)) > 0.5 OR ?5 != (SELECT sample_rate FROM tracks WHERE id = ?1) OR ?6 != (SELECT bit_depth FROM tracks WHERE id = ?1))) \
                 THEN waveform_json ELSE excluded.waveform_json END, \
               mel_json = CASE WHEN ?3 != '' AND ?3 != (SELECT fingerprint_blake3 FROM tracks WHERE id = ?1) AND (ABS(?4 - (SELECT duration FROM tracks WHERE id = ?1)) > 0.5 OR ?5 != (SELECT sample_rate FROM tracks WHERE id = ?1) OR ?6 != (SELECT bit_depth FROM tracks WHERE id = ?1)) THEN '[]' ELSE mel_json END",
            params![t.id, wave_json, item.fingerprint_blake3, t.duration, t.sample_rate, t.bit_depth],
        )?;
        run(
            &tx,
            "INSERT INTO tracks (id, title, album, artist, genre, label, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cluster_key, edition_label, curation_state, is_online, fingerprint_blake3, audio_path, cover_path, search_seq, year, added_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,1,?16,?17,?18,?19,?20,?21) \
             ON CONFLICT(id) DO UPDATE SET \
               title = excluded.title, \
               album = excluded.album, \
               artist = excluded.artist, \
               genre = excluded.genre, \
               label = CASE WHEN excluded.label != '' THEN excluded.label ELSE tracks.label END, \
               duration = excluded.duration, \
               sample_rate = excluded.sample_rate, \
               bit_depth = excluded.bit_depth, \
               format = excluded.format, \
               is_lossy = excluded.is_lossy, \
               is_dsd = excluded.is_dsd, \
               cluster_key = excluded.cluster_key, \
               edition_label = excluded.edition_label, \
               curation_state = CASE WHEN excluded.curation_state != 'standard' THEN excluded.curation_state ELSE tracks.curation_state END, \
               is_online = 1, \
               fingerprint_blake3 = CASE WHEN excluded.fingerprint_blake3 != '' THEN excluded.fingerprint_blake3 ELSE tracks.fingerprint_blake3 END, \
               audio_path = excluded.audio_path, \
               cover_path = COALESCE(excluded.cover_path, tracks.cover_path), \
               lufs = CASE WHEN excluded.fingerprint_blake3 != '' AND excluded.fingerprint_blake3 != tracks.fingerprint_blake3 AND (ABS(excluded.duration - tracks.duration) > 0.5 OR excluded.sample_rate != tracks.sample_rate OR excluded.bit_depth != tracks.bit_depth) THEN NULL ELSE tracks.lufs END, \
               true_peak_dbtp = CASE WHEN excluded.fingerprint_blake3 != '' AND excluded.fingerprint_blake3 != tracks.fingerprint_blake3 AND (ABS(excluded.duration - tracks.duration) > 0.5 OR excluded.sample_rate != tracks.sample_rate OR excluded.bit_depth != tracks.bit_depth) THEN NULL ELSE tracks.true_peak_dbtp END, \
               lra = CASE WHEN excluded.fingerprint_blake3 != '' AND excluded.fingerprint_blake3 != tracks.fingerprint_blake3 AND (ABS(excluded.duration - tracks.duration) > 0.5 OR excluded.sample_rate != tracks.sample_rate OR excluded.bit_depth != tracks.bit_depth) THEN NULL ELSE tracks.lra END, \
               dr_score = CASE WHEN excluded.fingerprint_blake3 != '' AND excluded.fingerprint_blake3 != tracks.fingerprint_blake3 AND (ABS(excluded.duration - tracks.duration) > 0.5 OR excluded.sample_rate != tracks.sample_rate OR excluded.bit_depth != tracks.bit_depth) THEN NULL ELSE tracks.dr_score END, \
               search_seq = excluded.search_seq, \
               year = COALESCE(excluded.year, tracks.year), \
               added_at = COALESCE(tracks.added_at, excluded.added_at)",
            params![
                t.id,
                t.title,
                t.album,
                t.artist,
                t.genre,
                item.label,
                t.duration,
                t.sample_rate,
                t.bit_depth,
                t.format.to_uppercase(),
                i64::from(t.is_lossy),
                i64::from(t.is_dsd),
                ck,
                ed,
                item.curation.as_str(),
                item.fingerprint_blake3,
                t.audio_path.to_string_lossy(),
                t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                seq as i64,
                item.year,
                now_unix_secs()
            ],
        )?;
        run(
            &tx,
            "INSERT OR IGNORE INTO album_clusters (cluster_key, title, artist, preferred_edition) VALUES (?1, ?2, ?3, ?4)",
            params![ck, t.album, t.artist, ed],
        )?;
        crate::catalog::set_derived_columns(&tx, t)?;
        crate::enrich_jobs::enqueue(&tx, &ck, &t.artist, &t.genre, true)?;
        // Tags are re-read in full on every ingest: drop what the old tags said (hand-entered credits
        // keep from_tags = 0), then re-index every credit the track still has.
        // No credit rows now means no credit documents in the search index: its clear (one delete query each) is skipped.
        let had_credits: bool = tx.prepare_cached("SELECT EXISTS(SELECT 1 FROM credits WHERE track_id = ?1)")?.query_row(params![t.id], |r| r.get(0))?;
        run(&tx, "DELETE FROM credits WHERE track_id = ?1 AND from_tags = 1", params![t.id])?;
        run(&tx, "DELETE FROM movements WHERE track_id = ?1", params![t.id])?;
        let f = &item.facts;
        run(
            &tx,
            "INSERT OR REPLACE INTO track_tag_facts (track_id, mb_release, mb_recording, mb_work, isrc, barcode, label, catalog_number, total_tracks, total_discs, track_number, disc_number, album_artist) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                t.id,
                f.mb_release,
                f.mb_recording,
                f.mb_work,
                f.isrc,
                f.barcode,
                f.label,
                f.catalog_number,
                f.total_tracks,
                f.total_discs,
                f.track_number,
                f.disc_number,
                f.album_artist
            ],
        )?;
        for c in &item.credits {
            run(
                &tx,
                "INSERT INTO credits (track_id, person, role, from_tags) VALUES (?1, ?2, ?3, 1) ON CONFLICT DO NOTHING",
                params![c.track_id, c.person, c.role.as_str()],
            )?;
        }
        crate::classical_index::refresh_track(&tx, &t.id)?;
        // The newest outbox row of this track is what the caller waits for; other inserts moved `last_insert_rowid`.
        last_seq = seq;
        if had_credits {
            run(&tx, "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('credit_clear', ?1, '', '', '')", params![t.id])?;
            last_seq = tx.last_insert_rowid().max(0) as u64;
        }
        let added = run(
            &tx,
            "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) \
             SELECT 'credit', track_id, person, role, person || ' ' || role || ' ' || ?2 FROM credits WHERE track_id = ?1",
            params![t.id, t.title],
        )?;
        if added > 0 {
            last_seq = tx.last_insert_rowid().max(0) as u64;
        }
    }
    if !retagged.is_empty() {
        crate::catalog::display::refresh(&tx, &retagged, shown)?;
    }
    tx.commit()?;
    Ok(last_seq)
}

pub(crate) fn exec_save_analysis(conn: &Connection, an: &TrackAnalysis) -> Result<()> {
    let wave = serde_json::to_string(&an.waveform_256)?;
    let mel = serde_json::to_string(&an.mel_64)?;
    conn.execute(
        "UPDATE tracks SET lufs = ?1, true_peak_dbtp = ?2, lra = ?3, dr_score = ?4, bpm = ?5, musical_key = ?6 WHERE id = ?7",
        params![an.integrated_lufs, an.true_peak_dbtp, an.loudness_range_lu, an.dr_score, an.bpm, an.musical_key, an.track_id],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO track_analysis (track_id, waveform_json, mel_json) SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM tracks WHERE id = ?1)",
        params![an.track_id, wave, mel],
    )?;
    Ok(())
}

pub(crate) fn exec_save_work(conn: &mut Connection, w: &Work, movements: &[Movement]) -> Result<u64> {
    let tx = conn.transaction()?;
    tx.execute("INSERT OR REPLACE INTO works (id, title, composer, catalog_no) VALUES (?1, ?2, ?3, ?4)", params![w.id, w.title, w.composer, w.catalog_no])?;
    for mv in movements {
        tx.execute(
            "INSERT OR REPLACE INTO movements (work_id, idx, title, track_id) VALUES (?1, ?2, ?3, ?4)",
            params![mv.work_id, mv.index, mv.title, mv.track_id],
        )?;
    }
    crate::classical_index::refresh_work(&tx, &w.id)?;
    let body = format!("{} {} {}", w.title, w.composer, w.catalog_no.as_deref().unwrap_or(""));
    tx.execute(
        "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('work', ?1, ?2, ?3, ?4)",
        params![w.id, w.title, w.composer, body],
    )?;
    let seq = tx.last_insert_rowid().max(0) as u64;
    tx.commit()?;
    Ok(seq)
}

/// Relinks a moved file by fingerprint, but never steals a row whose current file still exists (a copy, not a move).
pub(crate) fn exec_relink_path(conn: &mut Connection, fp: &str, path: &Path, shown: &mut Refreshed) -> Result<bool> {
    if fp.trim().is_empty() {
        return Ok(false);
    }
    let tx = conn.transaction()?;
    let new_path = path.to_string_lossy();
    let gone: Vec<String> = {
        let mut stmt = tx.prepare("SELECT id, audio_path FROM tracks WHERE fingerprint_blake3 = ?1 AND audio_path != ?2")?;
        stmt.query_map(params![fp, new_path], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .flatten()
            .filter(|(_, old)| definitely_missing(Path::new(old)))
            .map(|(id, _)| id)
            .collect()
    };
    let mut n = 0;
    for id in &gone {
        n += tx.execute("UPDATE tracks SET audio_path = ?1, is_online = 1, missing = 0 WHERE id = ?2", params![new_path, id])?;
    }
    if !gone.is_empty() {
        crate::catalog::display::refresh(&tx, &gone, shown)?;
    }
    tx.commit()?;
    Ok(n > 0)
}

/// True only when the file's volume is mounted and the file itself is reported as not found
/// (an unmounted or empty `/Volumes/<name>` or an I/O error is never treated as a deletion).
pub(crate) fn definitely_missing(path: &Path) -> bool {
    if crate::reconcile::volume_root(path).is_some_and(|root| !crate::reconcile::volume_online(&root)) {
        return false;
    }
    std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// Drops tracks whose files were deleted (DB rows + search docs). Ids whose current `audio_path` is not
/// [`definitely_missing`] are skipped, so a relinked move or an offline volume never loses its row.
/// `force` drops them regardless (the user removed them from the library on purpose). A removed file's other row shows
/// again and the removed rows' albums deal their "#" slots again, in the same transaction (`shown`).
pub(crate) fn exec_remove_tracks(conn: &mut Connection, ids: &[String], force: bool, shown: &mut crate::catalog::display::Refreshed) -> Result<u64> {
    // One transaction per chunk: removing a whole volume never builds one huge journal. A failure keeps the chunks already removed.
    ids.chunks(REMOVE_CHUNK).try_fold(0, |n, chunk| Ok(n + remove_chunk(conn, chunk, force, shown)?))
}

/// Ids removed per transaction.
const REMOVE_CHUNK: usize = 2_000;

fn remove_chunk(conn: &mut Connection, ids: &[String], force: bool, shown: &mut crate::catalog::display::Refreshed) -> Result<u64> {
    // The file checks run before the transaction: a slow network volume never holds the writer lock.
    let confirmed: std::collections::HashMap<&str, String> = if force {
        Default::default()
    } else {
        let mut sel = conn.prepare_cached("SELECT audio_path FROM tracks WHERE id = ?1")?;
        let mut found = std::collections::HashMap::new();
        for id in ids {
            if let Some(p) = sel.query_row(params![id], |r| r.get::<_, String>(0)).optional()?.filter(|p| definitely_missing(Path::new(p))) {
                found.insert(id.as_str(), p);
            }
        }
        found
    };
    let tx = conn.transaction()?;
    let mut removed = 0_u64;
    let (mut paths, mut albums) = (Vec::new(), Vec::new());
    for id in ids {
        let row: Option<(String, Option<String>)> =
            tx.query_row("SELECT audio_path, album_key FROM tracks WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        // A row relinked since the check has another path and stays.
        let Some((path, album)) = row.filter(|(p, _)| force || confirmed.get(id.as_str()) == Some(p)) else {
            continue;
        };
        paths.push(path);
        albums.extend(album);
        // The trigram row first (it is found through the track's rowid): an orphan would stay in every 3+ letter filter.
        tx.execute("DELETE FROM tracks_fts WHERE rowid = (SELECT rowid FROM tracks WHERE id = ?1)", params![id])?;
        removed += tx.execute("DELETE FROM tracks WHERE id = ?1", params![id])? as u64;
        for table in ["credits", "movements", "track_tags", "track_analysis", "track_composers", "track_works"] {
            tx.execute(&format!("DELETE FROM {table} WHERE track_id = ?1"), params![id])?;
        }
        tx.execute(
            "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) VALUES ('credit_clear', ?1, '', '', ''), ('track_remove', ?1, '', '', '')",
            params![id],
        )?;
    }
    crate::catalog::display::refresh_after_removal(&tx, &paths, &albums, shown)?;
    shown.changed |= removed > 0;
    tx.commit()?;
    Ok(removed)
}

pub(crate) fn exec_set_volumes_online(conn: &mut Connection, volumes: &[(String, bool)], out: &mut Refreshed) -> Result<u64> {
    let mut n = 0_u64;
    for (name, online) in volumes {
        let (prefix, upper, flag) = (format!("/Volumes/{name}/"), format!("/Volumes/{name}0"), i64::from(*online));
        // One transaction per chunk: a volume with a million tracks neither holds the writer nor all its ids in memory.
        loop {
            let tx = conn.transaction()?;
            let ids: Vec<String> = tx
                .prepare_cached("SELECT id FROM tracks WHERE audio_path >= ?2 AND audio_path < ?3 AND is_online != ?1 LIMIT ?4")?
                .query_map(params![flag, prefix, upper, REMOVE_CHUNK as i64], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if ids.is_empty() {
                break;
            }
            let mut upd = tx.prepare_cached("UPDATE tracks SET is_online = ?1 WHERE id = ?2")?;
            for id in &ids {
                n += upd.execute(params![flag, id])? as u64;
            }
            drop(upd);
            crate::catalog::display::refresh(&tx, &ids, out)?;
            tx.commit()?;
        }
    }
    Ok(n)
}

/// Mirrors the outbox rows written by `exec_ingest_batch`, `exec_save_credits_batch` and `exec_save_work`.
pub(crate) fn exec_reenqueue_all_search(conn: &mut Connection) -> Result<u64> {
    // One transaction per id range: a million tracks never build one huge journal or hold the writer for seconds.
    let mut after = String::new();
    loop {
        let tx = conn.transaction()?;
        let upper: Option<String> =
            tx.query_row("SELECT MAX(id) FROM (SELECT id FROM tracks WHERE id > ?1 ORDER BY id LIMIT ?2)", params![after, REMOVE_CHUNK as i64], |r| r.get(0))?;
        let Some(upper) = upper else { break };
        tx.execute(
            "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) \
             SELECT 'track', id, title, artist || ' · ' || album, title || ' ' || artist || ' ' || album || ' ' || genre || ' ' || label \
             FROM tracks WHERE id > ?1 AND id <= ?2",
            params![after, upper],
        )?;
        tx.execute(
            "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) \
             SELECT 'credit', c.track_id, c.person, c.role, c.person || ' ' || c.role || ' ' || COALESCE(t.title, '') \
             FROM credits c LEFT JOIN tracks t ON t.id = c.track_id WHERE c.track_id > ?1 AND c.track_id <= ?2",
            params![after, upper],
        )?;
        tx.commit()?;
        after = upper;
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO search_outbox (entity_kind, entity_id, title, subtitle, body) \
         SELECT 'work', id, title, composer, title || ' ' || composer || ' ' || COALESCE(catalog_no, '') FROM works",
        [],
    )?;
    let seq: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) FROM search_outbox", [], |r| r.get(0))?;
    tx.commit()?;
    Ok(seq.max(0) as u64)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod added_at_tests {
    use super::exec_ingest_batch;
    use crate::bookmarks_and_profiles::ensure_v3_schema;
    use crate::writer::IngestTrack;
    use rusqlite::Connection;

    fn ingest(conn: &mut Connection, path: &str) {
        let track = orbis_types::Track {
            id: "t1".into(),
            title: "T".into(),
            album: "A".into(),
            artist: "R".into(),
            genre: "G".into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "flac".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: path.into(),
        };
        let item = IngestTrack {
            track,
            label: String::new(),
            fingerprint_blake3: String::new(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        };
        exec_ingest_batch(conn, &[item], &mut crate::catalog::display::Refreshed::default()).unwrap();
    }

    #[test]
    fn added_at_is_set_once_and_backfilled_from_the_file() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../sql/0001_init.sql")).unwrap();
        conn.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql")).unwrap();
        ensure_v3_schema(&conn).unwrap();
        crate::catalog::ensure_catalog_schema(&conn).unwrap();
        let added = |c: &Connection| c.query_row("SELECT added_at FROM tracks WHERE id = 't1'", [], |r| r.get::<_, Option<i64>>(0)).unwrap();

        ingest(&mut conn, "/nope.flac");
        conn.execute("UPDATE tracks SET added_at = 7", []).unwrap();
        ingest(&mut conn, "/nope.flac");
        assert_eq!(added(&conn), Some(7), "a rescan keeps the original date");

        // Upgrade path: the column did not exist, so existing rows take the file's date.
        let file = std::env::temp_dir().join(format!("orbis-added-{}.flac", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        conn.execute_batch("ALTER TABLE tracks DROP COLUMN added_at").unwrap();
        conn.execute("UPDATE tracks SET audio_path = ?1", [file.to_string_lossy()]).unwrap();
        ensure_v3_schema(&conn).unwrap();
        let _ = std::fs::remove_file(&file);
        assert!(added(&conn).is_some_and(|t| t > 1_600_000_000));
    }

    #[test]
    fn credit_clear_is_queued_only_for_a_track_that_had_credits() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../sql/0001_init.sql")).unwrap();
        conn.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql")).unwrap();
        ensure_v3_schema(&conn).unwrap();
        crate::catalog::ensure_catalog_schema(&conn).unwrap();
        let clears = |c: &Connection| c.query_row("SELECT COUNT(*) FROM search_outbox WHERE entity_kind = 'credit_clear'", [], |r| r.get::<_, i64>(0)).unwrap();

        ingest(&mut conn, "/nope.flac");
        ingest(&mut conn, "/nope.flac");
        assert_eq!(clears(&conn), 0, "no credits, nothing in the index to clear");

        conn.execute("INSERT INTO credits (track_id, person, role, from_tags) VALUES ('t1', 'P', 'composer', 1)", []).unwrap();
        ingest(&mut conn, "/nope.flac");
        assert_eq!(clears(&conn), 1, "its old credit documents are cleared before the new ones");
        let newest: i64 = conn.query_row("SELECT MAX(seq) FROM search_outbox", [], |r| r.get(0)).unwrap();
        let last = exec_ingest_batch_seq(&mut conn);
        assert!(last as i64 > newest - 10, "the returned seq is an outbox row");
    }

    fn exec_ingest_batch_seq(conn: &mut Connection) -> u64 {
        let track = orbis_types::Track {
            id: "t2".into(),
            title: "T".into(),
            album: "A".into(),
            artist: "R".into(),
            genre: "G".into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "flac".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: "/n2.flac".into(),
        };
        let item = IngestTrack {
            track,
            label: String::new(),
            fingerprint_blake3: String::new(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        };
        let seq = exec_ingest_batch(conn, &[item], &mut crate::catalog::display::Refreshed::default()).unwrap();
        let is_outbox: i64 = conn.query_row("SELECT COUNT(*) FROM search_outbox WHERE seq = ?1 AND entity_id = 't2'", [seq as i64], |r| r.get(0)).unwrap();
        assert_eq!(is_outbox, 1, "the returned seq is the track's own outbox row when it has no credits");
        seq
    }

    #[test]
    fn volumes_online_range_uses_audio_path_index() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../sql/0001_init.sql")).unwrap();
        conn.execute_batch(include_str!("../sql/0002_graph_and_outbox.sql")).unwrap();
        ensure_v3_schema(&conn).unwrap();
        crate::catalog::ensure_catalog_schema(&conn).unwrap();
        let mut stmt = conn.prepare("EXPLAIN QUERY PLAN SELECT id FROM tracks WHERE audio_path >= ?2 AND audio_path < ?3 AND is_online != ?1").unwrap();
        let plan: Vec<String> = stmt.query_map(rusqlite::params![0_i64, "/Volumes/Ext/", "/Volumes/Ext0"], |r| r.get(3)).unwrap().map(Result::unwrap).collect();
        assert!(plan.iter().any(|d| d.contains("idx_tracks_audio_path")), "{plan:?}");
        drop(stmt);

        ingest(&mut conn, "/Volumes/OrbisNoSuchVol/a.flac");
        conn.execute("UPDATE tracks SET scan_order = 1, is_online = 1, visible = 1 WHERE id = 't1'", []).unwrap();
        let mut out = crate::catalog::display::Refreshed::default();
        let n = super::exec_set_volumes_online(&mut conn, &[("OrbisNoSuchVol".into(), false)], &mut out).unwrap();
        assert_eq!(n, 1);
        let vis: i64 = conn.query_row("SELECT visible FROM tracks WHERE id = 't1'", [], |r| r.get(0)).unwrap();
        assert_eq!(vis, 0);
    }
}
