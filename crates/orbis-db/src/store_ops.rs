//! The UI's writes (`StoreWrite`), run on the writer actor's connection.

use crate::catalog::display::{self, Refreshed};
use crate::metadata_store::{ALBUM_PREFIX, ARTIST_PREFIX, TRACK_PREFIX, save_meta};
use crate::user_state::SyncedState;
use crate::{Result, catalog, catalog_graph, session};
use orbis_types::catalog_keys::{KeyMove, artist_key};
use orbis_types::{AlbumMetadata, ArtistMetadata, StoreWrite, Track, TrackMetadata};
use rusqlite::{Connection, params_from_iter};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};

/// Runs one write; `Ok(false)` when it changed nothing. `synced` is the session mirror's state between saves;
/// `generation` (the catalog's) moves after a write that changes what listings show. Tracks and online profiles
/// recompute the display columns of the rows they touch in the same transaction; `shown` collects what that changed.
pub(crate) fn exec_store(
    conn: &Connection,
    synced: &mut Option<SyncedState>,
    generation: &AtomicU64,
    write: &StoreWrite,
    shown: &mut Refreshed,
) -> Result<bool> {
    let (changed, catalog) = match write {
        StoreWrite::UserTracks(tracks) => save_user_tracks(conn, tracks, shown).map(|()| (true, true))?,
        StoreWrite::Session(s) => session::exec_save_session(conn, s, synced).map(|mirrored| (true, mirrored))?,
        StoreWrite::TrackMetadata(m) => {
            let rows = "SELECT id FROM tracks WHERE id = ?1";
            let m = &with_user_marks(conn, m);
            save_overlay(conn, (TRACK_PREFIX, &m.track_id, m), rows, &[&m.track_id], shown).map(|()| (true, false))?
        }
        StoreWrite::AlbumMetadata(m) => {
            // Keyed by the tags' cluster key, as the overlay looks it up.
            let rows = "SELECT id FROM tracks WHERE cluster_key = ?1";
            save_overlay(conn, (ALBUM_PREFIX, &m.cluster_key, m), rows, &[&m.cluster_key], shown).map(|()| (true, false))?
        }
        StoreWrite::ArtistMetadata(m) => {
            // The rows show the tags' artist, or the canonical name this profile gave them before or gives them now.
            let was: Option<ArtistMetadata> = display::meta(conn, ARTIST_PREFIX, &m.artist_key)?;
            let named = |c: Option<&str>| artist_key(c.unwrap_or(&m.artist_key));
            let (old, new) = (named(was.as_ref().and_then(|w| w.canonical_name.as_deref())), named(m.canonical_name.as_deref()));
            let rows = "SELECT id FROM tracks WHERE artist_key IN (?1, ?2, ?3)";
            save_overlay(conn, (ARTIST_PREFIX, &m.artist_key, m), rows, &[&m.artist_key, &old, &new], shown).map(|()| (true, false))?
        }
        StoreWrite::TrackTag { track, tag, on } => crate::bookmarks_and_profiles::exec_set_track_tag(conn, track, tag, *on).map(|()| (true, false))?,
        StoreWrite::CreateUserTag { name, color_hex } => (catalog_graph::create_user_tag(conn, name, *color_hex)?, false),
        StoreWrite::DeleteUserTag(name) => (catalog_graph::delete_user_tag(conn, name)?, false),
        StoreWrite::UserProfile(profile) => (crate::user_profile::save_user_profile(conn, profile)?, false),
        StoreWrite::SaveTagActionGroup(group) => (crate::tag_actions_store::exec_save_action_group(conn, group)?, false),
        StoreWrite::DeleteTagActionGroup(id) => (crate::tag_actions_store::exec_delete_action_group(conn, id)?, false),
        StoreWrite::CarryDossiers(moves) => (carry_dossiers(conn, moves)?, false),
        StoreWrite::EnrichSettled(job, outcome) => (crate::enrich_jobs::settle(conn, job, *outcome)?, false),
    };
    if catalog || shown.changed {
        generation.fetch_add(1, Ordering::Release);
    }
    Ok(changed)
}

/// Saves tracks into the catalog; each becomes the newest in "#" order (a re-save moves it to the top).
fn save_user_tracks(conn: &Connection, tracks: &[Track], shown: &mut Refreshed) -> Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let mut next: i64 = tx.query_row("SELECT COALESCE(MAX(scan_order), 0) FROM tracks", [], |r| r.get(0))?;
    for t in tracks {
        next += 1;
        catalog::upsert_catalog_track(&tx, t, Some(next))?;
    }
    let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
    display::refresh(&tx, &ids, shown)?;
    tx.commit()?;
    Ok(())
}

/// A generated profile never drops the marks of the tags the user edited, whatever its writer had read.
fn with_user_marks(conn: &Connection, new: &TrackMetadata) -> TrackMetadata {
    let mut new = new.clone();
    let old = display::meta::<TrackMetadata>(conn, TRACK_PREFIX, &new.track_id).ok().flatten();
    new.field_sources.extend(old.into_iter().flat_map(|o| o.field_sources).filter(|(_, src)| src == "user"));
    new
}

/// An album shown under a new key keeps its dossier; one the new key already has wins.
fn carry_dossiers(conn: &Connection, moves: &[KeyMove]) -> Result<bool> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let mut carried = false;
    for m in moves {
        if display::meta::<AlbumMetadata>(&tx, ALBUM_PREFIX, &m.new)?.is_none()
            && let Some(mut dossier) = display::meta::<AlbumMetadata>(&tx, ALBUM_PREFIX, &m.old)?
        {
            dossier.cluster_key.clone_from(&m.new);
            save_meta(&tx, ALBUM_PREFIX, &m.new, &dossier)?;
            carried = true;
        }
    }
    tx.commit()?;
    Ok(carried)
}

const OVERLAY_CHUNK: usize = 2_000;

/// Saves an online profile (`(prefix, key, profile)`) and recomputes the rows it overlays (`rows`, bound to `keys`).
fn save_overlay<T: Serialize>(conn: &Connection, (prefix, key, meta): (&str, &str, &T), rows: &str, keys: &[&String], shown: &mut Refreshed) -> Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    save_meta(&tx, prefix, key, meta)?;
    let ids: Vec<String> = tx.prepare_cached(rows)?.query_map(params_from_iter(keys), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    // A profile on "Various Artists" reaches 100k rows: refresh them in chunks so the writer (queue saves, likes) is not held for seconds.
    // A crash between chunks is repaired by the launch refresh pass.
    if ids.len() <= OVERLAY_CHUNK {
        display::refresh(&tx, &ids, shown)?;
        return Ok(tx.commit()?);
    }
    tx.commit()?;
    for chunk in ids.chunks(OVERLAY_CHUNK) {
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        display::refresh(&tx, chunk, shown)?;
        tx.commit()?;
    }
    Ok(())
}
