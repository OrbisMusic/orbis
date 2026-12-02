//! What Home reads (C11): the mixes' candidates, one page of each user-state listing, and the Home modules' library
//! facts. Neither hands the UI anything that grows with the library.

use super::{Order, track_rows};
use crate::library_query::{group_count, group_row, group_select, groups_from};
use crate::{OrbisStore, Result};
use orbis_types::home_view::{HomeFacts, MixCandidate};
use orbis_types::library_query::{GroupKind, LibraryQuery, Listing, PAGE_ROWS, QuerySort};
use rusqlite::params;
use std::collections::{HashMap, HashSet};

/// The listings the mixes draw on besides the history, one page each: likes (newest first), the most played, the
/// best rated and the newest tracks.
fn mix_pools() -> [Listing; 4] {
    let by = |sort| LibraryQuery { sort, ..LibraryQuery::default() };
    [LibraryQuery { liked_only: true, liked_order: true, ..by(QuerySort::Index) }, by(QuerySort::Plays), by(QuerySort::Rating), by(QuerySort::Index)]
        .map(Listing::Tracks)
}

/// The Home stats in one pass over the visible rows.
const STATS_SQL: &str = "SELECT COUNT(*), TOTAL(duration), COALESCE(SUM(is_lossy = 0 AND (sample_rate > 48000 OR bit_depth > 16)), 0), \
     COUNT(DISTINCT artist_key) FROM tracks WHERE visible = 1";

/// Top artists: plays among the history ids (`?1`, a JSON array, one id per play), then size, then first appearance,
/// like the old `artist_index_groups` ranking; `?2` rows.
fn top_artists_sql() -> String {
    format!(
        "WITH h AS (SELECT t.artist_key AS key, COUNT(*) AS plays FROM json_each(?1) j CROSS JOIN tracks t ON t.id = j.value \
           WHERE t.visible = 1 GROUP BY t.artist_key) \
         SELECT {}, COALESCE((SELECT h.plays FROM h WHERE h.key = g.key), 0) AS plays{} AND lower(g.name) != 'unknown artist' \
         ORDER BY plays DESC, g.n DESC, g.first LIMIT ?2",
        group_select(GroupKind::Artist),
        groups_from(GroupKind::Artist)
    )
}

