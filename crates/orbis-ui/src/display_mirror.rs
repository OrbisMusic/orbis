//! The catalog's display mirror (`OrbisDb::sync_display`): the library as the UI shows it, after the online overlay.
//! One worker writes it; the UI keeps no copy of the library: each pass reads it, overlays it and lets it go.

use crate::display_sync::DisplaySync;
use crate::metadata_actions::{MetadataUiState, Renames, apply_online_overlay};
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_db::{OrbisDb, OrbisStore};
use orbis_types::{AlbumMetadata, ArtistMetadata, TrackMetadata};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// The online data one pass lays over the tags (a copy: the worker must not wait on the UI).
pub struct Overlay {
    albums: HashMap<String, AlbumMetadata>,
    tracks: HashMap<String, TrackMetadata>,
    artists: HashMap<String, ArtistMetadata>,
}

impl Overlay {
    fn of(meta: &MetadataUiState) -> Self {
        Self { albums: meta.album_meta.clone(), tracks: meta.track_meta.clone(), artists: meta.artist_meta.clone() }
    }
}

pub type DisplayMirror = DisplaySync<Arc<Overlay>>;

/// Starts the worker on `db`; each finished pass sends the keys its overlay moved to `done`.
pub(crate) fn spawn(db: OrbisDb, done: async_channel::Sender<Renames>) -> DisplayMirror {
    DisplaySync::spawn(
        move || db.open_store(OrbisStore::app_support_dir()).ok().map(|store| (db, store)),
        move |(db, store): &(OrbisDb, OrbisStore), o: &Arc<Overlay>| {
            // shortcut: one pass holds the whole library for a moment, on this worker only; a mirror computed in the
            // writer a batch at a time would lift that peak at 1M tracks.
            let mut shown = store.display_candidates();
            let mut moved = Renames::default();
            apply_online_overlay(&mut shown, &o.albums, &o.tracks, &o.artists, &mut moved);
            db.sync_display(Arc::new(shown))?;
            let _ = done.try_send(moved);
            Ok(())
        },
        Duration::from_secs(2),
    )
}

impl OrbisApp {
    /// Asks for a mirror pass with the overlay as it is now: at launch, after a scan, an edit or new online metadata.
    pub(crate) fn mirror_display(&self) {
        if let Some(mirror) = &self.display_sync {
            mirror.submit(Arc::new(Overlay::of(&self.engine_ui.meta)));
        }
    }

    /// A pass landed: what the overlay renamed follows its new key, and every listing and row reads the new mirror.
    pub(crate) fn display_mirrored(&mut self, moved: &Renames, cx: &mut Context<'_, Self>) {
        self.carry_renamed(moved);
        self.tracks_rev = self.tracks_rev.wrapping_add(1);
        self.pages.invalidate();
        self.invalidate_each([Dirty::Library, Dirty::Local(ViewKey::PlayerMeta)], cx);
        self.notify_other_windows(cx);
    }
}
