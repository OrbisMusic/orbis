//! The Albums page's grid as a listing: one row per album edition (`album_key`) of the visible tracks, read as its
//! lead track (the first with a cover, else the first, like the old cards), kept by "has a liked track" and a text
//! match on the lead, in the page's seven orders.
// shortcut: every page, anchor scan and count re-groups the visible tracks (one pass over the album-key index) and
// sorts the albums; add a maintained albums table if the grid misses 100 ms at 1M.

use super::Order;
use crate::Result;
use crate::library_query::order_clause;
use crate::queue_store::QueueEntry;
use orbis_types::library_query::{AlbumQuery, AlbumSort};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

/// The sort keys `(expression, descending)` over a card's columns; `g.first` ("#" of the album's first track) is
/// unique and keeps ties in first-seen order, as the old stable sorts did.
fn keys(sort: AlbumSort) -> Vec<(&'static str, bool)> {
    const ALBUM: (&str, bool) = ("sort_key(g.album)", false);
    const ARTIST: (&str, bool) = ("sort_key(g.artist)", false);
    let lead: &[(&str, bool)] = match sort {
        // Newest first: the album's oldest catalog row.
        AlbumSort::ByAdded => &[("g.added", true)],
        // Newest release first; albums without a year go last.
        AlbumSort::ByRelease => &[("COALESCE(g.year, -1)", true), ALBUM],
        AlbumSort::ByArtist => &[ARTIST, ALBUM],
        AlbumSort::ByTitle => &[ALBUM, ARTIST],
        AlbumSort::ByTracks => &[("g.n", true), ALBUM],
        AlbumSort::ByFormat => &[("g.is_lossy", false), ("g.sample_rate", true), ("g.bit_depth", true), ALBUM],
        // Unrated last; the rating column is 0 for them.
        AlbumSort::ByRating => &[("(g.rating = 0)", false), ("g.rating", true), ALBUM],
    };
    lead.iter().copied().chain([("g.first", false)]).collect()
}

/// `FROM … WHERE …` over the cards `q` keeps (`g.key`, `g.lid` the lead's id, `g.album`, `g.artist` its shown names,
/// `g.first`, `g.n`, `g.added`, `g.year`, `g.rating` and the lead's format columns), and its arguments.
fn cards(q: &AlbumQuery) -> (String, Vec<Value>) {
    let liked = if q.fav_only { " HAVING MAX(t.id IN (SELECT track_id FROM likes)) = 1" } else { "" };
    let mut inner_where = String::from("t.visible = 1 AND t.has_album = 1");
    let mut args = Vec::new();
    crate::library_query::push_track_focus(&mut inner_where, &mut args, "t", q.focus_format.as_deref(), q.focus_genre.as_deref());
    let mut sql = format!(
        " FROM (SELECT s.key, s.first, s.n, s.added, s.year, l.id AS lid, l.disp_album AS album, l.disp_artist AS artist, l.genre, l.format, \
                 l.is_lossy, l.sample_rate, l.bit_depth, COALESCE((SELECT value FROM ratings WHERE key = 'al:' || s.key), 0) AS rating \
           FROM (SELECT t.album_key AS key, COUNT(*) AS n, MIN(t.lib_order) AS first, MIN(t.rowid) AS added, MAX(t.year) AS year, \
                   COALESCE(MIN(CASE WHEN t.disp_cover IS NOT NULL THEN t.lib_order END), MIN(t.lib_order)) AS lead_order \
                 FROM tracks t WHERE {inner_where} GROUP BY t.album_key{liked}) s \
           CROSS JOIN tracks l ON l.visible = 1 AND l.lib_order = s.lead_order) g WHERE 1"
    );
    if q.min_rating > 0 {
        sql.push_str(" AND g.rating >= ?");
        args.push(Value::from(i64::from(q.min_rating)));
    }
    let needle = q.query.trim().to_lowercase();
    if !needle.is_empty() {
        sql.push_str(" AND (contains_ci(g.album, ?) OR contains_ci(g.artist, ?) OR contains_ci(g.genre, ?) OR contains_ci(g.format, ?))");
        args.extend(std::iter::repeat_n(Value::from(needle), 4));
    }
    (sql, args)
}

pub(super) fn order(q: &AlbumQuery) -> Order {
    let (from_where, args) = cards(q);
    Order { from_where, args, keys: keys(q.sort) }
}

/// How many albums `q` keeps.
pub(super) fn count(conn: &Connection, q: &AlbumQuery) -> Result<u64> {
    let (from_where, args) = cards(q);
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*){from_where}"))?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n as u64)
}

