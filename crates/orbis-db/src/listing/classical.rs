//! What the Composers and Compositions pages share: which tracks a page keeps and the tracks of one open group.
//! The groups are the rows of `track_composers` / `track_works` (`classical_index`), joined to `tracks` per row.

use super::track_rows;
use crate::{OrbisStore, Result};
use orbis_types::classical_view::{ClassicalGroupRows, ClassicalKind, ClassicalQuery};

/// The local-library rule of `library_query` (local tracks only, when the library has any).
const LOCAL: &str = "(t.id LIKE 'local-%' OR NOT EXISTS (SELECT 1 FROM tracks t2 WHERE t2.visible = 1 AND t2.id LIKE 'local-%'))";

/// `WHERE` conditions over `tracks t` for the tracks `q` keeps: visible, local, in scope, and the Focus chips.
pub(super) fn kept(q: &ClassicalQuery) -> String {
    let mut sql = format!("t.visible = 1 AND {LOCAL}");
    if q.classical_only {
        sql.push_str(" AND (t.genre_resolved = 'Classical' OR EXISTS (SELECT 1 FROM movements m WHERE m.track_id = t.id))");
    }
    if q.focus_lossless {
        sql.push_str(" AND COALESCE(t.is_lossy, 0) = 0");
    }
    if q.focus_hires {
        sql.push_str(" AND t.is_hires = 1");
    }
    sql
}

/// The first of a group's kept tracks with a cover, else `g.fid` (its first): the card's lead. `table` has `key` and `track_id`.
pub(super) fn lead(table: &str, q: &ClassicalQuery) -> String {
    format!(
        "COALESCE((SELECT t.id FROM {table} c CROSS JOIN tracks t ON t.id = c.track_id WHERE c.key = g.key AND {} AND t.disp_cover IS NOT NULL \
           ORDER BY t.lib_order LIMIT 1), g.fid)",
        kept(q)
    )
}

pub(super) fn table(kind: ClassicalKind) -> &'static str {
    match kind {
        ClassicalKind::Composer => "track_composers",
        ClassicalKind::Composition => "track_works",
    }
}

/// Ids of the tracks of group `?1` that `q` keeps, in library order.
pub(super) fn group_ids_sql(kind: ClassicalKind, q: &ClassicalQuery) -> String {
    format!("SELECT t.id FROM {} c CROSS JOIN tracks t ON t.id = c.track_id WHERE c.key = ?1 AND {} ORDER BY t.lib_order", table(kind), kept(q))
}

impl OrbisStore {
    /// The tracks of one composer or work (`key`) that `q` keeps, in library order, and the work's place in the list `q` shows.
    // shortcut: the whole group is read at once, bounded by the one composer or work; page it when a group holds 100k tracks.
    pub fn classical_group(&self, kind: ClassicalKind, q: &ClassicalQuery, key: &str) -> Result<ClassicalGroupRows> {
        let ids = self.conn.prepare_cached(&group_ids_sql(kind, q))?.query_map([key], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let rank = if kind == ClassicalKind::Composition { super::compositions::rank(&self.conn, q, key)? } else { None };
        Ok(ClassicalGroupRows { tracks: track_rows(&self.conn, &ids, "")?, rank })
    }
}
