//! One artist's page, read from the catalog by artist key: what the hero, the actions and the discography show.

use crate::listing::track_rows;
use crate::{OrbisStore, Result};
use orbis_types::artist_view::{ArtistAlbum, ArtistDetail};
use rusqlite::params;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

/// The artist's tracks in library order: id, album key, has an album, has a cover, resolved genre, seconds, shown artist,
/// liked. The shown values are the display columns once `catalog::display` computed the row.
const ARTIST_ROWS: &str = "SELECT id, album_key, COALESCE(has_album, 0), IIF(disp_sig IS NULL, cover_path, disp_cover) IS NOT NULL, \
     COALESCE(genre_resolved, ''), COALESCE(duration, 0.0), COALESCE(trim(IIF(disp_sig IS NULL, artist, disp_artist)), ''), id IN (SELECT track_id FROM likes) \
     FROM tracks WHERE visible = 1 AND artist_key = ?1 ORDER BY lib_order";

struct Row {
    id: String,
    album_key: String,
    has_album: bool,
    has_cover: bool,
}

/// The first track with a cover, else the first (`rows` is not empty).
fn lead_id<'a>(rows: impl Iterator<Item = &'a Row> + Clone) -> String {
    rows.clone().find(|r| r.has_cover).or_else(|| rows.clone().next()).map(|r| r.id.clone()).unwrap_or_default()
}

impl OrbisStore {
    /// The artist with key `key`, or `None` when the library has no track of it. Its albums and its page carry
    /// track ids: a page holds one artist, never the library.
    pub fn artist_detail(&self, key: &str) -> Result<Option<ArtistDetail>> {
        let mut stmt = self.conn.prepare_cached(ARTIST_ROWS)?;
        let mut rows = Vec::new();
        let (mut name, mut total_secs, mut any_liked) = (String::new(), 0.0, false);
        let (mut genres, mut seen_genres, mut album_keys) = (Vec::new(), HashSet::new(), HashSet::new());
        let mut q = stmt.query(params![key])?;
        while let Some(r) = q.next()? {
            let row = Row { id: r.get(0)?, album_key: r.get(1)?, has_album: r.get::<_, i64>(2)? != 0, has_cover: r.get(3)? };
            if rows.is_empty() {
                let shown: String = r.get(6)?;
                name = if shown.is_empty() { "Unknown Artist".into() } else { shown };
            }
            total_secs += r.get::<_, f64>(5)?;
            any_liked |= r.get::<_, bool>(7)?;
            let genre: String = r.get(4)?;
            if seen_genres.insert(genre.to_lowercase()) {
                genres.push(genre);
            }
            album_keys.insert(row.album_key.clone());
            rows.push(row);
        }
        if rows.is_empty() {
            return Ok(None);
        }

        // Album editions in first-seen order; untagged singles are not albums.
        let mut at: HashMap<&str, usize> = HashMap::new();
        let mut editions: Vec<(&str, Vec<&Row>)> = Vec::new();
        for row in rows.iter().filter(|r| r.has_album) {
            let i = *at.entry(row.album_key.as_str()).or_insert_with(|| {
                editions.push((row.album_key.as_str(), Vec::new()));
                editions.len() - 1
            });
            editions[i].1.push(row);
        }
        let artist_lead = lead_id(rows.iter());
        let lead_ids: Vec<String> = std::iter::once(artist_lead.clone()).chain(editions.iter().map(|(_, t)| lead_id(t.iter().copied()))).collect();
        let leads: HashMap<String, orbis_types::Track> = track_rows(&self.conn, &lead_ids, "")?.into_iter().map(|t| (t.id.clone(), t)).collect();
        let Some(lead) = leads.get(&artist_lead).cloned() else { return Ok(None) };
        let albums = editions
            .iter()
            .filter_map(|(key, tracks)| {
                let lead = leads.get(&lead_id(tracks.iter().copied()))?.clone();
                Some(ArtistAlbum { key: (*key).to_string(), lead, ids: tracks.iter().map(|r| r.id.clone()).collect() })
            })
            .collect();
        let ids = rows.iter().map(|r| r.id.clone()).collect();
        Ok(Some(ArtistDetail { name, ids, track_count: rows.len() as u64, album_count: album_keys.len() as u64, total_secs, any_liked, genres, lead, albums }))
    }

    /// Of `keys`, the artist keys that have a visible track.
    pub fn artists_present(&self, keys: &[String]) -> Result<Vec<String>> {
        let mut stmt =
            self.conn.prepare_cached("SELECT DISTINCT artist_key FROM tracks WHERE visible = 1 AND artist_key IN (SELECT value FROM json_each(?1))")?;
        let found = stmt.query_map([serde_json::to_string(keys)?], |r| r.get(0))?;
        Ok(found.collect::<rusqlite::Result<_>>()?)
    }

    /// How many artists the library has.
    pub fn artist_total(&self) -> Result<u64> {
        crate::library_query::group_count(&self.conn, orbis_types::library_query::GroupKind::Artist)
    }
}
