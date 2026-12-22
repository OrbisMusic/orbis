//! The Compositions list as a listing: one row per work or normalised title (`track_works.key`), kept by "has a liked
//! track or is a liked work" and a text filter, sorted by title or number of recordings.
// shortcut: like `composers`, every page, anchor scan and count re-groups the rows of `track_works`; a row's composer and
// length are read per row of the page (the lead's, and one recording's tracks); add them to `track_works` if pages miss
// 100 ms at 1M.

use super::Order;
use super::classical::{kept, lead};
use crate::Result;
use crate::library_query::order_clause;
use crate::queue_store::QueueEntry;
use orbis_types::catalog_keys::fisher_yates_shuffle;
use orbis_types::classical_view::{ClassicalQuery, ClassicalSort, WorkRow, catalog_query};
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};
use std::collections::BTreeMap;

const TABLE: &str = "track_works";

/// `SELECT w.key AS key{columns}` over the works `q` keeps. Whether a work is kept is decided per work, so the counts
/// still cover all its kept tracks.
fn grouped(q: &ClassicalQuery, columns: &str) -> (String, Vec<Value>) {
    let mut args = Vec::new();
    let mut having: Vec<String> = Vec::new();
    if q.fav_only {
        having.push("(w.key IN (SELECT value FROM json_each(?)) OR MAX(EXISTS (SELECT 1 FROM likes l WHERE l.track_id = t.id)) = 1)".into());
        args.push(Value::from(serde_json::to_string(&q.liked_works).unwrap_or_else(|_| "[]".into())));
    }
    let needle = q.filter.trim().to_lowercase();
    if !needle.is_empty() {
        // Title, composer or any performer; a catalogue number ("op 92", "bwv1007") also matches in the tag or the title.
        let mut hit = String::from("instr(w.sort, ?) > 0 OR instr(w.composer_lc, ?) > 0 OR contains_ci(COALESCE(t.disp_artist, t.artist), ?)");
        args.extend(std::iter::repeat_n(Value::from(needle.clone()), 3));
        if let Some(cat) = catalog_query(&needle) {
            hit.push_str(" OR catalog_hit(w.cat_norm, ?) OR catalog_hit(w.title_norm, ?)");
            args.extend(std::iter::repeat_n(Value::from(cat), 2));
        }
        having.push(format!("MAX({hit}) = 1"));
    }
    let having = if having.is_empty() { String::new() } else { format!(" HAVING {}", having.join(" AND ")) };
    (format!("SELECT w.key AS key{columns} FROM {TABLE} w CROSS JOIN tracks t ON t.id = w.track_id WHERE {} GROUP BY w.key{having}", kept(q)), args)
}

pub(super) fn order(q: &ClassicalQuery) -> Order {
    let (grouped, args) = grouped(q, ", COUNT(*) AS n, COUNT(DISTINCT w.rec_key) AS recs, MIN(t.lib_order) AS first");
    // Title, catalogue number and first recording are the first kept track's.
    let from_where = format!(
        " FROM (SELECT s.key, fw.title AS title, fw.sort AS sort, fw.catalog AS catalog, fw.rec_key AS frec, s.n, s.recs, s.first, f.id AS fid \
           FROM ({grouped}) s CROSS JOIN tracks f ON f.visible = 1 AND f.lib_order = s.first CROSS JOIN {TABLE} fw ON fw.track_id = f.id) g WHERE 1"
    );
    let keys = match q.sort {
        ClassicalSort::ByName => vec![("g.sort", false), ("g.first", false)],
        ClassicalSort::ByCount => vec![("g.recs", true), ("g.sort", false), ("g.first", false)],
    };
    Order { from_where, args, keys }
}

/// The columns of a `WorkRow`.
pub(super) fn select(q: &ClassicalQuery) -> String {
    let lead = lead(TABLE, q);
    format!(
        "g.key, g.title, COALESCE((SELECT x.composer FROM {TABLE} x WHERE x.track_id = {lead}), ''), g.catalog, \
         COALESCE((SELECT SUM(t.duration) FROM {TABLE} c CROSS JOIN tracks t ON t.id = c.track_id WHERE c.key = g.key AND c.rec_key = g.frec AND {}), 0.0), \
         g.n, g.recs, {lead}",
        kept(q)
    )
}

pub(super) fn work_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WorkRow> {
    Ok(WorkRow {
        key: r.get(0)?,
        title: r.get(1)?,
        composer: r.get(2)?,
        catalog: r.get(3)?,
        duration: r.get(4)?,
        track_count: r.get::<_, i64>(5)? as u64,
        recording_count: r.get::<_, i64>(6)? as u64,
        lead_id: r.get(7)?,
    })
}

/// How many works `q` keeps.
pub(super) fn count(conn: &Connection, q: &ClassicalQuery) -> Result<u64> {
    let (grouped, args) = grouped(q, "");
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*) FROM ({grouped})"))?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n as u64)
}

