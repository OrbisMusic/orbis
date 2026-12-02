//! What the genre page shows besides its tracks table (`orbis_types::GenreFacts`): read once per catalog change, off
//! the UI thread, over the genre's own rows only.

use super::track_rows;
use crate::library_query::{count, from_where};
use crate::{OrbisStore, Result};
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{GenreAlbum, GenreFacts, Track};
use rusqlite::{OptionalExtension, params_from_iter};
use std::path::PathBuf;
use std::sync::Arc;

/// The statements of `genre_facts` over `fw` (`" FROM … WHERE …"` of the genre's rows): album count, first track,
/// first cover, first albums by key, one album's tracks.
pub(super) fn statements(fw: &str) -> [String; 5] {
    [
        format!("SELECT COUNT(DISTINCT tracks.album_key){fw} AND tracks.has_album = 1"),
        format!("SELECT tracks.id{fw} ORDER BY tracks.lib_order LIMIT 1"),
        format!("SELECT tracks.disp_cover{fw} AND tracks.disp_cover IS NOT NULL ORDER BY tracks.lib_order LIMIT 1"),
        format!("SELECT tracks.album_key{fw} AND tracks.has_album = 1 GROUP BY tracks.album_key ORDER BY MIN(tracks.lib_order) LIMIT ?"),
        format!("SELECT tracks.id, tracks.disp_cover IS NOT NULL{fw} AND tracks.has_album = 1 AND tracks.album_key = ? ORDER BY tracks.lib_order"),
    ]
}

impl OrbisStore {
    /// The genre `name` (as the Genres page's tracks table filters it, local library only) with its first `albums`
    /// albums; all zero when the library has no such genre.
    // shortcut: the album list groups the genre's rows once per catalog change (a temp b-tree over one genre); add
    // an index on (genre_sort, album_key) if that misses 100 ms for a genre of hundreds of thousands of tracks.
    pub fn genre_facts(&self, name: &str, albums: usize) -> Result<GenreFacts> {
        let q = LibraryQuery { focus_genre: Some(name.to_owned()), local_only: true, sort: QuerySort::Index, ..LibraryQuery::default() };
        let tracks = count(&self.conn, &q)?;
        if tracks == 0 {
            return Ok(GenreFacts::default());
        }
        let (fw, args) = from_where(&q);
        let conn = &self.conn;
        let [n_albums_sql, first_sql, cover_sql, keys_sql, members_sql] = statements(&fw);
        let n_albums: i64 = conn.prepare_cached(&n_albums_sql)?.query_row(params_from_iter(&args), |r| r.get(0))?;
        let first_id = conn.prepare_cached(&first_sql)?.query_row(params_from_iter(&args), |r| r.get(0)).optional()?;
        let cover = conn.prepare_cached(&cover_sql)?.query_row(params_from_iter(&args), |r| r.get::<_, String>(0)).optional()?.map(PathBuf::from);

        let limit = rusqlite::types::Value::Integer(i64::try_from(albums).unwrap_or(i64::MAX));
        let keys = conn
            .prepare_cached(&keys_sql)?
            .query_map(params_from_iter(args.iter().chain([&limit])), |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut members = Vec::with_capacity(keys.len());
        for key in &keys {
            let key = rusqlite::types::Value::Text(key.clone());
            let rows = conn
                .prepare_cached(&members_sql)?
                .query_map(params_from_iter(args.iter().chain([&key])), |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let lead = rows.iter().find(|(_, covered)| *covered).or(rows.first()).map(|(id, _)| id.clone());
            members.push((lead, rows.into_iter().map(|(id, _)| id).collect::<Arc<[String]>>()));
        }
        let leads: Vec<String> = members.iter().filter_map(|(lead, _)| lead.clone()).collect();
        let lead_rows: Vec<Track> = track_rows(conn, &leads, "")?;
        let cards = keys
            .into_iter()
            .zip(members)
            .filter_map(|(key, (lead, track_ids))| {
                let lead = lead_rows.iter().find(|t| Some(&t.id) == lead.as_ref())?.clone();
                Some(GenreAlbum { key, lead, track_ids })
            })
            .collect();
        Ok(GenreFacts { tracks, albums: n_albums as u64, first_id, cover, cards })
    }
}
