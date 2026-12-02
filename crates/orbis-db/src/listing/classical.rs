//! The tracks behind the Composers and Compositions pages, in library order: those pages group them in Rust off the
//! UI thread (credits, works and recordings do not fit one keyset listing), so the read only narrows the library.

use super::track_rows;
use crate::{OrbisStore, Result};
use orbis_types::Track;

/// The same local-library rule as `library_query` (local tracks only, when the library has any).
const LOCAL: &str = "(t.id LIKE 'local-%' OR NOT EXISTS (SELECT 1 FROM tracks t2 WHERE t2.visible = 1 AND t2.id LIKE 'local-%'))";

fn ids_sql(classical_only: bool) -> String {
    let classical = if classical_only {
        " AND (t.genre_resolved = 'Classical' COLLATE NOCASE OR EXISTS (SELECT 1 FROM movements m WHERE m.track_id = t.id))"
    } else {
        ""
    };
    format!("SELECT t.id FROM tracks t WHERE t.visible = 1 AND {LOCAL}{classical} ORDER BY t.lib_order")
}

impl OrbisStore {
    /// Visible tracks in library order; with `classical_only`, those of a work or of the Classical genre.
    // shortcut: the whole answer is in memory while a page shows it; with `classical_only = false` that is the library.
    pub fn classical_tracks(&self, classical_only: bool) -> Result<Vec<Track>> {
        let ids = self.conn.prepare_cached(&ids_sql(classical_only))?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        track_rows(&self.conn, &ids, "")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::ids_sql;
    use orbis_types::{StoreWrite, Track};
    use std::path::PathBuf;
    use std::sync::Arc;

    fn track(i: usize) -> Track {
        Track {
            id: if i % 5 == 0 { format!("seed-{i}") } else { format!("local-{i}") },
            title: format!("Title {i}"),
            album: "Album".into(),
            artist: "Artist".into(),
            genre: ["Classical", "Jazz", "classical", "Rock"][i % 4].into(),
            duration: 100.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: PathBuf::from(format!("/music/{i}.flac")),
        }
    }

    #[test]
    fn classical_tracks_keep_library_order_local_rule_and_works() {
        let dir = std::env::temp_dir().join(format!("orbis-classical-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, store, raw) = crate::testing::open(&dir, "db.sqlite");
        let tracks: Vec<Track> = (0..40).map(track).collect();
        db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(Arc::new(tracks.clone())).unwrap();
        // A jazz track that belongs to a work counts as classical.
        raw.execute("INSERT INTO movements (work_id, idx, title, track_id) VALUES ('w', 1, 'I', 'local-1')", []).unwrap();
        let ids = |only: bool| store.classical_tracks(only).unwrap().into_iter().map(|t| t.id).collect::<Vec<_>>();
        let local = |t: &&Track| t.id.starts_with("local-");
        let all: Vec<String> = tracks.iter().filter(local).map(|t| t.id.clone()).collect();
        assert_eq!(ids(false), all, "local tracks only, in library order");
        let classical = |t: &&Track| t.genre.eq_ignore_ascii_case("classical") || t.id == "local-1";
        let want: Vec<String> = tracks.iter().filter(local).filter(classical).map(|t| t.id.clone()).collect();
        assert_eq!(ids(true), want);
        raw.execute_batch("ANALYZE").unwrap();
        for only in [false, true] {
            let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {}", ids_sql(only))).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                assert!(!(detail.starts_with("SCAN") && !detail.contains("INDEX")) && !detail.contains("TEMP B-TREE"), "{detail}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
