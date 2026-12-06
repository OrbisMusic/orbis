//! The display columns (`disp_*`, the sort/group keys, `lib_order`, `visible`): the catalog as the UI shows it, after
//! the online overlay. The writer recomputes them for the rows a write touches, inside that write's transaction, at most
//! [`DISPLAY_BATCH`] rows and their metadata at a time; [`refresh_after`] walks the whole catalog that way at launch.
//! "#" order: `lib_order` = -`scan_order` (newest first), except that an album's tracks deal its slots in release order.

use super::album_order::order_album;
use super::overlay::{ReleasePos, overlay_tracks};
use crate::Result;
use crate::metadata_store::{ALBUM_PREFIX, ARTIST_PREFIX, TRACK_PREFIX};
use orbis_types::catalog_keys::{Renames, artist_key, resolve_track_genre, sort_key};
use orbis_types::{AlbumMetadata, ArtistMetadata, Track, TrackMetadata};
use rusqlite::{Connection, OptionalExtension, params};
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Rows recomputed at once: one batch of rows and their metadata is all a refresh holds in RAM.
pub(crate) const DISPLAY_BATCH: usize = 512;

/// What refreshes changed: whether any display row moved, and the album/artist keys the overlay renamed.
#[derive(Debug, Default)]
pub(crate) struct Refreshed {
    pub(crate) changed: bool,
    pub(crate) renames: Renames,
}

/// A row's state before its refresh.
struct Prev {
    scan_order: i64,
    missing: bool,
    album_key: Option<String>,
    sig: Option<i64>,
    lib_order: Option<i64>,
    visible: bool,
}

/// Catalog rows of the ids in `?1` (a JSON array) and every row sharing a file with one of them (a relinked file can
/// sit under two ids: only the newest shows, so both are recomputed). Rows outside the user catalog are left alone.
const ROWS_SQL: &str = "SELECT id, title, album, artist, genre, duration, sample_rate, bit_depth, format, is_lossy, is_dsd, cover_path, \
       audio_path, scan_order, missing, album_key, disp_sig, lib_order, visible FROM tracks \
     WHERE scan_order IS NOT NULL AND id IN (SELECT value FROM json_each(?1) UNION \
       SELECT o.id FROM tracks t JOIN tracks o ON o.audio_path = t.audio_path WHERE t.id IN (SELECT value FROM json_each(?1)))";

/// Recomputes the display columns of `ids`, a batch at a time, then the "#" order of every album they left or joined.
/// Run it inside the write's transaction.
pub(crate) fn refresh(conn: &Connection, ids: &[String], out: &mut Refreshed) -> Result<()> {
    let before = conn.total_changes();
    for chunk in ids.chunks(DISPLAY_BATCH) {
        let albums = refresh_rows(conn, chunk, &mut out.renames)?;
        for key in &albums {
            order_album(conn, key)?;
        }
    }
    out.changed |= conn.total_changes() != before;
    Ok(())
}

