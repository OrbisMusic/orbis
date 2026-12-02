//! The user-list pages' reads: what a set of tracks adds up to, the ids of a few sets, and smart playlists in SQL.

use super::smart;
use crate::library_query::{from_where, order_by};
use crate::listing::track_rows;
use crate::{OrbisStore, Result};
use orbis_types::library_query::LibraryQuery;
use orbis_types::user_reads::{IdSource, SetSummary, UserRead};
use orbis_types::{RuleField, Track};
use rusqlite::params_from_iter;
use std::collections::HashSet;

/// Rows a summary reads for the first artists and covers: a set of one artist and one album stops here, not at its end.
const SCAN_ROWS: usize = 2_000;

const ARTIST: &str = "IIF(tracks.disp_sig IS NULL, tracks.artist, tracks.disp_artist)";
const HAS_COVER: &str = "IIF(tracks.disp_sig IS NULL, tracks.cover_path, tracks.disp_cover) IS NOT NULL";

pub(super) fn serve(store: &OrbisStore, read: UserRead) {
    use super::answer;
    match read {
        UserRead::Summary(q, r) => answer(&r, || summary(store, &q).ok()),
        UserRead::Ids(sources, r) => answer(&r, || ids(store, &sources).ok()),
        UserRead::SmartIds { rules, last, now, reply } => answer(&reply, || smart::ids(store, &rules, &last, now).ok()),
        UserRead::SmartCount { rules, last, now, reply } => answer(&reply, || smart::count(store, &rules, &last, now).ok()),
        UserRead::TopValues(field, n, r) => answer(&r, || top_values(store, field, n).ok()),
    }
}

fn summary(store: &OrbisStore, q: &LibraryQuery) -> Result<SetSummary> {
    let (fw, args) = from_where(q);
    let sql = format!(
        "SELECT COUNT(*), COALESCE(SUM(MAX(tracks.duration, 0.0)), 0.0), COALESCE(SUM(tracks.is_lossy = 0), 0), \
         COALESCE(SUM(tracks.is_dsd = 1 OR tracks.bit_depth >= 24 OR tracks.sample_rate > 48000), 0), COUNT(DISTINCT tracks.album_key){fw}"
    );
    let mut s = store.conn.prepare_cached(&sql)?.query_row(params_from_iter(&args), |r| {
        Ok(SetSummary {
            count: r.get::<_, i64>(0)?.max(0) as u64,
            secs: r.get(1)?,
            lossless: r.get::<_, i64>(2)?.max(0) as u64,
            hires: r.get::<_, i64>(3)?.max(0) as u64,
            albums: r.get::<_, i64>(4)?.max(0) as u64,
            ..SetSummary::default()
        })
    })?;
    if s.count == 0 {
        return Ok(s);
    }
    let sql = format!("SELECT tracks.id, tracks.album_key, {ARTIST}, {HAS_COVER}{fw}{} LIMIT {SCAN_ROWS}", order_by(q));
    let mut stmt = store.conn.prepare_cached(&sql)?;
    let mut rows = stmt.query(params_from_iter(&args))?;
    let (mut seen_albums, mut seen_artists) = (HashSet::new(), HashSet::new());
    let (mut cover_ids, mut first, mut lead) = (Vec::new(), None, None);
    while let Some(r) = rows.next()? {
        let (id, album, artist, cover): (String, Option<String>, Option<String>, bool) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
        if seen_albums.len() < 4 && seen_albums.insert(album.unwrap_or_else(|| id.clone())) {
            cover_ids.push(id.clone());
        }
        let artist = artist.unwrap_or_default();
        if s.artists.len() < 4 && !artist.is_empty() && seen_artists.insert(artist.to_lowercase()) {
            s.artists.push(artist);
        }
        first.get_or_insert_with(|| id.clone());
        if cover && lead.is_none() {
            lead = Some(id);
        }
        if s.artists.len() == 4 && seen_albums.len() == 4 && lead.is_some() {
            break;
        }
    }
    let lead = lead.or(first);
    let wanted: Vec<String> = cover_ids.iter().cloned().chain(lead.clone()).collect();
    let found: Vec<Track> = track_rows(&store.conn, &wanted, "")?;
    let by_id = |id: &String| found.iter().find(|t| &t.id == id).cloned();
    s.covers = cover_ids.iter().filter_map(by_id).collect();
    s.lead = lead.as_ref().and_then(by_id);
    Ok(s)
}