/// The tracks of the albums `q` keeps as queue rows, album by album in the grid's order and each album in library
/// order, keeping those whose id `keep` accepts (what the grid's Play freezes into the queue).
pub(crate) fn fill_entries(conn: &Connection, q: &AlbumQuery, mut keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
    let Order { from_where, args, mut keys } = order(q);
    keys.push(("t.lib_order", false));
    let sql = format!(
        "SELECT t.id, t.rowid, COALESCE(t.duration, 0.0) FROM (SELECT g.*{from_where}) g \
         CROSS JOIN tracks t ON t.album_key = g.key AND t.visible = 1 AND t.has_album = 1{}",
        order_clause(&keys)
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let mut rows = stmt.query(params_from_iter(args))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        if keep(r.get::<_, String>(0)?.as_str()) {
            out.push(QueueEntry { row: r.get(1)?, dur: r.get::<_, f64>(2)? as f32 });
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{AlbumQuery, AlbumSort, order};

    const SORTS: [AlbumSort; 7] =
        [AlbumSort::ByAdded, AlbumSort::ByRelease, AlbumSort::ByArtist, AlbumSort::ByTitle, AlbumSort::ByTracks, AlbumSort::ByFormat, AlbumSort::ByRating];

    /// Each card's lead is one seek on the "#" index, never a scan per album. Grouping the visible tracks and sorting
    /// the albums is one pass by design (see the shortcut at the top).
    #[test]
    fn album_leads_are_seeks() {
        let dir = std::env::temp_dir().join(format!("orbis-albums-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
        let tracks: Vec<orbis_types::Track> = (0..400)
            .map(|i| orbis_types::Track {
                id: format!("t{i}"),
                title: format!("T{i}"),
                album: format!("Album {}", i % 37),
                artist: format!("Artist {}", i % 11),
                genre: "Jazz".into(),
                duration: 60.0,
                sample_rate: 44_100,
                bit_depth: 16,
                format: "FLAC".into(),
                is_lossy: false,
                is_dsd: false,
                wave: Vec::new(),
                cover_path: (i % 3 == 0).then(|| format!("/covers/{i}.jpg").into()),
                audio_path: format!("/music/{i}.flac").into(),
            })
            .collect();
        db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks)).unwrap();
        raw.execute_batch("ANALYZE").unwrap();
        for sort in SORTS {
            for (fav_only, query) in [(false, ""), (true, "album 1")] {
                let o = order(&AlbumQuery { fav_only, query: query.into(), sort, ..Default::default() });
                for sql in o.statements("g.lid").into_iter().chain(o.statements(&o.key_columns())) {
                    let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
                    let mut rows = stmt.raw_query();
                    while let Some(row) = rows.next().unwrap() {
                        let detail: String = row.get(3).unwrap();
                        assert!(!detail.starts_with("SCAN l"), "{sort:?}: {detail}\n{sql}");
                    }
                }
            }
        }
        drop(raw);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn album_focus_filters_format_genre_and_rating() {
        let dir = std::env::temp_dir().join(format!("orbis-album-focus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
        let tracks: Vec<orbis_types::Track> = (0..4)
            .map(|i| orbis_types::Track {
                id: format!("local-f{i}"),
                title: format!("T {i}"),
                artist: "A".into(),
                album: format!("Al {i}"),
                genre: if i < 2 { "Jazz".into() } else { "Rock".into() },
                duration: 60.0,
                sample_rate: if i == 0 { 96_000 } else { 44_100 },
                bit_depth: if i == 0 { 24 } else { 16 },
                format: if i == 3 { "MP3".into() } else { "FLAC".into() },
                is_lossy: i == 3,
                is_dsd: false,
                wave: Vec::new(),
                cover_path: None,
                audio_path: format!("/m/{i}.flac").into(),
            })
            .collect();
        db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
        db.sync_display(std::sync::Arc::new(tracks)).unwrap();
        let key: String = raw.query_row("SELECT album_key FROM tracks WHERE id = 'local-f0'", [], |r| r.get(0)).unwrap();
        raw.execute("INSERT INTO ratings (key, value) VALUES (?1, 5)", [format!("al:{key}")]).unwrap();
        assert_eq!(super::count(&raw, &AlbumQuery { focus_format: Some("hires".into()), ..Default::default() }).unwrap(), 1);
        assert_eq!(super::count(&raw, &AlbumQuery { focus_genre: Some("jazz".into()), ..Default::default() }).unwrap(), 2);
        assert_eq!(super::count(&raw, &AlbumQuery { min_rating: 4, ..Default::default() }).unwrap(), 1);
        drop(raw);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
