//! What the core reads of the library on demand, since it keeps no copy of it: tracks by id, the analysis still to
//! do, and the volumes the files live on (Orbit Radio's sample is in `radio_reads`).

use crate::listing::track_rows;
use crate::writer::ANALYSIS_FAILED;
use crate::{OrbisDb, Result};
use orbis_types::Track;
use rusqlite::params;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// `mel_json` that needs no (re-)analysis: a `?2`-long vector, or the failure marker `?1`.
/// Over `track_analysis` as `a` (no row: not settled).
pub(crate) const SETTLED: &str = "(a.mel_json = ?1 OR CASE WHEN json_valid(a.mel_json) THEN json_array_length(a.mel_json) END = ?2)";

/// Rows one `library_volumes` query reads, so the shared reader is never held for long.
const VOLUME_BATCH: i64 = 20_000;
/// Rowid span one `pending_analysis_after` query scans so an already-analyzed library never blocks the shared reader.
pub const ANALYSIS_WINDOW: i64 = 5_000;

impl OrbisDb {
    /// The catalog's tracks among `ids` as the UI shows them, in the order of `ids` (duplicates kept); ids without a
    /// row are left out.
    pub fn tracks(&self, ids: &[String]) -> Result<Vec<Track>> {
        self.with_reader(|c| track_rows(c, ids, ""))
    }

    /// Like [`Self::tracks`], only the rows the core already ingested (`search_seq` set by `ingest_batch`).
    pub fn ingested_tracks(&self, ids: &[String]) -> Result<Vec<Track>> {
        self.with_reader(|c| track_rows(c, ids, " AND search_seq != 0"))
    }

