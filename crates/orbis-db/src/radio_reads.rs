//! Orbit Radio's candidates: a bounded sample of the catalog around a seed track, read with index seeks only, so a
//! pick costs the same at 1,000 tracks as at 1,000,000.

use crate::listing::track_rows;
use crate::writer::EmbeddingRow;
use crate::{OrbisDb, Result};
use orbis_types::{CurationState, Track};
use rusqlite::{Connection, OptionalExtension, ToSql, params};
use std::collections::{BTreeMap, HashMap};

/// Most catalog rows one Orbit Radio pick reads and ranks (≈ 2,048 × 83 f32 ≈ 0.7 MB of vectors, dropped after).
pub const ORBIT_CANDIDATES: usize = 2_048;

impl OrbisDb {
    /// `(row, track)` of up to `limit` catalog tracks around `seed_id`, in row order (see [`candidate_rows`]); `salt`
    /// moves the sample, so repeated picks for the same seed see other tracks.
    pub fn radio_candidates(&self, seed_id: &str, salt: u64, limit: usize) -> Result<Vec<(i64, Track)>> {
        self.with_reader(|c| {
            let rows = candidate_rows(c, seed_id, &[], salt, limit)?;
            let ids: Vec<String> = rows.values().cloned().collect();
            let row_of: HashMap<&str, i64> = rows.iter().map(|(&row, id)| (id.as_str(), row)).collect();
            Ok(track_rows(c, &ids, " AND missing = 0")?.into_iter().filter_map(|t| Some((*row_of.get(t.id.as_str())?, t))).collect())
        })
    }

    /// Orbit's `(id, curation, online, features)` rows for up to `limit` tracks around `seed_id`, in row order: the
    /// seed, then `also` (the listening pairs that tune the weights), then the pools of [`candidate_rows`].
    pub fn orbit_candidates(&self, seed_id: &str, also: &[&str], limit: usize) -> Result<Vec<EmbeddingRow>> {
        self.with_reader(|c| {
            let rows: Vec<i64> = candidate_rows(c, seed_id, also, 0, limit)?.into_keys().collect();
            let mut stmt = c.prepare_cached(
                "SELECT t.id, t.curation_state, t.is_online, COALESCE(a.mel_json, '[]') FROM tracks t LEFT JOIN track_analysis a ON a.track_id = t.id \
                 WHERE t.rowid IN (SELECT value FROM json_each(?1)) AND t.missing = 0 ORDER BY t.rowid",
            )?;
            let found = stmt.query_map([serde_json::to_string(&rows)?], |r| {
                let mel: String = r.get(3)?;
                Ok((r.get(0)?, CurationState::parse(&r.get::<_, String>(1)?), r.get::<_, i64>(2)? != 0, serde_json::from_str(&mel).unwrap_or_default()))
            })?;
            Ok(found.flatten().collect())
        })
    }
}

/// Up to `limit` catalog rows (`row → id`): the seed, `also` (a quarter at most), then the seed's artist (an eighth),
/// its genre (a quarter), its decade (a quarter) and the whole catalog until `limit`, each pool read from one
/// pseudo-random row on (`salt` and the seed pick it) and wrapping around to the first row.
// shortcut: Orbit ranks this sample, not every track, so a better match outside it is never seen (exact while the
// catalog holds at most `limit` rows: the last pool then reads every row).
fn candidate_rows(c: &Connection, seed_id: &str, also: &[&str], salt: u64, limit: usize) -> Result<BTreeMap<i64, String>> {
    let mut out = BTreeMap::new();
    let Some(last) = c.query_row("SELECT MAX(rowid) FROM tracks", [], |r| r.get::<_, Option<i64>>(0))? else { return Ok(out) };
    if limit == 0 {
        return Ok(out);
    }
    type SeedRow = (i64, Option<String>, Option<String>, Option<i64>);
    let seed: Option<SeedRow> = c
        .prepare_cached("SELECT rowid, artist_key, genre_resolved, year FROM tracks WHERE id = ?1")?
        .query_row([seed_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let (seed_row, artist, genre, year) = seed.unwrap_or_default();
    if seed_row > 0 {
        out.insert(seed_row, seed_id.to_owned());
    }
    let mut by_id = c.prepare_cached("SELECT rowid FROM tracks WHERE id = ?1")?;
    for id in also {
        if out.len() >= (1 + limit / 4).min(limit) {
            break;
        }
        if let Some(row) = by_id.query_row([id], |r| r.get(0)).optional()? {
            out.insert(row, (*id).to_owned());
        }
    }
    let spread = mix(salt ^ seed_row.unsigned_abs());
    let from = 1 + i64::try_from(spread % last.max(1).unsigned_abs()).unwrap_or(0);
    for (cond, value, share) in [("artist_key = ?1 AND", artist, limit / 8), ("genre_resolved = ?1 AND", genre, limit / 4)] {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            let goal = (out.len() + share).min(limit);
            read_pool(c, ["rowid >= ?2", "rowid < ?2"].map(|r| pool_sql(cond, r)), params![value, from, limit_arg(goal)], goal, &mut out)?;
        }
    }
    // 0 or NULL is an unknown year: no decade pool. The window starts at a pseudo-random year of the decade.
    if let Some(year) = year.filter(|y| *y > 0) {
        let (first, goal) = (year - year % 10, (out.len() + limit / 4).min(limit));
        let start = first + i64::try_from((spread >> 32) % 10).unwrap_or(0);
        read_pool(c, DECADE_SQL.map(String::from), params![first, from, limit_arg(goal), first + 9, start], goal, &mut out)?;
    }
    // The catalog-wide pool never names `?1`; SQLite still counts slots up to `?3`, so binding it is harmless.
    read_pool(c, ["rowid >= ?2", "rowid < ?2"].map(|r| pool_sql("", r)), params!["", from, limit_arg(limit)], limit, &mut out)?;
    Ok(out)
}

/// The decade pool on `idx_tracks_year` (covering): years `?1..=?4` by `(year, row)` from `(?5, ?2)` on, then wrapping.
const DECADE_SQL: [&str; 2] = [
    "SELECT track_row, id FROM tracks WHERE year <= ?4 AND (year, track_row) >= (?5, ?2) ORDER BY year, track_row LIMIT ?3",
    "SELECT track_row, id FROM tracks WHERE year >= ?1 AND (year, track_row) < (?5, ?2) ORDER BY year, track_row LIMIT ?3",
];

fn limit_arg(goal: usize) -> i64 {
    i64::try_from(goal).unwrap_or(i64::MAX)
}

/// One pool's statement: rows matching `cond` (`""` or `"… ?1 AND"`) in `range` of rows, by row.
fn pool_sql(cond: &str, range: &str) -> String {
    format!("SELECT rowid, id FROM tracks WHERE {cond} {range} ORDER BY rowid LIMIT ?3")
}

/// Adds the `(row, id)` rows of `sqls` (the window from the start key on, then the wrap before it) until `out` holds
/// `goal`.
fn read_pool(c: &Connection, sqls: [String; 2], args: &[&dyn ToSql], goal: usize, out: &mut BTreeMap<i64, String>) -> Result<()> {
    for sql in sqls {
        if out.len() >= goal {
            break;
        }
        let mut stmt = c.prepare_cached(&sql)?;
        let mut rows = stmt.query(args)?;
        while let Some(r) = rows.next()? {
            out.insert(r.get(0)?, r.get(1)?);
            if out.len() >= goal {
                break;
            }
        }
    }
    Ok(())
}

/// splitmix64: spreads a small salt over every row.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
