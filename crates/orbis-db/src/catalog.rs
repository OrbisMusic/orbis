use crate::editions::edition_label_for;
use anyhow::Result;
use orbis_types::Track;
use orbis_types::catalog_keys::{artist_key, resolve_track_genre, sort_key};
use rusqlite::{Connection, params};

const COLUMNS: [(&str, &str); 19] = [
    ("scan_order", "INTEGER"),
    ("title_sort", "TEXT"),
    ("artist_sort", "TEXT"),
    ("album_sort", "TEXT"),
    ("artist_key", "TEXT"),
    ("genre_resolved", "TEXT"),
    ("has_album", "INTEGER"),
    // Display mirror (`sync_display`): what the UI shows after the online overlay, its "#" order and visibility.
    ("disp_title", "TEXT"),
    ("disp_album", "TEXT"),
    ("disp_artist", "TEXT"),
    ("disp_cover", "TEXT"),
    ("disp_sig", "INTEGER"),
    ("album_key", "TEXT"),
    ("genre_sort", "TEXT"),
    ("lib_order", "INTEGER"),
    ("visible", "INTEGER NOT NULL DEFAULT 0"),
    ("rating", "INTEGER NOT NULL DEFAULT 0"),
    ("play_count", "INTEGER NOT NULL DEFAULT 0"),
    ("is_hires", "INTEGER NOT NULL DEFAULT 0"),
];

/// Idempotently adds the catalog columns and sort/filter indexes to `tracks`; `scan_order` NULL means "not in the user catalog".
pub(crate) fn ensure_catalog_schema(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(tracks)")?;
    let have: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(1))?.flatten().collect();
    for (name, ty) in COLUMNS {
        if !have.iter().any(|c| c == name) {
            conn.execute(&format!("ALTER TABLE tracks ADD COLUMN {name} {ty}"), [])?;
        }
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_tracks_scan_order ON tracks(scan_order); \
         CREATE INDEX IF NOT EXISTS idx_tracks_artist_sort ON tracks(artist_sort, album_sort, title_sort); \
         CREATE INDEX IF NOT EXISTS idx_tracks_title_sort ON tracks(title_sort); \
         CREATE INDEX IF NOT EXISTS idx_tracks_album_sort ON tracks(album_sort, title_sort); \
         CREATE INDEX IF NOT EXISTS idx_tracks_artist_key ON tracks(artist_key); \
         CREATE INDEX IF NOT EXISTS idx_tracks_genre_resolved ON tracks(genre_resolved); \
         CREATE INDEX IF NOT EXISTS idx_tracks_lib_order ON tracks(visible, lib_order); \
         CREATE INDEX IF NOT EXISTS idx_tracks_album_key ON tracks(album_key); \
         CREATE INDEX IF NOT EXISTS idx_tracks_rating ON tracks(rating); \
         CREATE INDEX IF NOT EXISTS idx_tracks_play_count ON tracks(play_count); \
         CREATE INDEX IF NOT EXISTS idx_tracks_duration ON tracks(duration); \
         CREATE INDEX IF NOT EXISTS idx_tracks_genre_sort ON tracks(genre_sort, title_sort);",
    )?;
    conn.execute_batch(crate::user_state::SCHEMA)?;
    // Column search prefilter: trigrams of the displayed title/artist/album, keyed by tracks.rowid (kept by sync_display).
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(disp_title, disp_artist, disp_album, \
           content='', contentless_delete=1, tokenize='trigram');",
    )?;
    // The play queue (see `queue_store`): positions are dense `0..len`; `queue_meta` holds `rev` and `undo_slot`.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS queue_items(pos INTEGER PRIMARY KEY, track_id TEXT NOT NULL); \
         CREATE TABLE IF NOT EXISTS queue_base(pos INTEGER PRIMARY KEY, track_id TEXT NOT NULL); \
         CREATE TABLE IF NOT EXISTS queue_undo_items(pos INTEGER PRIMARY KEY, track_id TEXT NOT NULL); \
         CREATE TABLE IF NOT EXISTS queue_undo_base(pos INTEGER PRIMARY KEY, track_id TEXT NOT NULL); \
         CREATE TABLE IF NOT EXISTS queue_meta(key TEXT PRIMARY KEY, val INTEGER NOT NULL);",
    )?;
    Ok(())
}