    /// How many tracks the catalog holds.
    pub fn track_count(&self) -> Result<usize> {
        self.with_reader(|c| Ok(c.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))?)).map(|n| usize::try_from(n).unwrap_or(0))
    }

    /// Whether `id` is an active, scanned catalog track (`scan_order IS NOT NULL AND missing = 0`).
    pub fn has_scanned_track(&self, id: &str) -> bool {
        self.with_reader(|c| {
            c.prepare_cached("SELECT 1 FROM tracks WHERE id = ?1 AND scan_order IS NOT NULL AND missing = 0 LIMIT 1")?.exists([id]).map_err(Into::into)
        })
        .unwrap_or(false)
    }

    /// Whether `id` needs no (more) analysis: its `dim`-long vector is saved, or it was marked failed.
    pub fn analysis_settled(&self, dim: usize, id: &str) -> bool {
        self.with_reader(|c| {
            let sql = format!("SELECT COALESCE({SETTLED}, 0) FROM track_analysis a WHERE a.track_id = ?3");
            Ok(c.query_row(&sql, params![ANALYSIS_FAILED, dim as i64, id], |r| r.get::<_, bool>(0)).unwrap_or(false))
        })
        .unwrap_or(false)
    }

    /// Highest `tracks.rowid`, or `0` when the catalog is empty.
    pub fn max_track_rowid(&self) -> Result<i64> {
        self.with_reader(|c| Ok(c.query_row("SELECT COALESCE(MAX(rowid), 0) FROM tracks", [], |r| r.get(0))?))
    }

    /// Bounded keyset page of `(rowid, id, file)` for tracks not yet settled for `dim`-long vectors inside `(after_rowid, after_rowid + ANALYSIS_WINDOW]`.
    pub fn pending_analysis_after(&self, dim: usize, after_rowid: i64, limit: usize) -> Result<Vec<(i64, String, PathBuf)>> {
        self.with_reader(|c| {
            let mut stmt = c.prepare_cached(&format!(
                "SELECT t.rowid, t.id, t.audio_path FROM tracks t LEFT JOIN track_analysis a ON a.track_id = t.id \
                 WHERE t.rowid > ?3 AND t.rowid <= ?3 + ?5 AND NOT COALESCE({SETTLED}, 0) ORDER BY t.rowid LIMIT ?4"
            ))?;
            let rows = stmt.query_map(params![ANALYSIS_FAILED, dim as i64, after_rowid, limit as i64, ANALYSIS_WINDOW], |r| {
                Ok((r.get(0)?, r.get(1)?, PathBuf::from(r.get::<_, String>(2)?)))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Whether a catalog file lives under folder `dir` (one range seek on `idx_tracks_audio_path`).
    pub fn has_tracks_under(&self, dir: &Path) -> Result<bool> {
        let prefix = format!("{}/", dir.to_string_lossy().trim_end_matches('/'));
        let upper = format!("{}0", prefix.trim_end_matches('/'));
        self.with_reader(|c| {
            Ok(c.prepare_cached("SELECT EXISTS(SELECT 1 FROM tracks WHERE audio_path >= ?1 AND audio_path < ?2)")?
                .query_row(params![prefix, upper], |r| r.get(0))?)
        })
    }

    /// Every `/Volumes/<name>` a catalog file lives on, read `VOLUME_BATCH` rows per query; run it off the core thread.
    pub fn library_volumes(&self) -> Result<Vec<PathBuf>> {
        let (mut last, mut roots) = (0_i64, BTreeSet::new());
        loop {
            let page: Vec<(i64, String)> = self.with_reader(|c| {
                let mut stmt = c.prepare_cached("SELECT rowid, audio_path FROM tracks WHERE rowid > ?1 ORDER BY rowid LIMIT ?2")?;
                let rows = stmt.query_map(params![last, VOLUME_BATCH], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })?;
            let Some(&(end, _)) = page.last() else { break };
            last = end;
            roots.extend(page.iter().filter_map(|(_, path)| crate::reconcile::volume_root(Path::new(path))));
        }
        Ok(roots.into_iter().collect())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::IngestTrack;
    use orbis_types::{StoreWrite, Track};

    fn track(id: &str, path: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            album: "A".into(),
            artist: "B".into(),
            genre: "Jazz".into(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: path.into(),
        }
    }

    #[test]
    fn the_core_reads_tracks_by_id_and_by_volume() {
        let dir = std::env::temp_dir().join(format!("orbis-db-library-reads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, _store, raw) = crate::testing::open(&dir, "orbis.sqlite");
        let all = [track("a", "/Volumes/Ext/a.flac"), track("b", "/x/b.flac"), track("c", "/Volumes/Nas/m/c.flac")];
        db.store(StoreWrite::UserTracks(all.to_vec())).unwrap();
        let item = |t: &Track| IngestTrack {
            track: t.clone(),
            label: String::new(),
            fingerprint_blake3: String::new(),
            curation: Default::default(),
            credits: Vec::new(),
            year: None,
            facts: Default::default(),
        };
        db.ingest_batch(vec![item(&all[1])]).unwrap();
        let ids = |v: Vec<Track>| v.into_iter().map(|t| t.id).collect::<Vec<_>>();
        let asked = ["c", "nope", "a", "c"].map(String::from);
        assert_eq!(ids(db.tracks(&asked).unwrap()), ["c", "a", "c"], "in the asked order, unknown ids left out");
        assert_eq!(ids(db.ingested_tracks(&["a".into(), "b".into()]).unwrap()), ["b"], "only rows the core ingested");

        assert_eq!(db.library_volumes().unwrap(), ["/Volumes/Ext", "/Volumes/Nas"].map(std::path::PathBuf::from));
        db.mark_analysis_failed("b").unwrap();
        let page1 = db.pending_analysis_after(83, 0, 1).unwrap();
        assert_eq!(page1.len(), 1);
        let page2 = db.pending_analysis_after(83, page1[0].0, 10).unwrap();
        let got: Vec<&str> = page1.iter().chain(&page2).map(|(_, id, _)| id.as_str()).collect();
        assert_eq!(got, ["a", "c"], "paginates by rowid and skips settled rows");
        assert!(db.pending_analysis_after(83, page2.last().unwrap().0, 10).unwrap().is_empty());
        assert!(db.has_scanned_track("a"));
        assert!(!db.has_scanned_track("nope"));

        // An ingested-only row (scan_order IS NULL, e.g. from older DB or radio) is not yet in the user catalog.
        let legacy = track("legacy", "/x/legacy.flac");
        db.ingest_batch(vec![item(&legacy)]).unwrap();
        assert!(!db.has_scanned_track("legacy"));
        db.store(StoreWrite::UserTracks(vec![legacy])).unwrap();
        assert!(db.has_scanned_track("legacy"));

        raw.execute("UPDATE tracks SET rowid = 6000 WHERE id = 'c'", []).unwrap();
        assert_eq!(db.max_track_rowid().unwrap(), 6000);
        let first_win = db.pending_analysis_after(83, 0, 10).unwrap();
        assert_eq!(first_win.iter().map(|(_, id, _)| id.as_str()).collect::<Vec<_>>(), ["a", "legacy"]);
        let next_win = db.pending_analysis_after(83, super::ANALYSIS_WINDOW, 10).unwrap();
        assert_eq!(next_win.iter().map(|(_, id, _)| id.as_str()).collect::<Vec<_>>(), ["c"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
