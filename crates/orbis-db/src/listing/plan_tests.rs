//! Plans of the grid, Focus, lens and editions statements: each reads its covering or seek index, never every track
//! row.

use super::Order;
use super::tests::{KINDS, lib};
use crate::library_query::group_select;
use orbis_types::library_query::{GroupKind, Listing};
use rusqlite::Connection;

/// The `EXPLAIN QUERY PLAN` details of `sql`.
fn plan(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let mut rows = stmt.raw_query();
    let mut out = Vec::new();
    while let Some(row) = rows.next().unwrap() {
        out.push(row.get(3).unwrap());
    }
    out
}

/// A fixture library with fresh statistics, on a connection that may `ANALYZE` (the read-only store cannot).
fn analyzed(tag: &str) -> (super::tests::Lib, Connection) {
    let l = lib(tag, 2_000);
    let raw = crate::writer_ops::open_rw_connection(&l.dir.join("db.sqlite")).unwrap();
    raw.execute_batch("ANALYZE").unwrap();
    (l, raw)
}

/// No line reads a `tracks` alias row by row: a scan off a covering index.
fn assert_no_row_scan(lines: &[String], sql: &str) {
    for d in lines {
        let alias = d.split_whitespace().nth(1).unwrap_or("");
        let row_scan = d.starts_with("SCAN") && matches!(alias, "t" | "t2" | "f" | "tracks") && !d.contains("COVERING INDEX");
        assert!(!row_scan && !d.contains("FOR GROUP BY"), "{d}\n{sql}");
    }
}

#[test]
fn grid_cards_group_on_their_covering_index() {
    let (_l, raw) = analyzed("plan-cards");
    for kind in KINDS {
        let name = match kind {
            GroupKind::Artist => "artist",
            GroupKind::Album => "album",
            GroupKind::Genre => "genre",
        };
        let order = Order::of(&Listing::Groups(kind));
        let cards = order.statements(&group_select(kind));
        for sql in cards.iter().chain(&order.statements(&order.key_columns())) {
            let lines = plan(&raw, sql);
            assert_no_row_scan(&lines, sql);
            let grouped = format!("SEARCH t USING COVERING INDEX idx_cards_{name} (visible=?)");
            assert!(lines.iter().any(|d| d.starts_with(&grouped)), "{kind:?} groups off its index: {lines:?}\n{sql}");
        }
        for sql in &cards {
            let lines = plan(&raw, sql);
            // The lead walks its card's entries in "#" order: the cards' own order is the only sort left.
            let lead = format!("SEARCH t USING INDEX idx_cards_{name} (visible=? AND ");
            assert!(lines.iter().any(|d| d.starts_with(&lead)), "{kind:?} lead: {lines:?}\n{sql}");
            assert_eq!(lines.iter().filter(|d| d.contains("TEMP B-TREE") && d.contains("ORDER BY")).count(), 1, "{lines:?}\n{sql}");
        }
    }
}

#[test]
fn focus_lens_and_editions_read_an_index() {
    let (_l, raw) = analyzed("plan-focus");
    let genres = plan(&raw, super::GENRE_FACETS);
    assert_no_row_scan(&genres, super::GENRE_FACETS);
    assert!(genres.iter().any(|d| d.contains("COVERING INDEX idx_cards_genre")), "{genres:?}");
    // What `query_lens` builds (sea-query) for the default drawer: online, not hidden, by id.
    let lens = r#"SELECT "id", "genre", "format", "sample_rate", "lra", "dr_score", "musical_key" FROM "tracks" WHERE "is_online" = ? AND "curation_state" <> ? ORDER BY "id" ASC"#;
    let lines = plan(&raw, lens);
    assert!(lines.iter().any(|d| d.starts_with("SCAN tracks USING COVERING INDEX idx_tracks_lens_v2")), "{lines:?}");
    assert!(!lines.iter().any(|d| d.contains("TEMP B-TREE")), "{lines:?}");
    let editions = crate::editions::edition_rows_sql(true);
    let lines = plan(&raw, &editions);
    assert!(lines.iter().any(|d| d.starts_with("SEARCH tracks USING INDEX idx_tracks_cluster (cluster_key=?)")), "{lines:?}");
}
