//! Track-list questions answered in SQL over the display mirror (`catalog::sync_display`), with the same result and
//! tie order as the UI's in-memory `TracksViewState::visible_indices`.

use anyhow::Result;
use orbis_types::catalog_keys::{contains_ci, sort_key};
use orbis_types::library_query::{GroupKind, GroupRow, LibraryQuery, QuerySort};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

/// `contains_ci(hay, needle_lower)`: the UI's column-search match, usable in SQL.
pub(crate) fn register_functions(conn: &Connection) -> Result<()> {
    conn.create_scalar_function("contains_ci", 2, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let hay = ctx.get_raw(0).as_str_or_null()?.unwrap_or("");
        let needle = ctx.get_raw(1).as_str_or_null()?.unwrap_or("");
        Ok(contains_ci(hay, needle))
    })?;
    conn.create_scalar_function("sort_key", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        Ok(sort_key(ctx.get_raw(0).as_str_or_null()?.unwrap_or("")))
    })?;
    Ok(())
}

/// `FROM … WHERE …` and its parameters for `q`.
fn from_where(q: &LibraryQuery) -> (String, Vec<Value>) {
    let mut sql = String::from(" FROM tracks");
    if q.sort == QuerySort::Index && q.liked_order {
        sql.push_str(" LEFT JOIN likes ON likes.track_id = tracks.id");
    }
    sql.push_str(" WHERE tracks.visible = 1");
    let mut args: Vec<Value> = Vec::new();
    let mut push = |sql: &mut String, clause: &str, arg: Option<Value>| {
        sql.push_str(" AND ");
        sql.push_str(clause);
        args.extend(arg);
    };
    if q.liked_only {
        push(&mut sql, "tracks.id IN (SELECT track_id FROM likes)", None);
    }
    if let Some(k) = &q.artist_key {
        push(&mut sql, "tracks.artist_key = ?", Some(k.clone().into()));
    }
    if let Some(k) = &q.album_key {
        push(&mut sql, "tracks.album_key = ?", Some(k.clone().into()));
    }
    if q.local_only {
        // Like `group_genres`: only once the library has local tracks at all.
        push(&mut sql, "(tracks.id LIKE 'local-%' OR NOT EXISTS (SELECT 1 FROM tracks t2 WHERE t2.visible = 1 AND t2.id LIKE 'local-%'))", None);
    }
    match q.focus_format.as_deref() {
        Some("lossless") => push(&mut sql, "tracks.is_lossy = 0", None),
        Some("hires") => push(&mut sql, "(tracks.sample_rate >= 88200 OR tracks.bit_depth >= 24 OR tracks.is_dsd = 1)", None),
        Some(f) => push(&mut sql, "lower(tracks.format) = lower(?)", Some(f.to_string().into())),
        None => {}
    }
    if let Some(g) = &q.focus_genre {
        push(&mut sql, "tracks.genre_resolved = ? COLLATE NOCASE", Some(g.clone().into()));
    }
    if q.min_rating > 0 {
        push(&mut sql, "tracks.rating >= ?", Some(i64::from(q.min_rating).into()));
    }
    for (col, needle) in [("disp_title", &q.title_q), ("disp_artist", &q.artist_q), ("disp_album", &q.album_q)] {
        if !needle.is_empty() {
            push(&mut sql, &format!("contains_ci(tracks.{col}, ?)"), Some(needle.clone().into()));
        }
    }
    (sql, args)
}

/// The UI's `cmp_rows`: the sort key (flipped when descending), then "#" order ascending.
fn order_by(q: &LibraryQuery) -> String {
    let (d, r) = if q.asc { ("ASC", "DESC") } else { ("DESC", "ASC") };
    let key = match q.sort {
        QuerySort::Index if q.liked_order => format!("likes.liked_at {r}"),
        QuerySort::Index => format!("tracks.lib_order {d}"),
        QuerySort::Title => format!("tracks.title_sort {d}"),
        QuerySort::Duration => format!("tracks.duration {d}"),
        QuerySort::Artist => format!("tracks.artist_sort {d}, tracks.album_sort {d}, tracks.title_sort {d}"),
        QuerySort::Album => format!("tracks.album_sort {d}, tracks.title_sort {d}"),
        QuerySort::Format => format!("lower(tracks.format) {d}, tracks.sample_rate {r}, tracks.bit_depth {r}"),
        QuerySort::Genre => format!("tracks.genre_sort {d}, tracks.title_sort {d}"),
        // Unrated stays last both ways; the first click (asc) puts the highest rating on top.
        QuerySort::Rating => format!("(tracks.rating = 0) ASC, tracks.rating {r}"),
        QuerySort::Plays => format!("tracks.play_count {r}"),
    };
    format!(" ORDER BY {key}, tracks.lib_order ASC")
}

