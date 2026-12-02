//! An album's "#" order: its shown tracks deal the album's slots in release order.

use super::overlay::{ReleasePos, order_albums_by_release};
use crate::Result;
use orbis_types::Track;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::path::PathBuf;

/// Deals album `key`'s "#" slots (its shown tracks' `-scan_order`s, newest first) in release order.
pub(super) fn order_album(conn: &Connection, key: &str) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, disp_album, disp_artist, audio_path, scan_order, rel_disc, rel_no, lib_order FROM tracks \
         WHERE visible = 1 AND album_key = ?1 AND has_album = 1 ORDER BY scan_order DESC",
    )?;
    let (mut group, mut slots, mut was, mut pos) = (Vec::new(), Vec::new(), HashMap::new(), ReleasePos::new());
    let rows = stmt.query_map([key], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, Option<u16>>(5)?,
            r.get::<_, Option<u16>>(6)?,
            r.get::<_, Option<i64>>(7)?,
        ))
    })?;
    for row in rows {
        let (id, album, artist, path, scan_order, disc, n, lib_order) = row?;
        if let Some(n) = n {
            pos.insert(id.clone(), (disc, n));
        }
        was.insert(id.clone(), lib_order);
        slots.push(-scan_order);
        // Only what `order_albums_by_release` reads: the album's key, the id and the folder.
        group.push(Track {
            id,
            title: String::new(),
            album: album.unwrap_or_default(),
            artist: artist.unwrap_or_default(),
            genre: String::new(),
            duration: 0.0,
            sample_rate: 0,
            bit_depth: 0,
            format: String::new(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: PathBuf::from(path),
        });
    }
    order_albums_by_release(&mut group, &pos);
    let mut set = conn.prepare_cached("UPDATE tracks SET lib_order = ?2 WHERE id = ?1")?;
    for (t, slot) in group.iter().zip(&slots) {
        if was.get(&t.id).copied().flatten() != Some(*slot) {
            set.execute(params![t.id, slot])?;
        }
    }
    Ok(())
}
