//! Track-list questions answered in SQL over the display mirror (`catalog::sync_display`), with the same result and
//! tie order as the UI's in-memory `TracksViewState::visible_indices`.

use crate::Result;
use orbis_types::catalog_keys::{contains_ci, sort_key};
use orbis_types::classical_view::catalog_hit;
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
    conn.create_scalar_function("catalog_hit", 2, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        let hay = ctx.get_raw(0).as_str_or_null()?.unwrap_or("");
        let needle = ctx.get_raw(1).as_str_or_null()?.unwrap_or("");
        Ok(catalog_hit(hay, needle))
    })?;
    conn.create_scalar_function("sort_key", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, |ctx| {
        Ok(sort_key(ctx.get_raw(0).as_str_or_null()?.unwrap_or("")))
    })?;
    Ok(())
}

/// `FROM … WHERE …` and its parameters for `q`.
pub(crate) fn from_where(q: &LibraryQuery) -> (String, Vec<Value>) {
    let mut sql = String::from(" FROM tracks");
    if q.sort == QuerySort::Index && q.liked_order {
        // `liked_order` lists liked tracks only; `likes` stays the outer loop so its `liked_at` index drives the order.
        sql = String::from(" FROM likes INDEXED BY idx_likes_liked_at CROSS JOIN tracks ON tracks.id = likes.track_id");
    }
    if q.playlist.is_some() {
        // A playlist's rows: `playlist_items` stays the outer loop, so its primary key `(playlist_key, slot)` drives "#".
        sql = String::from(" FROM playlist_items p CROSS JOIN tracks ON tracks.id = p.track_id");
    }
    sql.push_str(" WHERE tracks.visible = 1");
    let mut args: Vec<Value> = Vec::new();
    let mut push = |sql: &mut String, clause: &str, arg: Option<Value>| {
        sql.push_str(" AND ");
        sql.push_str(clause);
        args.extend(arg);
    };
    if let Some(key) = &q.playlist {
        push(&mut sql, "p.playlist_key = ?", Some(key.clone().into()));
    }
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
        // `genre_sort` is the case-folded genre: the same key the genre cards group on, and `list_genre_asc` seeks it.
        push(&mut sql, "tracks.genre_sort = sort_key(?)", Some(g.clone().into()));
    }
    if q.min_rating > 0 {
        push(&mut sql, "tracks.rating >= ?", Some(i64::from(q.min_rating).into()));
    }
    for (col, needle) in [("disp_title", &q.title_q), ("disp_artist", &q.artist_q), ("disp_album", &q.album_q)] {
        if needle.chars().count() >= 3 {
            // Trigram prefilter keeps large libraries fast; contains_ci stays the exact check.
            let phrase = format!("\"{}\"", needle.replace('"', "\"\""));
            push(&mut sql, &format!("tracks.rowid IN (SELECT rowid FROM tracks_fts WHERE {col} MATCH ?)"), Some(phrase.into()));
        }
        if !needle.is_empty() {
            push(&mut sql, &format!("contains_ci(tracks.{col}, ?)"), Some(needle.clone().into()));
        }
    }
    if !q.any_q.is_empty() {
        sql.push_str(&format!(" AND {}", crate::listing::search::ANY_Q));
        args.extend(std::iter::repeat_n(Value::from(q.any_q.clone()), 4));
    }
    (sql, args)
}

/// The UI's `cmp_rows` as `(expression, descending)`: the sort key (flipped when descending), then "#" order
/// ascending. The last key is unique among visible rows, which keyset pages (`listing`) rely on.
pub(crate) fn sort_keys(q: &LibraryQuery) -> Vec<(&'static str, bool)> {
    let d = !q.asc;
    // A playlist's last key is its slot: the same track can sit in it twice, so `lib_order` is not unique there.
    let unique = if q.playlist.is_some() { "p.slot" } else { "tracks.lib_order" };
    let mut keys = match q.sort {
        QuerySort::Index if q.playlist.is_some() => return vec![("p.slot", d)],
        QuerySort::Index if q.liked_order => return vec![("likes.liked_at", q.asc)],
        QuerySort::Index => return vec![("tracks.lib_order", d)],
        QuerySort::Title => vec![("tracks.title_sort", d)],
        QuerySort::Duration => vec![("tracks.duration", d)],
        QuerySort::Artist => vec![("tracks.artist_sort", d), ("tracks.album_sort", d), ("tracks.title_sort", d)],
        QuerySort::Album => vec![("tracks.album_sort", d), ("tracks.title_sort", d)],
        QuerySort::Format => vec![("lower(tracks.format)", d), ("tracks.sample_rate", !d), ("tracks.bit_depth", !d)],
        QuerySort::Genre => vec![("tracks.genre_sort", d), ("tracks.title_sort", d)],
        // Unrated stays last both ways; the first click (asc) puts the highest rating on top.
        QuerySort::Rating => vec![("(tracks.rating = 0)", false), ("tracks.rating", !d)],
        QuerySort::Plays => vec![("tracks.play_count", !d)],
    };
    keys.push((unique, false));
    keys
}

/// `" ORDER BY a ASC, b DESC"` for `keys`.
pub(crate) fn order_clause(keys: &[(&str, bool)]) -> String {
    let parts: Vec<String> = keys.iter().map(|(e, desc)| format!("{e} {}", if *desc { "DESC" } else { "ASC" })).collect();
    format!(" ORDER BY {}", parts.join(", "))
}

pub(crate) fn order_by(q: &LibraryQuery) -> String {
    order_clause(&sort_keys(q))
}