fn ids(store: &OrbisStore, sources: &[IdSource]) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for source in sources {
        match source {
            IdSource::Id(id) => {
                let exists = store.conn.prepare_cached("SELECT 1 FROM tracks WHERE id = ?1 AND visible = 1")?.exists([id])?;
                if exists && seen.insert(id.clone()) {
                    out.push(id.clone());
                }
            }
            IdSource::Query(q) => {
                let (fw, args) = from_where(q);
                let mut stmt = store.conn.prepare_cached(&format!("SELECT tracks.id{fw}{}", order_by(q)))?;
                let mut rows = stmt.query(params_from_iter(&args))?;
                while let Some(r) = rows.next()? {
                    let id: String = r.get(0)?;
                    if seen.insert(id.clone()) {
                        out.push(id);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Up to `n` values of a text field ranked by what the user does with their tracks: plays + 3 per like + stars; a scan
/// of the visible tracks, run only when a preset asks for it.
fn top_values(store: &OrbisStore, field: RuleField, n: usize) -> Result<Vec<String>> {
    let col = match field {
        RuleField::Genre => "tracks.genre".to_owned(),
        _ => ARTIST.to_owned(),
    };
    let sql = format!(
        "SELECT trim({col}) AS k, SUM(tracks.play_count + 3 * (likes.track_id IS NOT NULL) + tracks.rating) AS s \
         FROM tracks LEFT JOIN likes ON likes.track_id = tracks.id WHERE tracks.visible = 1 \
         GROUP BY k HAVING k != '' AND s > 0 ORDER BY s DESC, k ASC LIMIT ?1"
    );
    let mut stmt = store.conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([i64::try_from(n).unwrap_or(i64::MAX)], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use orbis_types::library_query::QuerySort;
    use orbis_types::{PersistedSession, Playlist, StoreWrite};

    fn track(i: usize) -> Track {
        Track {
            id: format!("t{i}"),
            title: format!("T{i}"),
            album: format!("Album {}", i % 6),
            artist: if i.is_multiple_of(5) { String::new() } else { format!("Artist {}", i % 4) },
            genre: "Jazz".into(),
            duration: 10.0,
            sample_rate: if i.is_multiple_of(2) { 96_000 } else { 44_100 },
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: i.is_multiple_of(3),
            is_dsd: false,
            wave: Vec::new(),
            cover_path: (i % 4 == 3).then(|| format!("/c/{i}.jpg").into()),
            audio_path: format!("/x/{i}.flac").into(),
        }
    }

    #[test]
    fn summary_and_ids_match_the_sets_they_describe() {
        let dir = std::env::temp_dir().join(format!("orbis-user-reads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, store, _) = crate::testing::open(&dir, "db.sqlite");
        let tracks: Vec<Track> = (0..60).map(track).collect();
        db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks.clone())).unwrap();
        let songs: Vec<String> = ["t1", "t2", "t1", "gone"].map(String::from).to_vec();
        let session = PersistedSession {
            liked: tracks.iter().skip(3).step_by(4).map(|t| t.id.clone()).collect(),
            playlists: vec![Playlist { key: "p".into(), name: "P".into(), songs, smart: None }],
            ..Default::default()
        };
        db.store(StoreWrite::Session(Box::new(session))).unwrap();

        let playlist = LibraryQuery { playlist: Some("p".into()), sort: QuerySort::Index, ..Default::default() };
        let s = summary(&store, &playlist).unwrap();
        assert_eq!((s.count, s.albums), (3, 2), "t1 twice, t2 once; the song without a track is not counted");
        assert_eq!(s.secs, 30.0);
        assert_eq!(s.lossless, tracks[1..=2].iter().chain([&tracks[1]]).filter(|t| !t.is_lossy).count() as u64);
        assert_eq!(s.covers.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
        assert_eq!(s.artists, ["Artist 1", "Artist 2"]);

        let liked = LibraryQuery { liked_only: true, liked_order: true, sort: QuerySort::Index, ..Default::default() };
        let s = summary(&store, &liked).unwrap();
        assert_eq!(s.count, 15);
        assert_eq!(s.lead.as_ref().map(|t| t.cover_path.is_some()), Some(true), "the lead is the first track with a cover");

        let got = ids(&store, &[IdSource::Id("t9".into()), IdSource::Query(playlist), IdSource::Id("t1".into()), IdSource::Id("nope".into())]).unwrap();
        assert_eq!(got, ["t9", "t1", "t2"], "each track once, in source order, unknown ids dropped");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
