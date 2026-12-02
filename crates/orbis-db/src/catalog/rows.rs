//! `tracks.track_row` (an alias of the rowid) is the catalog's row number. The play queue and the search index key on
//! it, so it is `INTEGER PRIMARY KEY AUTOINCREMENT`: never reused after a delete, and kept by every upsert
//! (`ON CONFLICT(id) DO UPDATE`, never `INSERT OR REPLACE`).

use crate::Result;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};

/// Rebuilds a `tracks` table made before the row number (implicit rowid, reused after the highest row is deleted) in
/// place, in one IMMEDIATE transaction: every column of the old table (from `PRAGMA table_info`, so none is forgotten:
/// curation, date added, analysis) and the SAME row numbers, so saved queue rows and `tracks_fts` stay valid. Runs
/// before the schema files, which then recreate the indexes the old table took with it (idempotent after a crash).
pub(crate) fn ensure_monotonic_rows(conn: &Connection) -> Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let sql: Option<String> = tx.query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'tracks'", [], |r| r.get(0)).optional()?;
    if sql.is_none_or(|s| s.contains("AUTOINCREMENT")) {
        return Ok(());
    }
    // (name, declared type, NOT NULL, default expression) of every column of the old table.
    let mut stmt = tx.prepare("PRAGMA table_info(tracks)")?;
    let cols: Vec<(String, String, bool, Option<String>)> =
        stmt.query_map([], |r| Ok((r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
    drop(stmt);
    let mut create = String::from("CREATE TABLE tracks_new (track_row INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE");
    let mut names = vec!["\"id\"".to_owned()];
    for (name, ty, not_null, default) in cols.iter().filter(|c| c.0 != "id") {
        create.push_str(&format!(", \"{name}\" {ty}"));
        if *not_null {
            create.push_str(" NOT NULL");
        }
        if let Some(d) = default {
            create.push_str(&format!(" DEFAULT {d}"));
        }
        names.push(format!("\"{name}\""));
    }
    let names = names.join(", ");
    tx.execute_batch(&format!(
        "{create}); INSERT INTO tracks_new (track_row, {names}) SELECT rowid, {names} FROM tracks WHERE id IS NOT NULL; \
         DROP TABLE tracks; ALTER TABLE tracks_new RENAME TO tracks;"
    ))?;
    tx.commit()?;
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
        crate::writer_ops::exec_ingest_batch(
            &mut s.conn,
            &[ingest(track("a", "Again")), ingest(track("b", "Again"))],
            &mut crate::catalog::display::Refreshed::default(),
        )
        .unwrap();
        assert_eq!((row(&s.conn, "a"), row(&s.conn, "b")), (a, b), "retag, display sync and ingest keep the row");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_table_is_rebuilt_with_the_same_numbers() {
        let dir = std::env::temp_dir().join(format!("orbis-rows-old-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join("db.sqlite")).unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (id TEXT PRIMARY KEY, title TEXT NOT NULL, mel_json TEXT NOT NULL DEFAULT '[]', format TEXT, \
               curation_state TEXT NOT NULL DEFAULT 'standard', lufs REAL, added_at INTEGER); \
             INSERT INTO tracks (id, title) VALUES ('a', 'A'), ('b', 'B'); \
             INSERT INTO tracks (id, title, mel_json, curation_state, lufs, added_at) VALUES ('c', 'C', '[0.5]', 'favorite', -14.0, 1700000000); \
             DELETE FROM tracks WHERE id = 'b';",
        )
        .unwrap();
        ensure_monotonic_rows(&conn).unwrap();
        ensure_monotonic_rows(&conn).unwrap();
        assert_eq!((row(&conn, "a"), row(&conn, "c")), (1, 3), "numbers survive the rebuild");
        let kept: (String, String, f64, i64) = conn
            .query_row("SELECT mel_json, curation_state, lufs, added_at FROM tracks WHERE id = 'c'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap();
        assert_eq!(kept, ("[0.5]".into(), "favorite".into(), -14.0, 1_700_000_000), "curation, analysis and date added survive");
        let mel: String = conn.query_row("SELECT mel_json FROM tracks WHERE id = 'a'", [], |r| r.get(0)).unwrap();
        assert_eq!(mel, "[]", "defaults are kept");
        conn.execute("DELETE FROM tracks WHERE id = 'c'", []).unwrap();
        conn.execute("INSERT INTO tracks (id, title) VALUES ('d', 'D')", []).unwrap();
        assert_eq!(row(&conn, "d"), 4, "3 is not reused");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
