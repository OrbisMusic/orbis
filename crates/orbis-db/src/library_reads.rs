//! What the core reads of the library on demand, since it keeps no copy of it: tracks by id, the catalog in row
//! order, the analysis still to do, and the volumes the files live on.

use crate::listing::track_rows;
use crate::writer::ANALYSIS_FAILED;
use crate::{OrbisDb, Result};
use orbis_types::Track;
use rusqlite::params;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// `mel_json` that needs no (re-)analysis: a `?2`-long vector, or the failure marker `?1`.
pub(crate) const SETTLED: &str = "(mel_json = ?1 OR CASE WHEN json_valid(mel_json) THEN json_array_length(mel_json) END = ?2)";

/// Rows one `library_volumes` query reads, so the shared reader is never held for long.
const VOLUME_BATCH: i64 = 20_000;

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
        self.with_reader(|c| Ok(c.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))?))
            .map(|n| usize::try_from(n).unwrap_or(0))
    }

    /// Up to `limit` catalog tracks after row `after`, in row order (the order they first joined the catalog), and the
    /// last row read, to go on from; `None` past the end.
    pub fn tracks_after(&self, after: i64, limit: u32) -> Result<(Vec<Track>, Option<i64>)> {
        self.with_reader(|c| {
            let mut stmt = c.prepare_cached("SELECT rowid, id FROM tracks WHERE rowid > ?1 ORDER BY rowid LIMIT ?2")?;
            let page: Vec<(i64, String)> = stmt.query_map(params![after, limit], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let last = page.last().map(|(row, _)| *row);
            let ids: Vec<String> = page.into_iter().map(|(_, id)| id).collect();
            Ok((track_rows(c, &ids, "")?, last))
        })
    }

    /// `(id, file)` of every catalog track whose analysis is not settled for `dim`-long vectors.
    pub fn pending_analysis(&self, dim: usize) -> Result<Vec<(String, PathBuf)>> {
        self.with_reader(|c| {
            let mut stmt = c.prepare(&format!("SELECT id, audio_path FROM tracks WHERE NOT COALESCE({SETTLED}, 0)"))?;
            let rows = stmt.query_map(params![ANALYSIS_FAILED, dim as i64], |r| Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?))))?;
            Ok(rows.flatten().collect())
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
    fn the_core_reads_tracks_by_id_by_row_and_by_volume() {
        let dir = std::env::temp_dir().join(format!("orbis-db-library-reads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, ..) = crate::testing::open(&dir, "orbis.sqlite");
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

        let (first, last) = db.tracks_after(0, 2).unwrap();
        let (rest, end) = db.tracks_after(last.unwrap(), 2).unwrap();
        assert_eq!([ids(first), ids(rest)].concat(), ["a", "b", "c"], "row order, page after page");
        assert_eq!(db.tracks_after(end.unwrap(), 2).unwrap(), (Vec::new(), None));

        assert_eq!(db.library_volumes().unwrap(), ["/Volumes/Ext", "/Volumes/Nas"].map(std::path::PathBuf::from));
        assert_eq!(db.pending_analysis(83).unwrap().len(), 3, "nothing analysed yet");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
