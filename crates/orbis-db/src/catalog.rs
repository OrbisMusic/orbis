use crate::Result;
use crate::editions::edition_label_for;
use orbis_types::Track;
use orbis_types::catalog_keys::{artist_key, resolve_track_genre, sort_key};
use rusqlite::{Connection, params};

mod album_order;
pub(crate) mod display;
mod indexes;
mod overlay;
mod rows;

pub(crate) use rows::ensure_monotonic_rows;

const COLUMNS: [(&str, &str); 22] = [
    ("scan_order", "INTEGER"),
    ("title_sort", "TEXT"),
    ("artist_sort", "TEXT"),
    ("album_sort", "TEXT"),
    ("artist_key", "TEXT"),
    ("genre_resolved", "TEXT"),
    ("has_album", "INTEGER"),
    // Display columns (`display`): what the UI shows after the online overlay, its "#" order and visibility.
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
    // The file is gone (`reconcile`): the row is kept but never visible, so a returning file keeps its id and history.
    ("missing", "INTEGER NOT NULL DEFAULT 0"),
    // The track's (disc, number) on its release, which orders its album (`display`).
    ("rel_disc", "INTEGER"),
    ("rel_no", "INTEGER"),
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
    indexes::ensure(conn)?;
    conn.execute_batch(crate::classical_index::SCHEMA)?;
    conn.execute_batch(crate::user_state::SCHEMA)?;
    conn.execute_batch(crate::user_profile::SCHEMA)?;
    conn.execute_batch(crate::enrich_jobs::SCHEMA)?;
    conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_likes_liked_at ON likes(liked_at);")?;
    // Column search prefilter: trigrams of the displayed title/artist/album, keyed by tracks.rowid (kept by `display`).
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(disp_title, disp_artist, disp_album, \
           content='', contentless_delete=1, tokenize='trigram');",
    )?;
    // The saved play queue (see `queue_store`): catalog rows (`tracks.rowid`) at dense positions `0..len`; `queue_state`
    // holds `slot` and `shuffled`. The id-string tables of older releases are dropped (owner ruling: no compatibility).
    conn.execute_batch(
        "DROP TABLE IF EXISTS queue_items; DROP TABLE IF EXISTS queue_base; DROP TABLE IF EXISTS queue_meta; \
         CREATE TABLE IF NOT EXISTS queue_rows(pos INTEGER PRIMARY KEY, track_row INTEGER NOT NULL, dur REAL NOT NULL); \
         CREATE TABLE IF NOT EXISTS queue_base_rows(pos INTEGER PRIMARY KEY, track_row INTEGER NOT NULL); \
         CREATE TABLE IF NOT EXISTS queue_state(key TEXT PRIMARY KEY, val INTEGER NOT NULL);",
    )?;
    Ok(())
}

/// Inserts or updates the catalog fields of one track; a larger `scan_order` is newer in the "newest first" order.
/// Analysis, fingerprint, curation, label, year and added_at stay as the core wrote them; `audio_path` is set on insert only.
pub(crate) fn upsert_catalog_track(tx: &Connection, t: &Track, scan_order: Option<i64>) -> Result<()> {
    tx.prepare_cached(
        "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cluster_key, edition_label, audio_path, cover_path) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) \
         ON CONFLICT(id) DO UPDATE SET \
           title = excluded.title, album = excluded.album, artist = excluded.artist, genre = excluded.genre, \
           duration = excluded.duration, sample_rate = excluded.sample_rate, bit_depth = excluded.bit_depth, \
           format = excluded.format, is_lossy = excluded.is_lossy, is_dsd = excluded.is_dsd, \
           cluster_key = excluded.cluster_key, edition_label = excluded.edition_label, \
           cover_path = COALESCE(excluded.cover_path, tracks.cover_path), missing = 0",
    )?
    .execute(params![
        t.id, t.title, t.album, t.artist, t.genre, t.duration, t.sample_rate, t.bit_depth, t.format.to_uppercase(),
        i64::from(t.is_lossy), i64::from(t.is_dsd), t.cluster_key(), edition_label_for(t), t.audio_path.to_string_lossy(),
        t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned())
    ])?;
    // The scanner's placeholder wave never replaces an analysed one.
    tx.prepare_cached(
        "INSERT INTO track_analysis (track_id, waveform_json) VALUES (?1, ?2) ON CONFLICT(track_id) DO UPDATE SET \
           waveform_json = CASE WHEN (SELECT lufs IS NOT NULL FROM tracks WHERE id = ?1) THEN waveform_json ELSE excluded.waveform_json END",
    )?
    .execute(params![t.id, serde_json::to_string(&t.wave)?])?;
    set_derived_columns(tx, t)?;
    if let Some(order) = scan_order {
        tx.prepare_cached("UPDATE tracks SET scan_order = ?2 WHERE id = ?1")?.execute(params![t.id, order])?;
    }
    Ok(())
}

