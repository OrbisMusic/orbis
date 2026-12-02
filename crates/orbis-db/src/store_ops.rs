//! The UI's writes (`StoreWrite`), run on the writer actor's connection.

use crate::metadata_store::{ALBUM_PREFIX, ARTIST_PREFIX, TRACK_PREFIX, save_meta};
use crate::user_state::SyncedState;
use crate::{Result, catalog, catalog_graph, session};
use orbis_types::{StoreWrite, Track};
use rusqlite::Connection;
use std::sync::atomic::{AtomicU64, Ordering};

/// Runs one write; `Ok(false)` when it changed nothing. `synced` is the session mirror's state between saves;
/// `generation` (the catalog's) moves after a write that changes what listings show.
pub(crate) fn exec_store(conn: &Connection, synced: &mut Option<SyncedState>, generation: &AtomicU64, write: &StoreWrite) -> Result<bool> {
    let (changed, catalog) = match write {
        StoreWrite::UserTracks(tracks) => save_user_tracks(conn, tracks).map(|()| (true, true))?,
        StoreWrite::Session(s) => session::exec_save_session(conn, s, synced).map(|mirrored| (true, mirrored))?,
        StoreWrite::TrackMetadata(m) => save_meta(conn, TRACK_PREFIX, &m.track_id, m).map(|()| (true, false))?,
        StoreWrite::AlbumMetadata(m) => save_meta(conn, ALBUM_PREFIX, &m.cluster_key, m).map(|()| (true, false))?,
        StoreWrite::ArtistMetadata(m) => save_meta(conn, ARTIST_PREFIX, &m.artist_key, m).map(|()| (true, false))?,
        StoreWrite::TrackTag { track, tag, on } => crate::bookmarks_and_profiles::exec_set_track_tag(conn, track, tag, *on).map(|()| (true, false))?,
        StoreWrite::CreateUserTag { name, color_hex } => (catalog_graph::create_user_tag(conn, name, *color_hex)?, false),
        StoreWrite::DeleteUserTag(name) => (catalog_graph::delete_user_tag(conn, name)?, false),
    };
    if catalog {
        generation.fetch_add(1, Ordering::Release);
    }
    Ok(changed)
}

/// Saves tracks into the catalog; each becomes the newest in "#" order (a re-save moves it to the top).
fn save_user_tracks(conn: &Connection, tracks: &[Track]) -> Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let mut next: i64 = tx.query_row("SELECT COALESCE(MAX(scan_order), 0) FROM tracks", [], |r| r.get(0))?;
    for t in tracks {
        next += 1;
        catalog::upsert_catalog_track(&tx, t, Some(next))?;
    }
    tx.commit()?;
    Ok(())
}
