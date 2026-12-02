//! The UI's writes (`StoreWrite`), run on the writer actor's connection.

use crate::metadata_store::{ALBUM_PREFIX, ARTIST_PREFIX, TRACK_PREFIX, save_meta};
use crate::user_state::SyncedState;
use crate::{Result, catalog, catalog_graph, session};
use orbis_types::{StoreWrite, Track};
use rusqlite::Connection;

/// Runs one write; `Ok(false)` when it changed nothing. `synced` is the session mirror's state between saves.
pub(crate) fn exec_store(conn: &Connection, synced: &mut Option<SyncedState>, write: &StoreWrite) -> Result<bool> {
    match write {
        StoreWrite::UserTracks(tracks) => save_user_tracks(conn, tracks).map(|()| true),
        StoreWrite::Session(s) => session::exec_save_session(conn, s, synced).map(|()| true),
        StoreWrite::TrackMetadata(m) => save_meta(conn, TRACK_PREFIX, &m.track_id, m).map(|()| true),
        StoreWrite::AlbumMetadata(m) => save_meta(conn, ALBUM_PREFIX, &m.cluster_key, m).map(|()| true),
        StoreWrite::ArtistMetadata(m) => save_meta(conn, ARTIST_PREFIX, &m.artist_key, m).map(|()| true),
        StoreWrite::TrackTag { track, tag, on } => crate::bookmarks_and_profiles::exec_set_track_tag(conn, track, tag, *on).map(|()| true),
        StoreWrite::CreateUserTag { name, color_hex } => catalog_graph::create_user_tag(conn, name, *color_hex),
        StoreWrite::DeleteUserTag(name) => catalog_graph::delete_user_tag(conn, name),
    }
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