/// Inserts or updates the catalog fields of one track; `scan_order` (its `user_tracks` rowid) places it in the "newest first" order.
/// Analysis, fingerprint, curation, label, year and added_at stay as the core wrote them; `audio_path` is set on insert only.
pub(crate) fn upsert_catalog_track(tx: &Connection, t: &Track, scan_order: Option<i64>) -> Result<()> {
    tx.prepare_cached(
        "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cluster_key, edition_label, audio_path, cover_path, waveform_json) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16) \
         ON CONFLICT(id) DO UPDATE SET \
           title = excluded.title, album = excluded.album, artist = excluded.artist, genre = excluded.genre, \
           duration = excluded.duration, sample_rate = excluded.sample_rate, bit_depth = excluded.bit_depth, \
           format = excluded.format, is_lossy = excluded.is_lossy, is_dsd = excluded.is_dsd, \
           cluster_key = excluded.cluster_key, edition_label = excluded.edition_label, \
           cover_path = COALESCE(excluded.cover_path, tracks.cover_path), \
           waveform_json = CASE WHEN tracks.lufs IS NOT NULL THEN tracks.waveform_json ELSE excluded.waveform_json END",
    )?
    .execute(params![
        t.id, t.title, t.album, t.artist, t.genre, t.duration, t.sample_rate, t.bit_depth, t.format.to_uppercase(),
        i64::from(t.is_lossy), i64::from(t.is_dsd), t.cluster_key(), edition_label_for(t), t.audio_path.to_string_lossy(),
        t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned()), serde_json::to_string(&t.wave)?
    ])?;
    set_derived_columns(tx, t)?;
    if let Some(order) = scan_order {
        tx.prepare_cached("UPDATE tracks SET scan_order = ?2 WHERE id = ?1")?.execute(params![t.id, order])?;
    }
    Ok(())
}

/// Sort keys and grouping values from raw tags, until `sync_display` mirrors the row: from then on only the displayed
/// (overlaid) values drive them, so an ingest of the raw tags must not overwrite them.
pub(crate) fn set_derived_columns(tx: &Connection, t: &Track) -> Result<()> {
    tx.prepare_cached(
        "UPDATE tracks SET title_sort = ?2, artist_sort = ?3, album_sort = ?4, artist_key = ?5, genre_resolved = ?6, has_album = ?7 \
         WHERE id = ?1 AND disp_sig IS NULL",
    )?
    .execute(params![
        t.id, sort_key(&t.title), sort_key(&t.artist), sort_key(&t.album), artist_key(&t.artist),
        resolve_track_genre(t), i64::from(t.has_album())
    ])?;
    Ok(())
}

