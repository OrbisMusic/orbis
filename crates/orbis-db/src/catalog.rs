use crate::editions::edition_label_for;
use anyhow::Result;
use orbis_types::Track;
use orbis_types::catalog_keys::{artist_key, resolve_track_genre, sort_key};
use rusqlite::{Connection, params};

const COLUMNS: [(&str, &str); 7] = [
    ("scan_order", "INTEGER"),
    ("title_sort", "TEXT"),
    ("artist_sort", "TEXT"),
    ("album_sort", "TEXT"),
    ("artist_key", "TEXT"),
    ("genre_resolved", "TEXT"),
    ("has_album", "INTEGER"),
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
         CREATE INDEX IF NOT EXISTS idx_tracks_genre_resolved ON tracks(genre_resolved);",
    )?;
    Ok(())
}

/// Inserts or updates the catalog fields of one track; `bump_scan_order` moves it to the top of the "newest first" order.
/// Analysis, fingerprint, curation, label, year and added_at stay as the core wrote them; `audio_path` is set on insert only.
pub(crate) fn upsert_catalog_track(tx: &Connection, t: &Track, bump_scan_order: bool) -> Result<()> {
    tx.execute(
        "INSERT INTO tracks (id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cluster_key, edition_label, audio_path, cover_path, waveform_json) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16) \
         ON CONFLICT(id) DO UPDATE SET \
           title = excluded.title, album = excluded.album, artist = excluded.artist, genre = excluded.genre, \
           duration = excluded.duration, sample_rate = excluded.sample_rate, bit_depth = excluded.bit_depth, \
           format = excluded.format, is_lossy = excluded.is_lossy, is_dsd = excluded.is_dsd, \
           cluster_key = excluded.cluster_key, edition_label = excluded.edition_label, \
           cover_path = COALESCE(excluded.cover_path, tracks.cover_path), \
           waveform_json = CASE WHEN tracks.lufs IS NOT NULL THEN tracks.waveform_json ELSE excluded.waveform_json END",
        params![
            t.id, t.title, t.album, t.artist, t.genre, t.duration, t.sample_rate, t.bit_depth, t.format.to_uppercase(),
            i64::from(t.is_lossy), i64::from(t.is_dsd), t.cluster_key(), edition_label_for(t), t.audio_path.to_string_lossy(),
            t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned()), serde_json::to_string(&t.wave)?
        ],
    )?;
    set_derived_columns(tx, t)?;
    if bump_scan_order {
        tx.execute("UPDATE tracks SET scan_order = (SELECT COALESCE(MAX(scan_order), 0) + 1 FROM tracks) WHERE id = ?1", [&t.id])?;
    }
    Ok(())
}

/// Sort keys and grouping values the catalog queries filter and order by; every writer of `tracks` calls this.
pub(crate) fn set_derived_columns(tx: &Connection, t: &Track) -> Result<()> {
    tx.execute(
        "UPDATE tracks SET title_sort = ?2, artist_sort = ?3, album_sort = ?4, artist_key = ?5, genre_resolved = ?6, has_album = ?7 WHERE id = ?1",
        params![
            t.id, sort_key(&t.title), sort_key(&t.artist), sort_key(&t.album), artist_key(&t.artist),
            resolve_track_genre(t), i64::from(t.has_album())
        ],
    )?;
    Ok(())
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
}
