//! The Composers grid as a listing: one card per composer (`track_composers.key`), kept by "has a liked track" and a
//! name filter, sorted by name or track count. Counts cover the tracks the page keeps (`classical::kept`).
// shortcut: every page, anchor scan and count re-groups the composers' rows (one pass over `track_composers` with a
// primary-key lookup in `tracks` per row); add the track's order and album to that table if pages miss 100 ms at 1M.

use super::Order;
use super::classical::{kept, lead};
use crate::Result;
use crate::library_query::order_clause;
use crate::queue_store::QueueEntry;
use orbis_types::classical_view::{ClassicalQuery, ClassicalSort};
use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

const TABLE: &str = "track_composers";

/// `SELECT c.key AS key{columns}` over the composers `q` keeps. Whether a composer is kept is decided per composer, so the
/// counts still cover all its kept tracks.
fn grouped(q: &ClassicalQuery, columns: &str) -> (String, Vec<Value>) {
    let mut args = Vec::new();
    let needle = q.filter.trim().to_lowercase();
    let name = if needle.is_empty() {
        ""
    } else {
        args.push(Value::from(needle));
        " AND instr(c.key, ?) > 0"
    };
    let fav = if q.fav_only { " HAVING MAX(EXISTS (SELECT 1 FROM likes l WHERE l.track_id = t.id)) = 1" } else { "" };
    (format!("SELECT c.key AS key{columns} FROM {TABLE} c CROSS JOIN tracks t ON t.id = c.track_id WHERE {}{name} GROUP BY c.key{fav}", kept(q)), args)
}

pub(super) fn order(q: &ClassicalQuery) -> Order {
    let (grouped, args) = grouped(q, ", COUNT(*) AS n, COUNT(DISTINCT t.album_key) AS albums, MIN(t.lib_order) AS first");
    // The name is the spelling of the composer's first kept track.
    let from_where = format!(
        " FROM (SELECT s.key, cn.name AS name, s.n, s.albums, s.first, f.id AS fid FROM ({grouped}) s \
           CROSS JOIN tracks f ON f.visible = 1 AND f.lib_order = s.first CROSS JOIN {TABLE} cn ON cn.key = s.key AND cn.track_id = f.id) g WHERE 1"
    );
    let keys = match q.sort {
        ClassicalSort::ByName => vec![("g.key", false)],
        ClassicalSort::ByCount => vec![("g.n", true), ("g.key", false)],
    };
    Order { from_where, args, keys }
}

/// The columns of a `GroupRow`.
pub(super) fn select(q: &ClassicalQuery) -> String {
    format!("g.key, g.name, g.n, g.albums, {}", lead(TABLE, q))
}

/// How many composers `q` keeps.
pub(super) fn count(conn: &Connection, q: &ClassicalQuery) -> Result<u64> {
    let (grouped, args) = grouped(q, "");
    let n: i64 = conn.prepare_cached(&format!("SELECT COUNT(*) FROM ({grouped})"))?.query_row(params_from_iter(args), |r| r.get(0))?;
    Ok(n as u64)
}

/// The statement behind `fill_entries` and its arguments.
fn fill_sql(q: &ClassicalQuery, only: Option<&str>) -> (String, Vec<Value>) {
    let Order { from_where, mut args, mut keys } = order(q);
    keys.push(("t.lib_order", false));
    let one = only.map_or("", |key| {
        args.push(Value::from(key.to_owned()));
        " AND g.key = ?"
    });
    let sql = format!(
        "SELECT t.id, t.rowid, COALESCE(t.duration, 0.0) FROM (SELECT g.*{from_where}{one}) g \
         CROSS JOIN {TABLE} c ON c.key = g.key CROSS JOIN tracks t ON t.id = c.track_id AND {}{}",
        kept(q),
        order_clause(&keys)
    );
    (sql, args)
}

/// Every statement a page, a count or a fill of `q` can run.
#[cfg(test)]
pub(super) fn statements(q: &ClassicalQuery) -> Vec<String> {
    let o = order(q);
    let mut all = o.statements(&select(q));
    all.extend(o.statements(&o.key_columns()));
    all.push(format!("SELECT COUNT(*) FROM ({})", grouped(q, "").0));
    all.extend([fill_sql(q, None).0, fill_sql(q, Some("x")).0]);
    all
}

/// The kept tracks of the composers `q` lists (or of `only`) as queue rows, composer by composer in the grid's order and
/// each in library order, keeping those whose id `keep` accepts.
pub(crate) fn fill_entries(conn: &Connection, q: &ClassicalQuery, only: Option<&str>, mut keep: impl FnMut(&str) -> bool) -> Result<Vec<QueueEntry>> {
    let (sql, args) = fill_sql(q, only);
    let mut stmt = conn.prepare_cached(&sql)?;
    let mut rows = stmt.query(params_from_iter(args))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        if keep(crate::library_query::text0(r)?) {
            out.push(QueueEntry { row: r.get(1)?, dur: r.get::<_, f64>(2)? as f32 });
        }
    }
    Ok(out)
}