/// How far the catalog has caught up with `user_tracks` when it lags (first upgrade, rows an older build wrote, a run
/// cut short): the highest rowid already handled. `catalog_synced_rowid` also counts unparsable payloads, so a bad
/// newest row cannot keep the catalog lagging forever.
pub(crate) fn catalog_lag(conn: &Connection) -> Result<Option<i64>> {
    let (payload_max, synced): (i64, i64) = conn.query_row(
        "SELECT (SELECT COALESCE(MAX(rowid), 0) FROM user_tracks), \
                MAX((SELECT COALESCE(MAX(scan_order), 0) FROM tracks), \
                    COALESCE((SELECT CAST(val AS INTEGER) FROM kv_state WHERE key = 'catalog_synced_rowid'), 0))",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok((payload_max > synced).then_some(synced))
}

/// Rows per migration transaction: short write locks, so UI saves and core writes keep going while it runs.
const MIGRATION_BATCH: i64 = 5_000;

/// Copies `user_tracks` payloads newer than the catalog into `tracks` in short batches; `user_tracks` is only read.
/// `scan_order = rowid` keeps the old "newest first" order; unparsable payloads are skipped. Each batch commits on its
/// own, so a run cut short resumes where it stopped.
pub(crate) fn migrate_catalog(conn: &Connection) -> Result<()> {
    while catalog_lag(conn)?.is_some() {
        // IMMEDIATE takes the write lock up front, so a concurrent write cannot fail the read-then-write upgrade.
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        // Re-read under the lock: a save may have synced in between.
        let Some(from) = catalog_lag(&tx)? else { break };
        let mut last = from;
        {
            let mut stmt = tx.prepare_cached("SELECT rowid, payload FROM user_tracks WHERE rowid > ?1 ORDER BY rowid LIMIT ?2")?;
            let mut rows = stmt.query(params![from, MIGRATION_BATCH])?;
            while let Some(row) = rows.next()? {
                let (rowid, payload): (i64, String) = (row.get(0)?, row.get(1)?);
                last = rowid;
                let Ok(t) = serde_json::from_str::<Track>(&payload) else { continue };
                upsert_catalog_track(&tx, &t, Some(rowid))?;
            }
        }
        tx.execute("INSERT OR REPLACE INTO kv_state (key, val) VALUES ('catalog_synced_rowid', ?1)", params![last.to_string()])?;
        tx.commit()?;
    }
    Ok(())
}

/// Rows written per transaction: short write locks, so session saves and core writes are never held up for long.
const SYNC_BATCH: usize = 5_000;

/// Mirrors the library exactly as the UI shows it (after the online overlay), in display order: display values,
/// their sort/group keys, `lib_order` = position, `visible` = shown. Rows the UI does not show (offline volume,
/// missing file) become invisible. Unchanged rows are skipped, so a repeat call writes nothing.
pub(crate) fn sync_display(conn: &Connection, tracks: &[Track]) -> Result<()> {
    sync_display_batched(conn, tracks, SYNC_BATCH)
}

enum DisplayOp<'a> {
    Show { t: &'a Track, pos: i64, sig: i64, text_changed: bool },
    Hide(String),
}

pub(crate) fn sync_display_batched(conn: &Connection, tracks: &[Track], batch: usize) -> Result<()> {
    // Plan without a lock: what the table holds now, and what has to change.
    let mut current: std::collections::HashMap<String, (Option<i64>, Option<i64>, i64)> = conn
        .prepare("SELECT id, disp_sig, lib_order, visible FROM tracks")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let mut ops = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let Some((sig, order, visible)) = current.remove(&t.id) else { continue };
        let new_sig = display_sig(t, t.cover_path.as_ref().map(|p| p.to_string_lossy()).as_deref());
        if sig != Some(new_sig) || order != Some(i as i64) || visible != 1 {
            ops.push(DisplayOp::Show { t, pos: i as i64, sig: new_sig, text_changed: sig != Some(new_sig) });
        }
    }
    // Whatever is left was not shown by the UI.
    ops.extend(current.into_iter().filter(|(_, (_, _, visible))| *visible == 1).map(|(id, _)| DisplayOp::Hide(id)));
    fill_fts_if_empty(conn, batch)?;
    for chunk in ops.chunks(batch.max(1)) {
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        {
            let mut update = tx.prepare_cached(
                "UPDATE tracks SET disp_title = ?2, disp_album = ?3, disp_artist = ?4, disp_cover = ?5, disp_sig = ?6, \
                   title_sort = ?7, artist_sort = ?8, album_sort = ?9, artist_key = ?10, genre_resolved = ?11, genre_sort = ?12, \
                   album_key = ?13, has_album = ?14, is_hires = ?15, lib_order = ?16, visible = 1, \
                   rating = COALESCE((SELECT value FROM ratings WHERE key = 't:' || ?1), 0), \
                   play_count = COALESCE((SELECT n FROM play_counts WHERE track_id = ?1), 0) WHERE id = ?1",
            )?;
            let mut fts_del = tx.prepare_cached("DELETE FROM tracks_fts WHERE rowid = (SELECT rowid FROM tracks WHERE id = ?1)")?;
            let mut fts_add = tx.prepare_cached(
                "INSERT INTO tracks_fts (rowid, disp_title, disp_artist, disp_album) SELECT rowid, ?2, ?3, ?4 FROM tracks WHERE id = ?1",
            )?;
            let mut hide = tx.prepare_cached("UPDATE tracks SET visible = 0 WHERE id = ?1")?;
            for op in chunk {
                match op {
                    DisplayOp::Show { t, pos, sig, text_changed } => {
                        let cover = t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned());
                        let genre = resolve_track_genre(t);
                        update.execute(params![
                            t.id, t.title, t.album, t.artist, cover, sig, sort_key(&t.title), sort_key(&t.artist), sort_key(&t.album),
                            artist_key(&t.artist), genre, sort_key(&genre), t.cluster_key(), i64::from(t.has_album()),
                            i64::from(t.sample_rate > 48_000 || t.bit_depth >= 24 || t.is_dsd), pos
                        ])?;
                        if *text_changed {
                            fts_del.execute([&t.id])?;
                            fts_add.execute(params![t.id, t.title, t.artist, t.album])?;
                        }
                    }
                    DisplayOp::Hide(id) => {
                        hide.execute([id])?;
                    }
                }
            }
        }
        tx.commit()?;
    }
    Ok(())
}