/// The tracks of one recording of a work (`?1` key, `?2` recording key) that `q` keeps: movements in order, then library order.
pub(super) fn recording_sql(q: &ClassicalQuery) -> String {
    format!(
        "SELECT t.id, t.rowid, COALESCE(t.duration, 0.0) FROM {TABLE} c CROSS JOIN tracks t ON t.id = c.track_id \
         WHERE c.key = ?1 AND c.rec_key = ?2 AND {} ORDER BY c.mv, t.lib_order",
        kept(q)
    )
}

/// The statement listing `(key, first recording)` of the works `q` lists (or of `only`), in the list's order.
fn works_sql(q: &ClassicalQuery, only: Option<&str>) -> (String, Vec<Value>) {
    let Order { from_where, mut args, keys } = order(q);
    let one = only.map_or("", |key| {
        args.push(Value::from(key.to_owned()));
        " AND g.key = ?"
    });
    (format!("SELECT g.key, g.frec{from_where}{one}{}", order_clause(&keys)), args)
}

/// Where work `?key` sits in the list `q` shows: how many works come before it (`None` when the list does not hold it).
fn rank_sql(q: &ClassicalQuery, key: &str) -> (String, Vec<Value>) {
    let Order { from_where, args, .. } = order(q);
    let one = format!("SELECT g.*{from_where} AND g.key = ?");
    let before = match q.sort {
        ClassicalSort::ByName => "(g.sort, g.first) < (t.sort, t.first)",
        ClassicalSort::ByCount => "(g.recs > t.recs OR (g.recs = t.recs AND (g.sort, g.first) < (t.sort, t.first)))",
    };
    let sql = format!("SELECT (SELECT COUNT(*) FROM ({one})), COUNT(*) FROM (SELECT g.*{from_where}) g, ({one}) t WHERE {before}");
    let key = Value::from(key.to_owned());
    let all = args.iter().cloned().chain([key.clone()]).chain(args.iter().cloned()).chain(args.iter().cloned()).chain([key]).collect();
    (sql, all)
}

pub(super) fn rank(conn: &Connection, q: &ClassicalQuery, key: &str) -> Result<Option<u64>> {
    let (sql, args) = rank_sql(q, key);
    let (present, before): (i64, i64) = conn.prepare_cached(&sql)?.query_row(params_from_iter(args), |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok((present > 0).then_some(before as u64))
}

/// The statement that tells whether a work still has a recording (`?1` key, `?2` recording key) among the kept tracks.
fn has_sql(q: &ClassicalQuery) -> String {
    format!("SELECT EXISTS (SELECT 1 FROM {TABLE} c CROSS JOIN tracks t ON t.id = c.track_id WHERE c.key = ?1 AND c.rec_key = ?2 AND {})", kept(q))
}

/// Every statement a page, a count or a fill of `q` can run.
#[cfg(test)]
pub(super) fn statements(q: &ClassicalQuery) -> Vec<String> {
    let o = order(q);
    let mut all = o.statements(&select(q));
    all.extend(o.statements(&o.key_columns()));
    all.push(format!("SELECT COUNT(*) FROM ({})", grouped(q, "").0));
    all.extend([works_sql(q, None).0, works_sql(q, Some("x")).0, has_sql(q), recording_sql(q), rank_sql(q, "x").0]);
    all
}

/// One recording of each work `q` lists, in the list's order (the pinned one when it still exists, else the first),
/// movements together and in order; `work_shuffle` shuffles the works. Keeps the ids `keep` accepts.
pub(crate) fn fill_entries(
    conn: &Connection,
    q: &ClassicalQuery,
    pinned: &BTreeMap<String, String>,
    work_shuffle: Option<u64>,
    only: Option<&str>,
    mut keep: impl FnMut(&str) -> bool,
) -> Result<Vec<QueueEntry>> {
    let (sql, args) = works_sql(q, only);
    let mut stmt = conn.prepare_cached(&sql)?;
    let works: Vec<(String, String)> = stmt.query_map(params_from_iter(args), |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut has = conn.prepare_cached(&has_sql(q))?;
    let mut one = conn.prepare_cached(&recording_sql(q))?;
    let mut picks: Vec<Vec<QueueEntry>> = Vec::with_capacity(works.len());
    for (key, first) in works {
        let rec = pinned.get(&key).filter(|rec| has.query_row(params![key, rec], |r| r.get::<_, bool>(0)).unwrap_or(false)).unwrap_or(&first);
        let mut rows = one.query(params![key, rec])?;
        let mut entries = Vec::new();
        while let Some(r) = rows.next()? {
            if keep(crate::library_query::text0(r)?) {
                entries.push(QueueEntry { row: r.get(1)?, dur: r.get::<_, f64>(2)? as f32 });
            }
        }
        picks.push(entries);
    }
    if let Some(seed) = work_shuffle {
        fisher_yates_shuffle(&mut picks, seed);
    }
    Ok(picks.into_iter().flatten().collect())
}
