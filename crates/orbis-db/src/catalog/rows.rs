//! `tracks.track_row` (an alias of the rowid) is the catalog's row number. The play queue and the search index key on
//! it, so it is `INTEGER PRIMARY KEY AUTOINCREMENT`: never reused after a delete, and kept by every upsert
//! (`ON CONFLICT(id) DO UPDATE`, never `INSERT OR REPLACE`).

use crate::Result;
use rusqlite::{Connection, OptionalExtension};

/// A catalog made before the row number (implicit rowid, reused after the highest row is deleted) is dropped with
/// everything keyed by its rows, and recreated empty by the schema files that run next; a rescan fills it again
/// (owner ruling: no compatibility). User data keyed by track id (likes, ratings, play counts, playlists, tags,
/// credits, the session) stays.
pub(crate) fn ensure_monotonic_rows(conn: &Connection) -> Result<()> {
    let sql: Option<String> =
        conn.query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'tracks'", [], |r| r.get(0)).optional()?;
    if sql.is_none_or(|s| s.contains("AUTOINCREMENT")) {
        return Ok(());
    }
    conn.execute_batch(
        "DROP TABLE tracks; DROP TABLE IF EXISTS tracks_fts; DROP TABLE IF EXISTS queue_rows; \
         DROP TABLE IF EXISTS queue_base_rows; DROP TABLE IF EXISTS queue_state;",
    )?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::ensure_monotonic_rows;
    use crate::testing::RawWriter;
    use crate::writer::IngestTrack;
    use orbis_types::{StoreWrite, Track};
    use rusqlite::Connection;

    fn track(id: &str, title: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "A".into(),
            artist: "X".into(),
            genre: "Jazz".into(),
            duration: 60.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/x/{id}.flac").into(),
        }
    }

    fn fresh(tag: &str) -> (RawWriter, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orbis-rows-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (RawWriter::open(&dir.join("db.sqlite")), dir)
    }

    fn row(conn: &Connection, id: &str) -> i64 {
        conn.query_row("SELECT rowid FROM tracks WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn a_deleted_then_added_track_gets_a_new_row() {
        let (mut s, dir) = fresh("reuse");
        s.store(StoreWrite::UserTracks(vec![track("a", "A"), track("b", "B")])).unwrap();
        let b = row(&s.conn, "b");
        s.conn.execute("DELETE FROM tracks WHERE id = 'b'", []).unwrap();
        s.store(StoreWrite::UserTracks(vec![track("c", "C")])).unwrap();
        assert!(row(&s.conn, "c") > b, "the highest row number is not handed out again");
        s.store(StoreWrite::UserTracks(vec![track("b", "B")])).unwrap();
        assert!(row(&s.conn, "b") > b, "a returning id is a new row");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upserts_of_the_same_id_keep_its_row() {
        let (mut s, dir) = fresh("keep");
        s.store(StoreWrite::UserTracks(vec![track("a", "A"), track("b", "B")])).unwrap();
        let (a, b) = (row(&s.conn, "a"), row(&s.conn, "b"));
        s.store(StoreWrite::UserTracks(vec![track("b", "Retagged"), track("a", "A")])).unwrap();
        s.sync_display(&[track("b", "Retagged"), track("a", "A")]).unwrap();
        let ingest = |t: Track| IngestTrack {
            track: t,
            label: String::new(),
            fingerprint_blake3: "f".into(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        };
        crate::writer_ops::exec_ingest_batch(&mut s.conn, &[ingest(track("a", "Again")), ingest(track("b", "Again"))]).unwrap();
        assert_eq!((row(&s.conn, "a"), row(&s.conn, "b")), (a, b), "retag, display sync and ingest keep the row");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_catalog_is_dropped() {
        let dir = std::env::temp_dir().join(format!("orbis-rows-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (id TEXT PRIMARY KEY, title TEXT NOT NULL); INSERT INTO tracks (id, title) VALUES ('a', 'A'); \
             CREATE TABLE queue_state (key TEXT PRIMARY KEY, val INTEGER NOT NULL); CREATE TABLE likes (track_id TEXT PRIMARY KEY);",
        )
        .unwrap();
        ensure_monotonic_rows(&conn).unwrap();
        let tables: Vec<String> =
            conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(tables, ["likes"], "the catalog and the queue go; user data keyed by id stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