pub(crate) fn count(conn: &Connection, q: &LibraryQuery) -> Result<u64> {
    let (fw, args) = from_where(q);
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*){fw}"))?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n as u64)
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
pub(crate) fn group_parts(kind: GroupKind) -> (&'static str, &'static str, &'static str, &'static str) {
    const LOCAL_RULE: &str = "(t.id LIKE 'local-%' OR NOT EXISTS (SELECT 1 FROM tracks t2 WHERE t2.visible = 1 AND t2.id LIKE 'local-%'))";
    match kind {
        GroupKind::Artist => {
            ("t.artist_key", "CASE WHEN trim(f.disp_artist) = '' THEN 'Unknown Artist' ELSE trim(f.disp_artist) END", "COUNT(DISTINCT t.album_key)", "1")
        }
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

/// Grid cards ordered by name (`sort_key`), ties by first appearance: `(expression, descending)` like `sort_keys`.
pub(crate) const GROUP_KEYS: [(&str, bool); 2] = [("sort_key(g.name)", false), ("g.first", false)];

/// `FROM … WHERE 1` over one grid's cards (`g.key`, `g.name`, `g.n`, `g.albums`, `g.first`, `g.fid`). `CROSS JOIN`
/// keeps the grouped rows the outer loop: with `f` outside, the grouping re-ran once per track.
/// shortcut: every page and anchor scan re-groups the visible tracks (one pass over the kind's covering `idx_cards_*`
/// index, no track row read), upgrade to a maintained cards table if grid pages miss 100 ms at 1M.
pub(crate) fn groups_from(kind: GroupKind) -> String {
    let (key, name, albums, filter) = group_parts(kind);
    format!(
        " FROM (SELECT s.key, {name} AS name, s.n, s.albums, s.first, f.id AS fid \
           FROM (SELECT {key} AS key, COUNT(*) AS n, {albums} AS albums, MIN(t.lib_order) AS first \
                 FROM tracks t WHERE t.visible = 1 AND {filter} GROUP BY {key}) s \
           CROSS JOIN tracks f ON f.visible = 1 AND f.lib_order = s.first) g WHERE 1"
    )
}

/// The columns of a `GroupRow`; the lead is the first track with a cover, else the first. It walks the group's
/// `idx_cards_*` entries in "#" order and stops at the first cover.
pub(crate) fn group_select(kind: GroupKind) -> String {
    let (key, _, _, filter) = group_parts(kind);
    format!(
        "g.key, g.name, g.n, g.albums, COALESCE((SELECT t.id FROM tracks t WHERE t.visible = 1 AND {filter} AND {key} = g.key \
           AND t.disp_cover IS NOT NULL ORDER BY t.lib_order LIMIT 1), g.fid)"
    )
}

pub(crate) fn group_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<GroupRow> {
    Ok(GroupRow { key: r.get(0)?, name: r.get(1)?, track_count: r.get::<_, i64>(2)? as u64, album_count: r.get::<_, i64>(3)? as u64, lead_id: r.get(4)? })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::OrbisStore;
    use orbis_types::Track;
    use orbis_types::catalog_keys::contains_ci;
    use orbis_types::library_query::{LibraryQuery, QuerySort};

    fn track(id: &str, title: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            album: "A".into(),
            artist: "X".into(),
            genre: "Jazz".into(),
            duration: 1.0,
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

    fn store(tag: &str, tracks: &[Track]) -> (OrbisStore, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orbis-lq-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (_db, s, _) = crate::testing::open(&dir, "db.sqlite");
        let mut w = crate::testing::RawWriter::open(&dir.join("db.sqlite"));
        w.store(orbis_types::StoreWrite::UserTracks(tracks.to_vec())).unwrap();
        w.sync_display(tracks).unwrap();
        (s, dir)
    }

    fn titled(s: &OrbisStore, needle: &str) -> Vec<String> {
        let q = LibraryQuery { title_q: needle.into(), sort: QuerySort::Index, ..Default::default() };
        let id = s.open_listing(&orbis_types::library_query::Listing::Tracks(q)).unwrap().id;
        s.track_page(id, 0).unwrap()
    }

    #[test]
    fn search_matches_contains_ci_for_short_and_unicode_queries() {
        let titles = ["Đồi Cỏ Non", "Hương Sen", "Ngủ ngon", "ab", "NG"];
        let tracks: Vec<Track> = titles.iter().enumerate().map(|(i, t)| track(&format!("t{i}"), t)).collect();
        let (s, dir) = store("fts-search", &tracks);
        for needle in ["ng", "đồi", "cỏ n", "sen", "a", "ngủ ng", "ồi c"] {
            let want: Vec<String> = tracks.iter().filter(|t| contains_ci(&t.title, needle)).map(|t| t.id.clone()).collect();
            assert_eq!(titled(&s, needle), want, "{needle}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fts_follows_display_changes() {
        let tracks = vec![track("a", "Blue in Green"), track("b", "So What")];
        let (s, dir) = store("fts-follow", &tracks);
        assert_eq!(titled(&s, "green"), ["a"]);
        crate::testing::RawWriter::open(&dir.join("db.sqlite")).sync_display(&[track("a", "Flamenco Sketches"), tracks[1].clone()]).unwrap();
        assert!(titled(&s, "green").is_empty());
        assert_eq!(titled(&s, "sketch"), ["a"]);
        let fts_rows: i64 = s.conn.query_row("SELECT COUNT(*) FROM tracks_fts", [], |r| r.get(0)).unwrap();
        assert_eq!(fts_rows, 2, "one index row per track, the old title deleted");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