pub(crate) fn count(conn: &Connection, q: &LibraryQuery) -> Result<u64> {
    let (fw, args) = from_where(q);
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*){fw}"))?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n as u64)
}

pub(crate) fn ids(conn: &Connection, q: &LibraryQuery, offset: u64, limit: u64) -> Result<Vec<String>> {
    let (fw, mut args) = from_where(q);
    args.push(i64::try_from(limit).unwrap_or(-1).into());
    args.push(i64::try_from(offset).unwrap_or(i64::MAX).into());
    let sql = format!("SELECT tracks.id{fw}{} LIMIT ? OFFSET ?", order_by(q));
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn position(conn: &Connection, q: &LibraryQuery, id: &str) -> Result<Option<u64>> {
    let (fw, mut args) = from_where(q);
    args.push(id.to_string().into());
    let sql = format!("SELECT pos FROM (SELECT tracks.id AS id, ROW_NUMBER() OVER ({}) - 1 AS pos{fw}) WHERE id = ?", order_by(q).trim_start());
    let pos: Option<i64> = conn
        .prepare_cached(&sql)?
        .query_row(params_from_iter(args), |r| r.get(0))
        .map(Some)
        .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })?;
    Ok(pos.map(|p| p as u64))
}

/// Visible rows of one grid: `(key expression, shown name, album count, row filter)`, matching the UI groupers
/// (`artist_index_groups`, `genre_index_groups`, `album_index_groups`).
fn group_parts(kind: GroupKind) -> (&'static str, &'static str, &'static str, &'static str) {
    const LOCAL_RULE: &str = "(t.id LIKE 'local-%' OR NOT EXISTS (SELECT 1 FROM tracks t2 WHERE t2.visible = 1 AND t2.id LIKE 'local-%'))";
    match kind {
        GroupKind::Artist => (
            "t.artist_key",
            "CASE WHEN trim(f.disp_artist) = '' THEN 'Unknown Artist' ELSE trim(f.disp_artist) END",
            "COUNT(DISTINCT t.album_key)",
            "1",
        ),
        GroupKind::Genre => ("t.genre_sort", "f.genre_resolved", "COUNT(DISTINCT CASE WHEN t.has_album = 1 THEN t.album_key END)", LOCAL_RULE),
        GroupKind::Album => ("t.album_key", "f.disp_album", "1", "t.has_album = 1"),
    }
}

pub(crate) fn group_count(conn: &Connection, kind: GroupKind) -> Result<u64> {
    let (key, _, _, filter) = group_parts(kind);
    let sql = format!("SELECT COUNT(DISTINCT {key}) FROM tracks t WHERE t.visible = 1 AND {filter}");
    let n: i64 = conn.prepare_cached(&sql)?.query_row([], |r| r.get(0))?;
    Ok(n as u64)
}

/// Groups by name (`sort_key`), ties by first appearance; the lead is the first track with a cover, else the first.
pub(crate) fn groups(conn: &Connection, kind: GroupKind, offset: u64, limit: u64) -> Result<Vec<GroupRow>> {
    let (key, name, albums, filter) = group_parts(kind);
    let sql = format!(
        "SELECT g.key, {name} AS name, g.n, g.albums, \
           COALESCE((SELECT t.id FROM tracks t WHERE t.visible = 1 AND {filter} AND {key} = g.key AND t.disp_cover IS NOT NULL \
                     ORDER BY t.lib_order LIMIT 1), f.id) \
         FROM (SELECT {key} AS key, COUNT(*) AS n, {albums} AS albums, MIN(t.lib_order) AS first \
               FROM tracks t WHERE t.visible = 1 AND {filter} GROUP BY {key}) g \
         JOIN tracks f ON f.visible = 1 AND f.lib_order = g.first \
         ORDER BY sort_key(name), g.first LIMIT ? OFFSET ?"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(
        [i64::try_from(limit).unwrap_or(-1), i64::try_from(offset).unwrap_or(i64::MAX)],
        |r| Ok(GroupRow { key: r.get(0)?, name: r.get(1)?, track_count: r.get::<_, i64>(2)? as u64, album_count: r.get::<_, i64>(3)? as u64, lead_id: r.get(4)? }),
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