impl OrbisStore {
    /// The visible tracks among `history` (recently played ids), then the first page of each of `mix_pools`, each
    /// once and in that order: at most `history.len() + 4 × PAGE_ROWS` rows, whatever the library's size.
    pub fn mix_candidates(&self, history: &[String]) -> Result<Vec<MixCandidate>> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut ids: Vec<String> = history.iter().filter(|id| seen.insert((*id).clone())).cloned().collect();
        for pool in mix_pools() {
            Order::of(&pool).scan(&self.conn, "tracks.id", None, PAGE_ROWS, |r| {
                let id: String = r.get(0)?;
                if seen.insert(id.clone()) {
                    ids.push(id);
                }
                Ok(())
            })?;
        }
        let tracks = track_rows(&self.conn, &ids, " AND visible = 1")?;
        let mut stmt = self.conn.prepare_cached("SELECT id, rowid, year, bpm FROM tracks WHERE id IN (SELECT value FROM json_each(?1))")?;
        let extra = stmt
            .query_map([serde_json::to_string(&ids)?], |r| {
                Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, Option<u16>>(2)?, r.get::<_, Option<f32>>(3)?)))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        Ok(tracks
            .into_iter()
            .map(|track| {
                let (row, year, bpm) = extra.get(&track.id).copied().unwrap_or_default();
                MixCandidate { track, row, year, bpm }
            })
            .collect())
    }

    /// The visible library's size, albums, artists, length and hi-res tracks, and its `top` artists ranked by plays
    /// among `history` (one track id per play), leaving out "Unknown Artist".
    // shortcut: one pass over the visible rows and one grouping of every artist per read, on a reader, once per catalog
    // or history change while Home shows these modules; keep the counts in a table if Home lags at 1M.
    pub fn home_facts(&self, history: &[String], top: usize) -> Result<HomeFacts> {
        let (tracks, seconds, hires, artists) = self
            .conn
            .prepare_cached(STATS_SQL)?
            .query_row([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))?;
        let mut stmt = self.conn.prepare_cached(&top_artists_sql())?;
        let top_artists = stmt
            .query_map(params![serde_json::to_string(history)?, i64::try_from(top).unwrap_or(i64::MAX)], |r| {
                Ok((group_row(r)?, r.get::<_, i64>(5)?.unsigned_abs()))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(HomeFacts {
            tracks: tracks.unsigned_abs(),
            albums: group_count(&self.conn, GroupKind::Album)?,
            artists: artists.unsigned_abs(),
            seconds,
            hires: hires.unsigned_abs(),
            top_artists,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::mix_pools;
    use crate::listing::Order;
    use orbis_types::library_query::PAGE_ROWS;
    use orbis_types::{PersistedSession, StoreWrite, Track};
    use std::collections::HashSet;

    fn track(i: usize) -> Track {
        Track {
            id: format!("t{i}"),
            title: format!("Song {i}"),
            album: format!("Album {}", i / 4),
            artist: format!("Artist {}", i % 9),
            genre: "Jazz".into(),
            duration: 100.0,
            sample_rate: if i % 3 == 0 { 96_000 } else { 44_100 },
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: format!("/x/{i}.flac").into(),
        }
    }

    #[test]
    fn mix_candidates_are_bounded_and_home_facts_rank_played_artists_first() {
        let dir = std::env::temp_dir().join(format!("orbis-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (_db, store, raw) = crate::testing::open(&dir, "db.sqlite");
        let mut w = crate::testing::RawWriter::open(&dir.join("db.sqlite"));
        let tracks: Vec<Track> = (0..1_500).map(track).collect();
        w.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
        w.sync_display(&tracks).unwrap();
        let mut session = PersistedSession { liked: tracks.iter().step_by(3).map(|t| t.id.clone()).collect(), ..Default::default() };
        for t in tracks.iter().step_by(2) {
            session.play_counts.insert(t.id.clone(), 2);
            session.ratings.insert(format!("t:{}", t.id), 4);
        }
        w.store(StoreWrite::Session(Box::new(session))).unwrap();

        let history: Vec<String> = ["t5", "t5", "gone", "t14"].map(String::from).to_vec();
        let c = store.mix_candidates(&history).unwrap();
        let ids: Vec<&str> = c.iter().map(|c| c.track.id.as_str()).collect();
        assert_eq!(ids[..2], ["t5", "t14"], "history first, once each, unknown ids left out");
        assert!(c.len() <= 2 + 4 * PAGE_ROWS as usize && c.len() > PAGE_ROWS as usize, "{}", c.len());
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len(), "each track once");
        assert!(ids.contains(&"t0"), "the newest tracks are candidates");
        assert!(c.iter().all(|c| c.row > 0));

        let f = store.home_facts(&history, 8).unwrap();
        assert_eq!((f.tracks, f.artists, f.hires, f.seconds), (1_500, 9, 500, 150_000.0));
        assert!(f.albums > 0);
        let top: Vec<(&str, u64)> = f.top_artists.iter().map(|(g, n)| (g.name.as_str(), *n)).collect();
        assert_eq!(top.len(), 8);
        // t5 and t14 are both "Artist 5"; then the largest (Artists 0–4 have 167 tracks), first in library order.
        assert_eq!(top[..2], [("Artist 5", 3), ("Artist 0", 0)]);

        // Each pool's page seeks its sort index and never sorts. The facts are one full pass by design (see `home_facts`).
        raw.execute_batch("ANALYZE").unwrap();
        for sql in mix_pools().into_iter().flat_map(|l| Order::of(&l).statements("tracks.id")) {
            let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = stmt.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                let full_scan = detail.starts_with("SCAN") && !detail.contains("INDEX");
                assert!(!full_scan && !detail.contains("TEMP B-TREE"), "{detail}\n{sql}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