/// One step of the launch pass: refreshes the next [`DISPLAY_BATCH`] catalog rows after `rowid`, in one transaction;
/// `None` once past the end.
pub(crate) fn refresh_after(conn: &Connection, rowid: i64, out: &mut Refreshed) -> Result<Option<i64>> {
    // A catalog written before the Composers/Compositions rows existed fills them once, before the pass.
    if rowid == 0 {
        crate::classical_index::fill_if_empty(conn, DISPLAY_BATCH)?;
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let rows: Vec<(i64, String)> = tx
        .prepare_cached("SELECT track_row, id FROM tracks WHERE track_row > ?1 AND scan_order IS NOT NULL ORDER BY track_row LIMIT ?2")?
        .query_map(params![rowid, DISPLAY_BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let Some(&(last, _)) = rows.last() else { return Ok(None) };
    let ids: Vec<String> = rows.into_iter().map(|(_, id)| id).collect();
    refresh(&tx, &ids, out)?;
    tx.commit()?;
    Ok(Some(last))
}

/// Recomputes the rows that share a file with the given paths (a removed row's twin shows again) and deals the given
/// albums' slots again. Run it inside the removal's transaction.
pub(crate) fn refresh_after_removal(conn: &Connection, paths: &[String], albums: &[String], out: &mut Refreshed) -> Result<()> {
    let before = conn.total_changes();
    let ids: Vec<String> = conn
        .prepare_cached("SELECT id FROM tracks WHERE audio_path IN (SELECT value FROM json_each(?1))")?
        .query_map([serde_json::to_string(paths)?], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    refresh(conn, &ids, out)?;
    for key in albums.iter().collect::<HashSet<_>>() {
        order_album(conn, key)?;
    }
    out.changed |= conn.total_changes() != before;
    Ok(())
}

/// A stable fingerprint of every input the display columns are computed from.
pub(crate) fn display_sig(t: &Track, scan_order: i64, pos: Option<(Option<u16>, u16)>) -> i64 {
    let cover = t.cover_path.as_ref().map(|p| p.to_string_lossy());
    let joined = format!(
        "{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}\0{scan_order}\0{pos:?}",
        t.title,
        t.album,
        t.artist,
        t.genre,
        cover.as_deref().unwrap_or(""),
        t.sample_rate,
        t.bit_depth,
        t.is_dsd
    );
    orbis_types::fnv1a(joined.as_bytes()) as i64
}

/// One profile from `kv_state`; one that no longer parses (older/newer schema) is skipped, like `load_meta`.
pub(crate) fn meta<T: DeserializeOwned>(conn: &Connection, prefix: &str, id: &str) -> Result<Option<T>> {
    let json: Option<String> = conn.prepare_cached("SELECT val FROM kv_state WHERE key = ?1")?.query_row([format!("{prefix}{id}")], |r| r.get(0)).optional()?;
    Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
}

/// Writes the display columns of one batch; returns the albums whose slots must be dealt again.
fn refresh_rows(conn: &Connection, ids: &[String], renames: &mut Renames) -> Result<HashSet<String>> {
    let mut tracks = Vec::with_capacity(ids.len());
    let mut prevs = Vec::with_capacity(ids.len());
    let mut stmt = conn.prepare_cached(ROWS_SQL)?;
    let rows = stmt.query_map([serde_json::to_string(ids)?], |r| {
        let track = Track {
            id: r.get(0)?,
            title: r.get(1)?,
            album: r.get(2)?,
            artist: r.get(3)?,
            genre: r.get(4)?,
            duration: r.get(5)?,
            sample_rate: r.get(6)?,
            bit_depth: r.get(7)?,
            format: r.get(8)?,
            is_lossy: r.get(9)?,
            is_dsd: r.get(10)?,
            wave: Vec::new(),
            cover_path: r.get::<_, Option<String>>(11)?.map(PathBuf::from),
            audio_path: PathBuf::from(r.get::<_, String>(12)?),
        };
        let prev = Prev { scan_order: r.get(13)?, missing: r.get(14)?, album_key: r.get(15)?, sig: r.get(16)?, lib_order: r.get(17)?, visible: r.get(18)? };
        Ok((track, prev))
    })?;
    for row in rows {
        let (t, prev) = row?;
        tracks.push(t);
        prevs.push(prev);
    }
    let (mut by_track, mut by_album, mut by_artist) =
        (HashMap::<String, TrackMetadata>::new(), HashMap::<String, AlbumMetadata>::new(), HashMap::<String, ArtistMetadata>::new());
    for t in &mut tracks {
        if let Some(m) = meta(conn, TRACK_PREFIX, &t.id)? {
            by_track.insert(t.id.clone(), m);
        }
        if by_track.get(&t.id).and_then(|m| m.field_sources.get("title")).map(String::as_str) != Some("user") {
            crate::scanner::capitalize_words(&mut t.title);
        }
        let ck = t.cluster_key();
        if !by_album.contains_key(&ck)
            && let Some(m) = meta(conn, ALBUM_PREFIX, &ck)?
        {
            by_album.insert(ck, m);
        }
        let ak = artist_key(&t.artist);
        if !by_artist.contains_key(&ak)
            && let Some(m) = meta(conn, ARTIST_PREFIX, &ak)?
        {
            by_artist.insert(ak, m);
        }
    }
    let (_, mut release_pos) = overlay_tracks(&mut tracks, &by_album, &by_track, &by_artist, renames);
    for (id, pos) in crate::tag_target::load_embedded_positions(conn, ids)? {
        release_pos.insert(id, pos);
    }
    write_rows(conn, &tracks, &prevs, &release_pos)
}

fn write_rows(conn: &Connection, tracks: &[Track], prevs: &[Prev], release_pos: &ReleasePos) -> Result<HashSet<String>> {
    let mut update = conn.prepare_cached(
        "UPDATE tracks SET disp_title = ?2, disp_album = ?3, disp_artist = ?4, disp_cover = ?5, disp_sig = ?6, \
           title_sort = ?7, artist_sort = ?8, album_sort = ?9, artist_key = ?10, genre_resolved = ?11, genre_sort = ?12, \
           album_key = ?13, has_album = ?14, is_hires = ?15, lib_order = ?16, visible = ?17, rel_disc = ?18, rel_no = ?19, \
           rating = COALESCE((SELECT value FROM ratings WHERE key = 't:' || ?1), 0), \
           play_count = COALESCE((SELECT n FROM play_counts WHERE track_id = ?1), 0) WHERE id = ?1",
    )?;
    let mut fts_del = conn.prepare_cached("DELETE FROM tracks_fts WHERE rowid = (SELECT rowid FROM tracks WHERE id = ?1)")?;
    let mut fts_add =
        conn.prepare_cached("INSERT INTO tracks_fts (rowid, disp_title, disp_artist, disp_album) SELECT rowid, ?2, ?3, ?4 FROM tracks WHERE id = ?1")?;
    // The newest row of a file shows; an older one (a relinked id) stays hidden.
    let mut newer = conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM tracks WHERE audio_path = ?1 AND id != ?2 AND missing = 0 AND scan_order > ?3)")?;
    // One check per `/Volumes/<name>` root, not per file: a dead NAS must not stall the writer per track.
    let mut volumes: HashMap<PathBuf, bool> = HashMap::new();
    let mut albums = HashSet::new();
    for (t, prev) in tracks.iter().zip(prevs) {
        let up =
            crate::reconcile::volume_root(&t.audio_path).is_none_or(|root| *volumes.entry(root).or_insert_with_key(|r| crate::reconcile::volume_online(r)));
        let twin_newer: bool = newer.query_row(params![t.audio_path.to_string_lossy(), t.id, prev.scan_order], |r| r.get(0))?;
        let visible = !prev.missing && up && !twin_newer;
        let pos = release_pos.get(&t.id).copied();
        let sig = display_sig(t, prev.scan_order, pos);
        let has_album = t.has_album();
        // An album's track keeps its slot until `order_album` deals the album's slots again.
        let lib_order = match prev.lib_order {
            Some(o) if has_album => o,
            _ => -prev.scan_order,
        };
        if prev.sig == Some(sig) && prev.lib_order == Some(lib_order) && prev.visible == visible {
            continue;
        }
        let album_key = t.cluster_key();
        if has_album {
            albums.insert(album_key.clone());
        }
        albums.extend(prev.album_key.clone().filter(|k| *k != album_key));
        let cover = t.cover_path.as_ref().map(|p| p.to_string_lossy().into_owned());
        let genre = resolve_track_genre(t);
        update.execute(params![
            t.id,
            t.title,
            t.album,
            t.artist,
            cover,
            sig,
            sort_key(&t.title),
            sort_key(&t.artist),
            sort_key(&t.album),
            artist_key(&t.artist),
            genre,
            sort_key(&genre),
            album_key,
            i64::from(has_album),
            i64::from(t.sample_rate > 48_000 || t.bit_depth >= 24 || t.is_dsd),
            lib_order,
            i64::from(visible),
            pos.and_then(|p| p.0),
            pos.map(|p| p.1)
        ])?;
        if prev.sig != Some(sig) {
            fts_del.execute([&t.id])?;
            fts_add.execute(params![t.id, t.title, t.artist, t.album])?;
            crate::classical_index::refresh_track(conn, &t.id)?;
        }
    }
    Ok(albums)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
