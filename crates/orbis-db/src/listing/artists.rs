//! The Artists page's grid as a listing: one card per artist (`GroupKind::Artist`), kept by "has a liked track" and
//! a text filter, sorted by name, albums, tracks, best format or rating.
// shortcut: every page, anchor scan and count re-groups the visible tracks (one pass over the covering `idx_cards_artist`);
// the format sort and the text filter read each track row for the columns that index lacks (quality, genre, album name).
// Add a maintained artists table if they miss 100 ms at 1M.

use super::Order;
use crate::Result;
use crate::library_query::{GROUP_KEYS, group_count, group_parts, order_clause};
use crate::queue_store::QueueEntry;
use orbis_types::artist_view::{ArtistQuery, ArtistSort};
use orbis_types::library_query::GroupKind;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

/// A track's quality as one integer that orders like `(lossless, sample rate, bit depth)`.
const QUALITY: &str = "(1 - COALESCE(t.is_lossy, 0)) * 1099511627776 + COALESCE(t.sample_rate, 0) * 256 + COALESCE(t.bit_depth, 0)";
/// Names tie-break like the grid's name order: by sort key, then first appearance (unique).
const NAME: [(&str, bool); 2] = GROUP_KEYS;

/// The sort keys `(expression, descending)` over a card's columns; the last is unique.
fn keys(sort: ArtistSort) -> Vec<(&'static str, bool)> {
    let lead: &[(&str, bool)] = match sort {
        ArtistSort::ByName => &[],
        ArtistSort::ByAlbums => &[("g.albums", true), ("g.n", true)],
        ArtistSort::ByTracks => &[("g.n", true), ("g.albums", true)],
        ArtistSort::ByFormat => &[("g.best", true)],
        // Unrated last; the rating column is 0 for them.
        ArtistSort::ByRating => &[("(g.rating = 0)", false), ("g.rating", true)],
    };
    lead.iter().chain(&NAME).copied().collect()
}

/// `SELECT artist_key AS key{columns}` over the artists `q` keeps, and its arguments. Whether an artist is kept is
/// decided per artist, so the counts still cover all its tracks.
fn grouped(q: &ArtistQuery, columns: &str) -> (String, Vec<Value>) {
    let mut kept = String::new();
    let mut args = Vec::new();
    if q.fav_only {
        // The artists of the liked tracks: a lookup per like, not a read of every track.
        kept.push_str(" AND t.artist_key IN (SELECT k.artist_key FROM likes l CROSS JOIN tracks k ON k.id = l.track_id WHERE k.visible = 1)");
    }
    crate::library_query::push_track_focus(&mut kept, &mut args, "t", q.focus_format.as_deref(), q.focus_genre.as_deref());
    let needle = q.filter.trim().to_lowercase();
    let having = if needle.is_empty() {
        ""
    } else {
        args.extend(std::iter::repeat_n(Value::from(needle), 3));
        " HAVING MAX(contains_ci(t.artist_key, ?) OR contains_ci(t.genre_resolved, ?) OR contains_ci(COALESCE(t.disp_album, t.album), ?)) = 1"
    };
    (format!("SELECT t.artist_key AS key{columns} FROM tracks t WHERE t.visible = 1{kept} GROUP BY t.artist_key{having}"), args)
}

pub(super) fn order(q: &ArtistQuery) -> Order {
    // Only the format sort reads the quality columns, which the covering index does not hold.
    let best = if q.sort == ArtistSort::ByFormat { format!(", MAX({QUALITY}) AS best") } else { String::new() };
    let (grouped, mut args) = grouped(q, &format!(", COUNT(*) AS n, COUNT(DISTINCT t.album_key) AS albums, MIN(t.lib_order) AS first{best}"));
    let (_, name, _, _) = group_parts(GroupKind::Artist);
    let best = if best.is_empty() { "" } else { ", s.best" };
    let rating_filter = if q.min_rating > 0 {
        args.push(Value::from(i64::from(q.min_rating)));
        " AND g.rating >= ?"
    } else {
        ""
    };
    let from_where = format!(
        " FROM (SELECT s.key, {name} AS name, s.n, s.albums, s.first{best}, f.id AS fid, \
                 COALESCE((SELECT value FROM ratings WHERE key = 'ar:' || s.key), 0) AS rating \
           FROM ({grouped}) s CROSS JOIN tracks f ON f.visible = 1 AND f.lib_order = s.first) g WHERE 1{rating_filter}"
    );
    Order { from_where, args, keys: keys(q.sort) }
}

/// How many artists `q` keeps.
pub(super) fn count(conn: &Connection, q: &ArtistQuery) -> Result<u64> {
    if !q.fav_only && q.filter.trim().is_empty() && q.focus_format.is_none() && q.focus_genre.is_none() && q.min_rating == 0 {
        return group_count(conn, GroupKind::Artist);
    }
    if q.min_rating > 0 {
        let Order { from_where, args, .. } = order(q);
        let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*){from_where}"))?.query_row(params_from_iter(args), |r| r.get(0))?;
        return Ok(n as u64);
    }
    let (grouped, args) = grouped(q, "");
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*) FROM ({grouped})"))?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n as u64)
}

/// The tracks of the artists `q` keeps as queue rows, artist by artist in the grid's order and each artist in library
/// order, keeping those whose id `keep` accepts (what Play freezes into the queue).
pub(crate) fn fill_entries(conn: &Connection, q: &ArtistQuery, mut keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
    let Order { from_where, args, mut keys } = order(q);
    keys.push(("t.lib_order", false));
    let sql = format!(
        "SELECT t.id, t.rowid, COALESCE(t.duration, 0.0) FROM (SELECT g.*{from_where}) g \
         CROSS JOIN tracks t ON t.artist_key = g.key AND t.visible = 1{}",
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
mod tests;
