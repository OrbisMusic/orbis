use anyhow::Result;
use rusqlite::Connection;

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
}
