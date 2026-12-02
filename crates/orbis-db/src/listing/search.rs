//! The Search page's local section besides its listing (`orbis_types::queries::SearchSection`): the index's track
//! hits, then the first albums and artists of the matches. Read once per query and catalog change, off the UI thread.

use super::track_rows;
use crate::{OrbisStore, Result};
use orbis_types::queries::{SearchAlbum, SearchSection};
use rusqlite::params_from_iter;
use rusqlite::types::Value;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;

/// `LibraryQuery::any_q` (the UI's `track_matches_query`) on the shown values, with the query bound four times.
/// shortcut: no trigram prefilter (the genre is not indexed), so a word few tracks match walks the whole "#" index;
/// add the genre to `tracks_fts` if search pages miss 100 ms at 1M.
pub(crate) const ANY_Q: &str =
    "(contains_ci(tracks.disp_title, ?) OR contains_ci(tracks.disp_artist, ?) OR contains_ci(tracks.disp_album, ?) OR contains_ci(tracks.genre, ?))";

const ALBUMS: usize = 6;
const ARTISTS: usize = 8;

/// The statements of `search_section`: the hits' album keys, the matches' album keys in "#" order, one album's
/// matches, the artists the text matches in "#" order, how many hits the text matches.
pub(super) fn statements() -> [String; 5] {
    let hits = "tracks.id IN (SELECT value FROM json_each(?)) AND tracks.visible = 1";
    [
        format!("SELECT tracks.id, tracks.album_key FROM tracks WHERE {hits} AND tracks.has_album = 1"),
        format!("SELECT tracks.album_key FROM tracks WHERE tracks.visible = 1 AND tracks.has_album = 1 AND {ANY_Q} ORDER BY tracks.lib_order"),
        format!("SELECT tracks.id, tracks.lib_order FROM tracks WHERE tracks.album_key = ? AND tracks.visible = 1 AND tracks.has_album = 1 AND {ANY_Q}"),
        "SELECT tracks.disp_artist FROM tracks WHERE tracks.visible = 1 AND contains_ci(tracks.disp_artist, ?) ORDER BY tracks.lib_order".to_owned(),
        format!("SELECT COUNT(*) FROM tracks WHERE {hits} AND {ANY_Q}"),
    ]
}

/// Keeps `name` when its lowercase holds `q` and no earlier artist had the same lowercase.
fn push_artist(artists: &mut Vec<String>, seen: &mut HashSet<String>, name: &str, q: &str) {
    let low = name.to_lowercase();
    if low.contains(q) && seen.insert(low) {
        artists.push(name.to_owned());
    }
}

impl OrbisStore {
    /// `q` trimmed, lowercased and not empty; `hits` the index's track hits in rank order. The matches are the hits
    /// the library shows, then every other track `q` matches (`ANY_Q`) in "#" order.
    // shortcut: a word few tracks match walks the whole "#" index for the albums and again for the artists (as the
    // listing's count does); index the genre and the artist for a trigram prefilter if that misses 100 ms at 1M.
    pub fn search_section(&self, q: &str, hits: &[String]) -> Result<SearchSection> {
        let conn = &self.conn;
        let [hit_albums_sql, albums_sql, members_sql, artists_sql, in_listing_sql] = statements();
        let mut once = HashSet::new();
        let hit_ids: Vec<String> = hits.iter().filter(|id| once.insert(id.as_str())).cloned().collect();
        let hit_rows = track_rows(conn, &hit_ids, " AND visible = 1")?;
        let json = Value::Text(serde_json::to_string(&hit_ids)?);
        let text = || std::iter::repeat_n(Value::Text(q.to_owned()), 4);
        let in_listing: i64 = conn.prepare_cached(&in_listing_sql)?.query_row(params_from_iter(std::iter::once(json.clone()).chain(text())), |r| r.get(0))?;

        // Albums by first appearance: the hits' own in hit order, then the text matches' in "#" order.
        let hit_keys: HashMap<String, String> =
            conn.prepare_cached(&hit_albums_sql)?.query_map([&json], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut keys: Vec<String> = Vec::new();
        for key in hit_rows.iter().filter_map(|t| hit_keys.get(&t.id)) {
            if keys.len() < ALBUMS && !keys.contains(key) {
                keys.push(key.clone());
            }
        }
        {
            let mut stmt = conn.prepare_cached(&albums_sql)?;
            let mut rows = stmt.query(params_from_iter(text()))?;
            while keys.len() < ALBUMS {
                let Some(row) = rows.next()? else { break };
                let key: String = row.get(0)?;
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        let mut members = Vec::with_capacity(keys.len());
        for key in &keys {
            let args = std::iter::once(Value::Text(key.clone())).chain(text());
            let mut rows: Vec<(String, i64)> =
                conn.prepare_cached(&members_sql)?.query_map(params_from_iter(args), |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            // One album's rows: sorted here, so the statement stays a seek on the album index.
            rows.sort_unstable_by_key(|(_, order)| *order);
            let mut ids: Vec<String> = hit_rows.iter().filter(|t| hit_keys.get(&t.id) == Some(key)).map(|t| t.id.clone()).collect();
            ids.extend(rows.into_iter().map(|(id, _)| id).filter(|id| !hit_keys.contains_key(id)));
            members.push(ids);
        }
        let leads: Vec<String> = members.iter().filter_map(|ids| ids.first().cloned()).collect();
        let lead_rows = track_rows(conn, &leads, "")?;
        let albums = keys
            .into_iter()
            .zip(members)
            .filter_map(|(key, ids)| {
                let lead = lead_rows.iter().find(|t| Some(&t.id) == ids.first())?.clone();
                Some(SearchAlbum { key, lead, track_ids: ids.into() })
            })
            .collect();

        let (mut artists, mut seen) = (Vec::new(), HashSet::new());
        for t in &hit_rows {
            if artists.len() < ARTISTS {
                push_artist(&mut artists, &mut seen, &t.artist, q);
            }
        }
        let mut stmt = conn.prepare_cached(&artists_sql)?;
        let mut rows = stmt.query([q])?;
        while artists.len() < ARTISTS {
            let Some(row) = rows.next()? else { break };
            push_artist(&mut artists, &mut seen, &row.get::<_, String>(0)?, q);
        }
        Ok(SearchSection { hits: hit_rows, hits_in_listing: in_listing as u64, albums, artists })
    }
}