/// Sort keys and grouping values from raw tags, until `display` computes the row: from then on only the displayed
/// (overlaid) values drive them, so an ingest of the raw tags must not overwrite them.
pub(crate) fn set_derived_columns(tx: &Connection, t: &Track) -> Result<()> {
    tx.prepare_cached(
        "UPDATE tracks SET title_sort = ?2, artist_sort = ?3, album_sort = ?4, artist_key = ?5, genre_resolved = ?6, has_album = ?7 \
         WHERE id = ?1 AND disp_sig IS NULL",
    )?
    .execute(params![
        t.id,
        sort_key(&t.title),
        sort_key(&t.artist),
        sort_key(&t.album),
        artist_key(&t.artist),
        resolve_track_genre(t),
        i64::from(t.has_album())
    ])?;
    Ok(())
}

/// Rows written per transaction: short write locks, so session saves and core writes are never held up for long.
const SYNC_BATCH: usize = 5_000;

/// Test fixture: writes exactly this display list (the app computes it in `display`): display values, their sort/group
/// keys, `lib_order` = position, `visible` = listed. Unlisted rows become invisible; rows flagged `missing` stay
/// invisible. Unchanged rows are skipped, so a repeat call writes nothing. Holds the whole list: never call it in the app.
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
        .prepare("SELECT id, disp_sig, lib_order, visible FROM tracks WHERE missing = 0")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let mut ops = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let Some((sig, order, visible)) = current.remove(&t.id) else { continue };
        let new_sig = display::display_sig(t, 0, None);
        if sig != Some(new_sig) || order != Some(i as i64) || visible != 1 {
            ops.push(DisplayOp::Show { t, pos: i as i64, sig: new_sig, text_changed: sig != Some(new_sig) });
        }
    }
    // Whatever is left was not shown by the UI.
    ops.extend(current.into_iter().filter(|(_, (_, _, visible))| *visible == 1).map(|(id, _)| DisplayOp::Hide(id)));
    fill_fts_if_empty(conn, batch)?;
    crate::classical_index::fill_if_empty(conn, batch)?;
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
            let mut fts_add =
                tx.prepare_cached("INSERT INTO tracks_fts (rowid, disp_title, disp_artist, disp_album) SELECT rowid, ?2, ?3, ?4 FROM tracks WHERE id = ?1")?;
            let mut hide = tx.prepare_cached("UPDATE tracks SET visible = 0 WHERE id = ?1")?;
            for op in chunk {
                match op {
                    DisplayOp::Show { t, pos, sig, text_changed } => {
                        let cover = t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned());
                        let genre = resolve_track_genre(t);
                        update.execute(params![
                            t.id,
                            t.title,
                            t.album,
                            t.artist,
                            cover,
                            sig,
                            sort_key(&t.title),
                            sort_key(&t.artist),
                            sort_key(&t.album),
                            artist_key(&t.artist),
                            genre,
                            sort_key(&genre),
                            t.cluster_key(),
                            i64::from(t.has_album()),
                            i64::from(t.sample_rate > 48_000 || t.bit_depth >= 24 || t.is_dsd),
                            pos
                        ])?;
                        if *text_changed {
                            fts_del.execute([&t.id])?;
                            fts_add.execute(params![t.id, t.title, t.artist, t.album])?;
                            crate::classical_index::refresh_track(&tx, &t.id)?;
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::testing::RawWriter;
    use orbis_types::StoreWrite;
    use rusqlite::Connection;

    #[test]
    fn catalog_schema_is_idempotent() {
        let dir = std::env::temp_dir().join(format!("orbis-catalog-schema-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("db.sqlite");
        crate::OrbisDb::open(&db).unwrap();
        crate::OrbisDb::open(&db).unwrap();
        let conn = Connection::open(&db).unwrap();
        let names = |sql: &str| -> Vec<String> { conn.prepare(sql).unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect() };
        let cols = names("SELECT name FROM pragma_table_info('tracks')");
        for c in ["scan_order", "title_sort", "artist_sort", "album_sort", "artist_key", "genre_resolved", "has_album", "missing"] {
            assert!(cols.iter().any(|x| x == c), "missing column {c}");
        }
        let idx = names("SELECT name FROM pragma_index_list('tracks')");
        for i in ["tracks_scan_order", "tracks_artist_key", "tracks_genre_resolved", "list_title_asc", "list_format_desc"] {
            assert!(idx.iter().any(|x| *x == format!("idx_{i}")), "missing index {i}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn track(id: &str, artist: &str, genre: &str) -> orbis_types::Track {
        orbis_types::Track {
            id: id.into(),
            title: "T".into(),
            album: "A".into(),
            artist: artist.into(),
            genre: genre.into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "flac".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn store(tag: &str) -> (RawWriter, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orbis-catalog-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (RawWriter::open(&dir.join("db.sqlite")), dir)
    }

    fn scan_order(db: &std::path::Path, id: &str) -> Option<i64> {
        Connection::open(db).unwrap().query_row("SELECT scan_order FROM tracks WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn save_fills_derived_columns() {
        let (mut s, dir) = store("derived");
        let t = track("a", " Miles Davis ", "Lossless");
        s.store(StoreWrite::UserTracks(vec![t.clone()])).unwrap();
        let (key, genre): (String, String) = Connection::open(dir.join("db.sqlite"))
            .unwrap()
            .query_row("SELECT artist_key, genre_resolved FROM tracks WHERE id = 'a'", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(key, "miles davis");
        assert_eq!(genre, orbis_types::catalog_keys::resolve_track_genre(&t));
        assert_eq!(scan_order(&dir.join("db.sqlite"), "a"), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resave_moves_track_to_top() {
        let (mut s, dir) = store("resave");
        let (a, b) = (track("a", "X", "Jazz"), track("b", "Y", "Jazz"));
        s.store(StoreWrite::UserTracks(vec![a.clone()])).unwrap();
        s.store(StoreWrite::UserTracks(vec![b.clone()])).unwrap();
        s.store(StoreWrite::UserTracks(vec![a.clone()])).unwrap();
        let db = dir.join("db.sqlite");
        assert!(scan_order(&db, "a") > scan_order(&db, "b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_does_not_join_catalog() {
        let (_s, dir) = store("ingest");
        let mut conn = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
        let item = crate::writer::IngestTrack {
            track: track("new", "Z", "Rock"),
            label: String::new(),
            fingerprint_blake3: String::new(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        };
        crate::writer_ops::exec_ingest_batch(&mut conn, &[item], &mut super::display::Refreshed::default()).unwrap();
        assert_eq!(scan_order(&dir.join("db.sqlite"), "new"), None);
        let artist_key: Option<String> = conn.query_row("SELECT artist_key FROM tracks WHERE id = 'new'", [], |r| r.get(0)).unwrap();
        assert_eq!(artist_key.as_deref(), Some("z"), "ingest fills the derived columns");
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
        let (mut s, dir) = store("display");
        let (a, b, c) = (track("a", "X", "Jazz"), track("b", "Y", "Jazz"), track("c", "Z", "Jazz"));
        s.store(StoreWrite::UserTracks(vec![a.clone(), b, c.clone()])).unwrap();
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
        let (mut s, dir) = store("display-idem");
        let tracks = [track("a", "X", "Jazz"), track("b", "Y", "Jazz")];
        s.store(StoreWrite::UserTracks(tracks.to_vec())).unwrap();
        s.sync_display(&tracks).unwrap();
        let before = s.conn.total_changes();
        s.sync_display(&tracks).unwrap();
        assert_eq!(s.conn.total_changes(), before, "an unchanged library writes nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_keeps_display_keys() {
        let (mut s, dir) = store("display-ingest");
        let raw = track("a", "X", "Jazz");
        s.store(StoreWrite::UserTracks(vec![raw.clone()])).unwrap();
        s.sync_display(&[orbis_types::Track { title: "Zed".into(), ..raw.clone() }]).unwrap();
        let mut conn = crate::writer_ops::open_rw_connection(&dir.join("db.sqlite")).unwrap();
        let item = crate::writer::IngestTrack {
            track: raw,
            label: String::new(),
            fingerprint_blake3: String::new(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        };
        crate::writer_ops::exec_ingest_batch(&mut conn, &[item], &mut super::display::Refreshed::default()).unwrap();
        assert_eq!(display_row(&conn, "a").1.as_deref(), Some("zed"), "raw tags must not overwrite display sort keys");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_display_in_small_batches_matches_one_pass() {
        let (mut s, dir) = store("display-batches");
        let tracks: Vec<orbis_types::Track> = (0..7).map(|i| track(&format!("t{i}"), "X", "Jazz")).collect();
        s.store(StoreWrite::UserTracks(tracks.to_vec())).unwrap();
        // Show 5 of 7 in reverse, with one overlaid title, two batches of 2 rows at a time and more.
        let mut shown: Vec<orbis_types::Track> = tracks[..5].iter().rev().cloned().collect();
        shown[1].title = "Renamed".into();
        super::sync_display_batched(&s.conn, &shown, 2).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        let rows: Vec<String> = conn
            .prepare("SELECT id || ':' || IFNULL(lib_order, '-') || ':' || visible || ':' || IFNULL(disp_title, '-') FROM tracks ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .flatten()
            .collect();
        // t5 and t6 keep what the save computed (newest first: -scan_order), hidden.
        assert_eq!(rows, ["t0:4:1:T", "t1:3:1:T", "t2:2:1:T", "t3:1:1:Renamed", "t4:0:1:T", "t5:-6:0:T", "t6:-7:0:T"]);
        let fts: i64 = conn.query_row("SELECT COUNT(*) FROM tracks_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(fts, 7);
        // Hiding works across batches too.
        super::sync_display_batched(&s.conn, &shown[..1], 2).unwrap();
        let visible: i64 = conn.query_row("SELECT COUNT(*) FROM tracks WHERE visible = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(visible, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