/// The first sync after the index exists fills it from rows already mirrored, a batch at a time.
fn fill_fts_if_empty(conn: &Connection, batch: usize) -> Result<()> {
    let empty: bool = conn.query_row("SELECT NOT EXISTS (SELECT 1 FROM tracks_fts)", [], |r| r.get(0))?;
    if !empty {
        return Ok(());
    }
    let mut last = 0_i64;
    loop {
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        let ids: Vec<i64> = tx
            .prepare_cached("SELECT rowid FROM tracks WHERE disp_sig IS NOT NULL AND rowid > ?1 ORDER BY rowid LIMIT ?2")?
            .query_map(params![last, batch.max(1) as i64], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let Some(&end) = ids.last() else { break };
        tx.execute(
            "INSERT INTO tracks_fts (rowid, disp_title, disp_artist, disp_album) \
             SELECT rowid, disp_title, disp_artist, disp_album FROM tracks WHERE disp_sig IS NOT NULL AND rowid > ?1 AND rowid <= ?2",
            params![last, end],
        )?;
        tx.commit()?;
        last = end;
    }
    Ok(())
}

/// A stable fingerprint of every input the display columns are computed from.
fn display_sig(t: &Track, cover: Option<&str>) -> i64 {
    let joined = format!(
        "{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}",
        t.title, t.album, t.artist, t.genre, cover.unwrap_or(""), t.sample_rate, t.bit_depth, t.is_dsd
    );
    crate::fnv1a(joined.as_bytes()) as i64
}

#[cfg(test)]
mod tests {
    use crate::OrbisStore;
    use rusqlite::Connection;

    #[test]
    fn catalog_schema_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("orbis-catalog-schema-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("db.sqlite");
        OrbisStore::open(&db, dir.clone()).unwrap();
        OrbisStore::open(&db, dir.clone()).unwrap();
        let conn = Connection::open(&db).unwrap();
        let names = |sql: &str| -> Vec<String> {
            conn.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect()
        };
        let cols = names("SELECT name FROM pragma_table_info('tracks')");
        for c in ["scan_order", "title_sort", "artist_sort", "album_sort", "artist_key", "genre_resolved", "has_album"] {
            assert!(cols.iter().any(|x| x == c), "missing column {c}");
        }
        let idx = names("SELECT name FROM pragma_index_list('tracks')");
        for i in ["scan_order", "artist_sort", "title_sort", "album_sort", "artist_key", "genre_resolved"] {
            assert!(idx.iter().any(|x| *x == format!("idx_tracks_{i}")), "missing index {i}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn track(id: &str, artist: &str, genre: &str) -> orbis_types::Track {
        orbis_types::Track {
            id: id.into(), title: "T".into(), album: "A".into(), artist: artist.into(), genre: genre.into(), duration: 1.0,
            sample_rate: 44_100, bit_depth: 16, format: "flac".into(), is_lossy: false, is_dsd: false, wave: Vec::new(),
            cover_path: None, audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn store(tag: &str) -> (OrbisStore, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orbis-catalog-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (OrbisStore::open(&dir.join("db.sqlite"), dir.clone()).unwrap(), dir)
    }

    fn scan_order(db: &std::path::Path, id: &str) -> Option<i64> {
        Connection::open(db).unwrap().query_row("SELECT scan_order FROM tracks WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn save_fills_derived_columns() {
        let (s, dir) = store("derived");
        let t = track("a", " Miles Davis ", "Lossless");
        s.save_user_tracks(std::slice::from_ref(&t)).unwrap();
        let (key, genre): (String, String) = Connection::open(dir.join("db.sqlite")).unwrap()
            .query_row("SELECT artist_key, genre_resolved FROM tracks WHERE id = 'a'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(key, "miles davis");
        assert_eq!(genre, orbis_types::catalog_keys::resolve_track_genre(&t));
        assert_eq!(scan_order(&dir.join("db.sqlite"), "a"), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resave_moves_track_to_top() {
        let (s, dir) = store("resave");
        let (a, b) = (track("a", "X", "Jazz"), track("b", "Y", "Jazz"));
        s.save_user_tracks(std::slice::from_ref(&a)).unwrap();
        s.save_user_tracks(std::slice::from_ref(&b)).unwrap();
        s.save_user_tracks(std::slice::from_ref(&a)).unwrap();
        let db = dir.join("db.sqlite");
        assert!(scan_order(&db, "a") > scan_order(&db, "b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_does_not_join_catalog() {
        let (_s, dir) = store("ingest");
        let mut conn = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
        let item = crate::writer::IngestTrack {
            track: track("new", "Z", "Rock"), label: String::new(), fingerprint_blake3: String::new(),
            curation: Default::default(), credits: Vec::new(), year: None, facts: Default::default(),
        };
        crate::writer_ops::exec_ingest_batch(&mut conn, &[item]).unwrap();
        assert_eq!(scan_order(&dir.join("db.sqlite"), "new"), None);
        let artist_key: Option<String> = conn.query_row("SELECT artist_key FROM tracks WHERE id = 'new'", [], |r| r.get(0)).unwrap();
        assert_eq!(artist_key.as_deref(), Some("z"), "ingest fills the derived columns");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn legacy_db(tag: &str, payloads: &[String]) -> (Connection, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orbis-catalog-migr-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
        for (i, p) in payloads.iter().enumerate() {
            conn.execute("INSERT INTO user_tracks (id, payload) VALUES (?1, ?2)", rusqlite::params![format!("row{i}"), p]).unwrap();
        }
        (conn, dir)
    }

    fn payload(id: &str) -> String { serde_json::to_string(&track(id, "X", "Jazz")).unwrap() }

    #[test]
    fn migration_copies_payloads_in_order() {
        let (conn, dir) = legacy_db("order", &[payload("a"), payload("b"), payload("c")]);
        super::migrate_catalog(&conn).unwrap();
        let rows = |conn: &Connection| -> Vec<(String, i64)> {
            conn.prepare("SELECT t.id, t.scan_order FROM tracks t ORDER BY t.id").unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
        };
        let rowids: Vec<(String, i64)> = conn.prepare("SELECT json_extract(payload, '$.id'), rowid FROM user_tracks ORDER BY 1").unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect();
        let first = rows(&conn);
        assert_eq!(first, rowids);
        conn.execute("UPDATE tracks SET scan_order = 99 WHERE id = 'a'", []).unwrap();
        super::migrate_catalog(&conn).unwrap();
        assert_eq!(rows(&conn)[0], ("a".into(), 99), "a rerun does nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migration_keeps_relocated_path() {
        let mut t = track("a", "X", "Jazz");
        t.audio_path = "/old/a.flac".into();
        let (conn, dir) = legacy_db("reloc", &[serde_json::to_string(&t).unwrap()]);
        let mut moved = t.clone();
        moved.audio_path = "/new/a.flac".into();
        super::upsert_catalog_track(&conn, &moved, None).unwrap();
        super::migrate_catalog(&conn).unwrap();
        let path: String = conn.query_row("SELECT audio_path FROM tracks WHERE id = 'a'", [], |r| r.get(0)).unwrap();
        assert_eq!(path, "/new/a.flac");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migration_skips_bad_payload() {
        let (conn, dir) = legacy_db("bad", &["{".to_string(), payload("b")]);
        super::migrate_catalog(&conn).unwrap();
        let bad: String = conn.query_row("SELECT payload FROM user_tracks WHERE id = 'row0'", [], |r| r.get(0)).unwrap();
        assert_eq!(bad, "{");
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_sets_scan_order_to_payload_rowid() {
        let (s, dir) = store("rowid");
        let (a, b) = (track("a", "X", "Jazz"), track("b", "Y", "Jazz"));
        s.save_user_tracks(&[a.clone(), b]).unwrap();
        s.save_user_tracks(std::slice::from_ref(&a)).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        let mismatched: i64 = conn
            .query_row("SELECT COUNT(*) FROM user_tracks u JOIN tracks t ON t.id = u.id WHERE t.scan_order IS NOT u.rowid", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mismatched, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downgrade_rows_join_catalog_on_reopen() {
        let (s, dir) = store("downgrade");
        s.save_user_tracks(&[track("a", "X", "Jazz"), track("b", "Y", "Jazz")]).unwrap();
        drop(s);
        let db = dir.join("db.sqlite");
        // An older build writes only payloads: one new track and a re-save of "a".
        let conn = Connection::open(&db).unwrap();
        conn.execute("INSERT OR REPLACE INTO user_tracks (id, payload) VALUES ('c', ?1)", [payload("c")]).unwrap();
        conn.execute("INSERT OR REPLACE INTO user_tracks (id, payload) VALUES ('a', ?1)", [payload("a")]).unwrap();
        drop(conn);
        let s = OrbisStore::open(&db, dir.clone()).unwrap();
        s.migrate_catalog().unwrap();
        let order: Vec<String> = Connection::open(&db).unwrap()
            .prepare("SELECT id FROM tracks WHERE scan_order IS NOT NULL ORDER BY scan_order DESC").unwrap()
            .query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(order, ["a", "c", "b"]);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_newest_payload_does_not_keep_catalog_lagging() {
        let (s, dir) = store("bad-newest");
        s.save_user_tracks(&[track("a", "X", "Jazz")]).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        conn.execute("INSERT INTO user_tracks (id, payload) VALUES ('bad', '{')", []).unwrap();
        assert!(super::catalog_lag(&conn).unwrap().is_some());
        s.migrate_catalog().unwrap();
        assert_eq!(super::catalog_lag(&conn).unwrap(), None, "the skipped row still counts as handled");
        // A save after that orders normally again.
        s.save_user_tracks(&[track("b", "Y", "Jazz")]).unwrap();
        let first: String = conn.query_row("SELECT id FROM tracks ORDER BY scan_order DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        assert_eq!(first, "b");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_while_lagging_leaves_order_to_the_migration() {
        let (s, dir) = store("save-lagging");
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        conn.execute("INSERT INTO user_tracks (id, payload) VALUES ('late', ?1)", [payload("late")]).unwrap();
        s.save_user_tracks(&[track("new", "Y", "Jazz")]).unwrap();
        let order = |c: &Connection| -> Option<i64> { c.query_row("SELECT scan_order FROM tracks WHERE id = 'new'", [], |r| r.get(0)).unwrap() };
        assert_eq!(order(&conn), None, "a save must not mark 'late' as migrated");
        s.migrate_catalog().unwrap();
        let ids: Vec<String> = conn.prepare("SELECT id FROM tracks WHERE scan_order IS NOT NULL ORDER BY scan_order DESC").unwrap()
            .query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(ids, ["new", "late"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn display_row(conn: &Connection, id: &str) -> (Option<String>, Option<String>, Option<i64>, i64) {
        conn.query_row("SELECT disp_title, title_sort, lib_order, visible FROM tracks WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .unwrap()
    }

    #[test]
    fn sync_display_mirrors_order_and_visibility() {
        let (s, dir) = store("display");
        let (a, b, c) = (track("a", "X", "Jazz"), track("b", "Y", "Jazz"), track("c", "Z", "Jazz"));
        s.save_user_tracks(&[a.clone(), b, c.clone()]).unwrap();
        let shown_c = orbis_types::Track { title: "Zed Overlay".into(), ..c };
        s.sync_display(&[shown_c, a]).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        assert_eq!(display_row(&conn, "c"), (Some("Zed Overlay".into()), Some("zed overlay".into()), Some(0), 1));
        assert_eq!(display_row(&conn, "a").2, Some(1));
        assert_eq!(display_row(&conn, "b").3, 0, "not shown by the UI (offline / missing)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_display_is_idempotent() {
        let (s, dir) = store("display-idem");
        let tracks = [track("a", "X", "Jazz"), track("b", "Y", "Jazz")];
        s.save_user_tracks(&tracks).unwrap();
        s.sync_display(&tracks).unwrap();
        let before = s.conn.total_changes();
        s.sync_display(&tracks).unwrap();
        assert_eq!(s.conn.total_changes(), before, "an unchanged library writes nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_keeps_display_keys() {
        let (s, dir) = store("display-ingest");
        let raw = track("a", "X", "Jazz");
        s.save_user_tracks(std::slice::from_ref(&raw)).unwrap();
        s.sync_display(&[orbis_types::Track { title: "Zed".into(), ..raw.clone() }]).unwrap();
        let mut conn = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
        let item = crate::writer::IngestTrack {
            track: raw, label: String::new(), fingerprint_blake3: String::new(),
            curation: Default::default(), credits: Vec::new(), year: None, facts: Default::default(),
        };
        crate::writer_ops::exec_ingest_batch(&mut conn, &[item]).unwrap();
        assert_eq!(display_row(&conn, "a").1.as_deref(), Some("zed"), "raw tags must not overwrite display sort keys");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_display_in_small_batches_matches_one_pass() {
        let (s, dir) = store("display-batches");
        let tracks: Vec<orbis_types::Track> = (0..7).map(|i| track(&format!("t{i}"), "X", "Jazz")).collect();
        s.save_user_tracks(&tracks).unwrap();
        // Show 5 of 7 in reverse, with one overlaid title, two batches of 2 rows at a time and more.
        let mut shown: Vec<orbis_types::Track> = tracks[..5].iter().rev().cloned().collect();
        shown[1].title = "Renamed".into();
        super::sync_display_batched(&s.conn, &shown, 2).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        let rows: Vec<String> = conn
            .prepare("SELECT id || ':' || IFNULL(lib_order, '-') || ':' || visible || ':' || IFNULL(disp_title, '-') FROM tracks ORDER BY id").unwrap()
            .query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(rows, ["t0:4:1:T", "t1:3:1:T", "t2:2:1:T", "t3:1:1:Renamed", "t4:0:1:T", "t5:-:0:-", "t6:-:0:-"]);
        let fts: i64 = conn.query_row("SELECT COUNT(*) FROM tracks_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(fts, 5);
        // Hiding works across batches too.
        super::sync_display_batched(&s.conn, &shown[..1], 2).unwrap();
        let visible: i64 = conn.query_row("SELECT COUNT(*) FROM tracks WHERE visible = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(visible, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
